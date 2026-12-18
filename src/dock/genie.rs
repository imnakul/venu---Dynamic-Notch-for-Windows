//! One on-demand capture, one short animation. Never poll window contents.
use super::gpu::{Gpu, Look};
use crate::notch::shelf::{read_bitmap, Icon};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
        Arc,
    },
    time::Instant,
};
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS},
    UI::WindowsAndMessaging::*,
};

pub(super) const ROWS: usize = 64;
static BUSY: AtomicBool = AtomicBool::new(false);
struct Pending {
    hwnd: HWND,
    start: Instant,
    to: RECT,
    rx: Receiver<Option<(RECT, Icon)>>,
}
struct Image {
    hwnd: HWND,
    start: Instant,
    rect: RECT,
    pixels: Arc<Icon>,
}
struct Motion {
    start: Instant,
    to: RECT,
    restore: bool,
}
#[derive(Default)]
pub struct Genie {
    gpu: Option<Gpu>,
    pending: Option<Pending>,
    image: Option<Image>,
    motion: Option<Motion>,
    last: Option<Instant>,
}

unsafe fn capture(h: HWND) -> Option<(RECT, Icon)> {
    let mut flags = 0;
    if GetWindowDisplayAffinity(h, &mut flags).is_ok() && flags != 0 {
        return None;
    }
    let mut r = RECT::default();
    GetWindowRect(h, &mut r).ok()?;
    let (w, hgt) = (r.right - r.left, r.bottom - r.top);
    if w <= 0 || hgt <= 0 || i64::from(w) * i64::from(hgt) > 10_000_000 {
        return None;
    }
    let screen = GetDC(None);
    let dc = CreateCompatibleDC(screen);
    let bitmap = CreateCompatibleBitmap(screen, w, hgt);
    ReleaseDC(None, screen);
    let old = SelectObject(dc, bitmap);
    let ok = !bitmap.is_invalid()
        && !dc.is_invalid()
        && PrintWindow(h, dc, PRINT_WINDOW_FLAGS(2)).as_bool();
    SelectObject(dc, old);
    let _ = DeleteDC(dc);
    let mut image = if ok { read_bitmap(bitmap) } else { None };
    let _ = DeleteObject(bitmap);
    let im = image.as_mut()?;
    if !im
        .bgra
        .chunks_exact(4)
        .step_by(128)
        .any(|px| px[..3] != [0, 0, 0])
    {
        return None;
    }
    if im.width * im.height > 1_250_000 {
        let raw = image::RgbaImage::from_raw(im.width, im.height, std::mem::take(&mut im.bgra))?;
        let reduced = image::imageops::resize(
            &raw,
            im.width / 2,
            im.height / 2,
            image::imageops::FilterType::Nearest,
        );
        (im.width, im.height) = reduced.dimensions();
        im.bgra = reduced.into_raw();
    }
    image.map(|im| (r, im))
}
unsafe fn minimize(h: HWND) {
    let _ = ShowWindowAsync(h, SW_MINIMIZE);
}
unsafe fn restore(h: HWND) {
    if IsIconic(h).as_bool() {
        let _ = ShowWindowAsync(h, SW_RESTORE);
    }
    let _ = SetForegroundWindow(h);
}
impl Genie {
    pub unsafe fn click(&mut self, h: HWND, to: RECT, enabled: bool) {
        let minimize_now = GetForegroundWindow() == h && !IsIconic(h).as_bool();
        self.stop();
        self.pending = None;
        let mut motion = BOOL(1);
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut motion as *mut BOOL).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
        if !enabled || !motion.as_bool() {
            if minimize_now {
                minimize(h)
            } else {
                restore(h)
            }
            return;
        }
        if minimize_now {
            if BUSY.swap(true, Ordering::AcqRel) {
                minimize(h);
                return;
            }
            let (tx, rx) = mpsc::channel();
            let id = h.0 as isize;
            let request = std::thread::Builder::new()
                .name("Dock image".into())
                .spawn(move || {
                    let image = capture(HWND(id as _));
                    BUSY.store(false, Ordering::Release);
                    let _ = tx.send(image);
                });
            if request.is_err() {
                BUSY.store(false, Ordering::Release);
                minimize(h);
                return;
            }
            self.pending = Some(Pending {
                hwnd: h,
                start: Instant::now(),
                rx,
                to,
            });
        } else if IsIconic(h).as_bool() && self.image.as_ref().is_some_and(|i| i.hwnd == h) {
            self.motion = Some(Motion {
                start: Instant::now(),
                to,
                restore: true,
            });
        } else {
            restore(h);
        }
    }

    unsafe fn stop(&mut self) {
        if let Some(m) = self.motion.take() {
            if m.restore {
                if let Some(img) = self.image.take() {
                    restore(img.hwnd);
                }
            }
            if let Some(g) = &mut self.gpu {
                let _ = ShowWindow(g.hwnd, SW_HIDE);
                g.release_texture();
                g.release_buffers();
            }
            self.last = Some(Instant::now());
        }
    }

    pub unsafe fn tick(&mut self) -> bool {
        if self.last.is_some_and(|t| t.elapsed().as_secs() > 5) && self.motion.is_none() {
            self.gpu = None;
            self.last = None;
        }
        if self.motion.is_none()
            && self.image.as_ref().is_some_and(|im| {
                im.start.elapsed().as_secs() >= 60
                    || !IsWindow(im.hwnd).as_bool()
                    || !IsIconic(im.hwnd).as_bool()
            })
        {
            self.image = None;
        }
        if let Some(req) = self.pending.take() {
            if GetForegroundWindow() != req.hwnd {
                return false;
            }
            match req.rx.try_recv() {
                Ok(Some((rect, pixels))) => {
                    self.image = Some(Image {
                        hwnd: req.hwnd,
                        rect,
                        pixels: Arc::new(pixels),
                        start: Instant::now(),
                    });
                    if self.gpu.is_none() {
                        self.gpu = Gpu::new().ok();
                    }
                    minimize(req.hwnd);
                    if self.gpu.is_none() {
                        self.image = None;
                        return false;
                    }
                    self.motion = Some(Motion {
                        start: Instant::now(),
                        to: req.to,
                        restore: false,
                    });
                }
                Err(mpsc::TryRecvError::Empty) if req.start.elapsed().as_millis() < 110 => {
                    self.pending = Some(req);
                    return true;
                }
                _ => minimize(req.hwnd),
            }
        }
        let (Some(m), Some(img), Some(g)) = (&self.motion, &self.image, &mut self.gpu) else {
            return false;
        };
        let t = m.start.elapsed().as_secs_f64() / 0.34;
        if t >= 1. || !IsWindow(img.hwnd).as_bool() {
            self.stop();
            return false;
        }
        let (r, d) = (img.rect, m.to);
        let (x, y) = (r.left.min(d.left), r.top.min(d.top));
        let (w, h) = (r.right.max(d.right) - x, r.bottom.max(d.bottom) - y);
        let progress = if m.restore { 1. - t } else { t };
        let rows = mesh(r, d, progress);
        let look = Look::flat((r.right - r.left) as f64, (r.bottom - r.top) as f64);
        if w as i64 * h as i64 > 12_000_000
            || g.set_area(x, y, w as u32, h as u32).is_err()
            || g.draw_many(
                &[(&img.pixels, &rows, look)],
                (x as f64, y as f64),
                ((1. - progress) * 6.).min(1.) as f32,
            )
            .is_err()
        {
            self.stop();
            self.gpu = None;
            self.image = None;
            return false;
        }
        if !IsWindowVisible(g.hwnd).as_bool() {
            let _ = ShowWindow(g.hwnd, SW_SHOWNOACTIVATE);
        }
        true
    }
}

