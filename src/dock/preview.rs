//! One snapshot after the pointer rests. No polling a window for video frames.
use super::{
    apps::Item,
    genie,
    render::{color, radius, rect, round},
    Config, Dock, Layer, Layout,
};
use crate::notch::{shelf::Icon, text::TextEngine};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    time::Instant,
};
use windows::{
    core::Result,
    Foundation::Numerics::Matrix3x2,
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::DWRITE_FONT_WEIGHT_SEMI_BOLD,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
        },
        UI::WindowsAndMessaging::*,
    },
};

static BUSY: AtomicBool = AtomicBool::new(false);
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Candidate {
    id: isize,
    pid: u32,
    minimized: bool,
}

unsafe fn eligible(id: isize, genie: &genie::Genie) -> Option<Candidate> {
    let h = HWND(id as _);
    let mut pid = 0;
    if GetWindowThreadProcessId(h, Some(&mut pid)) == 0
        || !IsWindowVisible(h).as_bool()
        || !genie::allowed(h)
    {
        return None;
    }
    let minimized = IsIconic(h).as_bool();
    if (minimized && genie.minimized_snapshot(h).is_none())
        || (!minimized && IsHungAppWindow(h).as_bool())
    {
        return None;
    }
    Some(Candidate { id, pid, minimized })
}

fn choose(
    windows: impl Iterator<Item = Candidate>,
    front: isize,
    failed: &[isize],
) -> Option<Candidate> {
    windows.min_by_key(|c| {
        (
            failed.iter().filter(|&&id| id == c.id).count(),
            c.minimized,
            c.id != front,
        )
    })
}

struct Request {
    path: String,
    target: Option<Candidate>,
    since: Instant,
    rx: Option<Receiver<Option<Icon>>>,
    failed: Vec<isize>,
}
impl Request {
    fn fail(&mut self) {
        if let Some(c) = self.target.take() {
            self.failed.push(c.id);
        }
        self.rx = None;
        self.since = Instant::now();
    }
    fn ready(&self) -> bool {
        self.failed.len() < 3
            && self.since.elapsed().as_millis() >= if self.failed.is_empty() { 200 } else { 100 }
    }
}
#[derive(Default)]
pub struct Preview {
    request: Option<Request>,
    layer: Option<Layer>,
    anchor: Option<POINT>,
}
impl Preview {
    pub fn visible(&self) -> bool {
        self.layer.is_some()
    }
    pub fn clear(&mut self) -> bool {
        self.request = None;
        self.anchor = None;
        self.layer.take().is_some()
    }
    pub unsafe fn tick(
        &mut self,
        slot: Option<usize>,
        dock: &[Item],
        layout: Option<&Layout>,
        area: RECT,
        cfg: &Config,
        genie: &genie::Genie,
    ) -> bool {
        let Some((i, l)) = slot.zip(layout) else {
            return self.clear();
        };
        let app = &dock[i];
        if app.windows.is_empty() {
            return self.clear();
        }
        if self.request.as_ref().is_none_or(|q| q.path != app.path) {
            let dirty = self.clear();
            self.request = Some(Request {
                path: app.path.clone(),
                target: None,
                since: Instant::now(),
                rx: None,
                failed: vec![],
            });
            return dirty;
        }
        let q = self.request.as_mut().unwrap();
        if !q.ready() {
            return false;
        }
        if let Some(target) = q.target {
            if !app.windows.contains(&target.id) || eligible(target.id, genie) != Some(target) {
                q.target = None;
                q.rx = None;
                self.anchor = None;
                return self.layer.take().is_some();
            }
        }
        let icon = Dock::icon_rect(l, i);
        let anchor = POINT {
            x: (icon.left + icon.right) / 2,
            y: l.at.y + l.rects.iter().map(|r| r.top).fold(l.plate.top, f32::min) as i32,
        };
        if let Some(layer) = &self.layer {
            if self.anchor != Some(anchor) {
                let (w, h) = layer.surface.size();
                let at = position(
                    anchor,
                    SIZE {
                        cx: w as i32,
                        cy: h as i32,
                    },
                    area,
                    l.scale,
                );
                let _ = SetWindowPos(
                    layer.hwnd,
                    None,
                    at.x,
                    at.y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
                );
                self.anchor = Some(anchor);
            }
            return false;
        }
        if q.target.is_none() {
            let front = GetForegroundWindow().0 as isize;
            q.target = choose(
                app.windows.iter().filter_map(|&id| eligible(id, genie)),
                front,
                &q.failed,
            );
        }
        let Some(Candidate { id, pid, minimized }) = q.target else {
            return false;
        };
        let img = if minimized {
            let Some(pic) = genie.minimized_snapshot(HWND(id as _)) else {
                q.fail();
                return false;
            };
            pic
        } else if let Some(rx) = &q.rx {
            match rx.try_recv() {
                Ok(Some(pic)) => {
                    q.rx = None;
                    std::sync::Arc::new(pic)
                }
                Err(TryRecvError::Empty) => return false,
                _ => {
                    q.fail();
                    return false;
                }
            }
        } else {
            if BUSY.swap(true, Ordering::AcqRel) {
                return false;
            }
            let (tx, rx) = mpsc::channel();
            q.rx = Some(rx);
            if std::thread::Builder::new()
                .name("Dock preview".into())
                .spawn(move || {
                    let h = HWND(id as _);
                    let mut owner = 0;
                    GetWindowThreadProcessId(h, Some(&mut owner));
                    let frame = if owner == pid
                        && !IsIconic(h).as_bool()
                        && !IsHungAppWindow(h).as_bool()
                    {
                        genie::snapshot(h, true).map(|(_, pic)| pic)
                    } else {
                        None
                    };
                    BUSY.store(false, Ordering::Release);
                    let _ = tx.send(frame);
                })
                .is_err()
            {
                BUSY.store(false, Ordering::Release);
                q.fail();
            }
            return false;
        };
        let title = if app.windows.len() > 1 {
            format!("{}  ·  {} windows", app.name, app.windows.len())
        } else {
            app.name.clone()
        };
        self.layer = draw(&img, &title, anchor, area, l.scale, cfg).ok();
        if self.layer.is_none() {
            q.fail();
        } else {
            self.anchor = Some(anchor);
        }
        self.layer.is_some()
    }
}

