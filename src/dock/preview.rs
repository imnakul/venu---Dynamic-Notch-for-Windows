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
struct Request {
    id: isize,
    pid: u32,
    since: Instant,
    rx: Option<Receiver<Option<Icon>>>,
    attempted: bool,
}
#[derive(Default)]
pub struct Preview {
    request: Option<Request>,
    layer: Option<Layer>,
}
impl Preview {
    pub fn visible(&self) -> bool {
        self.layer.is_some()
    }
    pub fn clear(&mut self) -> bool {
        self.request = None;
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
        let Some(&id) = app.windows.first() else {
            return self.clear();
        };
        let hwnd = HWND(id as _);
        let mut pid = 0;
        if GetWindowThreadProcessId(hwnd, Some(&mut pid)) == 0
            || !IsWindowVisible(hwnd).as_bool()
            || !genie::allowed(hwnd)
        {
            return self.clear();
        }
        if self
            .request
            .as_ref()
            .is_none_or(|q| q.id != id || q.pid != pid)
        {
            let dirty = self.clear();
            self.request = Some(Request {
                id,
                pid,
                since: Instant::now(),
                rx: None,
                attempted: false,
            });
            return dirty;
        }
        let q = self.request.as_mut().unwrap();
        if q.since.elapsed().as_millis() < 200 || self.layer.is_some() {
            return false;
        }
        let mut cached = None;
        if !q.attempted {
            if IsIconic(hwnd).as_bool() {
                cached = genie.minimized_snapshot(hwnd);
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
                        let frame = if owner == pid {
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
                }
            }
            q.attempted = true;
        }
        let img = if let Some(cached) = cached {
            cached
        } else {
            let Some(rx) = q.rx.as_ref() else {
                return false;
            };
            match rx.try_recv() {
                Ok(Some(pic)) => {
                    q.rx = None;
                    std::sync::Arc::new(pic)
                }
                Err(TryRecvError::Empty) => return false,
                _ => {
                    q.rx = None;
                    return false;
                }
            }
        };
        let icon = Dock::icon_rect(l, i);
        let anchor = POINT {
            x: (icon.left + icon.right) / 2,
            y: l.at.y + l.rects.iter().map(|r| r.top).fold(l.plate.top, f32::min) as i32,
        };
        let title = if app.windows.len() > 1 {
            format!("{}  ·  {} windows", app.name, app.windows.len())
        } else {
            app.name.clone()
        };
        self.layer = draw(&img, &title, anchor, area, l.scale, cfg).ok();
        self.layer.is_some()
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
    let at = POINT {
        x: (anchor.x - size.cx / 2).clamp(area.left, (area.right - size.cx).max(area.left)),
        y: (anchor.y - size.cy - (8. * s) as i32).max(area.top),
    };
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