fn mesh(r: RECT, d: RECT, t: f64) -> [(f64, f64, f64); ROWS + 1] {
    let smooth = |x: f64| {
        let x = x.clamp(0., 1.);
        x * x * (3. - 2. * x)
    };
    let mix = |a: i32, b: i32, k: f64| a as f64 + (b - a) as f64 * k;
    std::array::from_fn(|i| {
        let v = i as f64 / ROWS as f64;
        let bend = smooth((t - 0.38 * (1. - v)) / 0.62);
        let y1 = mix(r.top, d.top, smooth((t - 0.18) / 0.82));
        let y2 = mix(r.bottom, d.bottom, smooth(t / 0.8));
        (
            mix(r.left, d.left, bend),
            mix(r.right, d.right, bend),
            y1 + (y2 - y1) * v,
        )
    })
}

#[test]
fn strips_stay_ordered_and_end_at_the_icon() {
    let r = RECT {
        left: -1260,
        right: 0,
        top: 60,
        bottom: 950,
    };
    let d = RECT {
        left: -380,
        right: -328,
        top: 930,
        bottom: 982,
    };
    for frame in 0..=100 {
        let lines = mesh(r, d, frame as f64 / 100.);
        assert!(lines.iter().all(|(l, r, _)| l < r));
        assert!(lines.windows(2).all(|pair| pair[0].2 < pair[1].2));
    }
    assert_eq!(mesh(r, d, 0.)[0], (-1260., 0., 60.));
    assert_eq!(mesh(r, d, 1.)[ROWS], (-380., -328., 982.));
}