fn position(anchor: POINT, size: SIZE, area: RECT, s: f32) -> POINT {
    POINT {
        x: (anchor.x - size.cx / 2).clamp(area.left, (area.right - size.cx).max(area.left)),
        y: (anchor.y - size.cy - (8. * s) as i32).max(area.top),
    }
}

unsafe fn draw(
    img: &Icon,
    title: &str,
    anchor: POINT,
    area: RECT,
    s: f32,
    cfg: &Config,
) -> Result<Layer> {
    let mut layer = Layer::new(true)?;
    SetWindowLongW(
        layer.hwnd,
        GWL_EXSTYLE,
        GetWindowLongW(layer.hwnd, GWL_EXSTYLE) | WS_EX_TRANSPARENT.0 as i32,
    );
    let width = (244. * s).min((area.right - area.left) as f32);
    let k = ((width - 16. * s) / img.width as f32).min(146. * s / img.height as f32);
    let (w, h) = (img.width as f32 * k, img.height as f32 * k);
    let size = SIZE {
        cx: width.ceil() as i32,
        cy: (h + 43. * s).ceil() as i32,
    };
    let at = position(anchor, size, area, s);
    let t = layer.begin(size)?;
    let rad = radius(40. * s, cfg.roundness);
    layer.glass(
        &t,
        at,
        size,
        &round(rect(1., 1., width - 2., size.cy as f32 - 2.), rad),
        0.72,
    )?;
    // GDI does not guarantee an alpha channel for window captures.
    let bitmap = t.CreateBitmap(
        D2D_SIZE_U {
            width: img.width,
            height: img.height,
        },
        Some(img.bgra.as_ptr().cast()),
        img.width * 4,
        &D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_IGNORE,
            },
            dpiX: 96.,
            dpiY: 96.,
        },
    )?;
    let brush = t.CreateBitmapBrush(&bitmap, None, None)?;
    let x = (width - w) * 0.5;
    brush.SetTransform(&Matrix3x2 {
        M11: k,
        M22: k,
        M31: x,
        M32: 8. * s,
        ..Default::default()
    });
    t.FillRoundedRectangle(
        &round(rect(x, 8. * s, w, h), (rad - 6. * s).max(0.)),
        &brush,
    );
    let fmt = layer
        .text
        .format("Segoe UI", 13. * s, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
    layer.text.set_ellipsis(&fmt);
    let text = layer.text.layout(title, &fmt, width - 28. * s, 24. * s)?;
    let (tw, th) = TextEngine::measure(&text);
    let b = t.CreateSolidColorBrush(&color(1., 0.96), None)?;
    t.DrawTextLayout(
        D2D_POINT_2F {
            x: (width - tw) * 0.5,
            y: h + 24. * s - th * 0.5,
        },
        &text,
        &b,
        D2D1_DRAW_TEXT_OPTIONS_NONE,
    );
    t.EndDraw(None, None)?;
    layer.present(at, size)?;
    Ok(layer)
}

#[test]
#[ignore = "renders a preview from a bundled sample, never a user's window"]
fn preview_probe() {
    let pixels = image::open("assets/settings-dusk.png").unwrap().to_rgba8();
    let mut img = Icon {
        width: pixels.width(),
        height: pixels.height(),
        bgra: pixels.into_raw(),
    };
    for p in img.bgra.chunks_exact_mut(4) {
        p.swap(0, 2);
    }
    unsafe {
        let area = RECT {
            left: -32000,
            top: -32000,
            right: -30000,
            bottom: -30000,
        };
        let layer = draw(
            &img,
            "Venu Settings",
            POINT {
                x: -31000,
                y: -30100,
            },
            area,
            1.5,
            &Config::default(),
        )
        .unwrap();
        let (w, h) = layer.surface.size();
        let mut data = vec![];
        layer.surface.read_rgba(w, h, &mut data);
        image::save_buffer(
            std::env::temp_dir().join("venu-window-preview.png"),
            &data,
            w,
            h,
            image::ColorType::Rgba8,
        )
        .unwrap();
    }
}

#[test]
fn preview_prefers_front_and_rotates_after_failures() {
    let candidates = [
        Candidate {
            id: 1,
            pid: 2,
            minimized: true,
        },
        Candidate {
            id: 2,
            pid: 2,
            minimized: false,
        },
        Candidate {
            id: 3,
            pid: 2,
            minimized: false,
        },
    ];
    let pick = |failed: &[isize]| choose(candidates.into_iter(), 3, failed).unwrap().id;
    assert_eq!(pick(&[]), 3);
    assert_eq!(pick(&[3]), 2);
    assert_eq!(pick(&[3, 2]), 1);
    let mut request = Request {
        path: String::new(),
        target: None,
        rx: None,
        since: Instant::now(),
        failed: vec![],
    };
    for c in candidates {
        request.target = Some(c);
        request.fail();
        assert!(!request.ready());
        request.since -= std::time::Duration::from_secs(1);
        assert_eq!(request.ready(), request.failed.len() < 3);
    }
}
