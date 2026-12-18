//! A bounded foreground snapshot lets us animate even after Windows hides a window.
use super::gpu::{Gpu, Look};
use crate::notch::shelf::{read_bitmap_raw, Icon};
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
    Graphics::{
        Dwm::{DwmGetWindowAttribute, DwmSetWindowAttribute, DWMWA_TRANSITIONS_FORCEDISABLED},
        Gdi::*,
    },
    Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS},
    UI::WindowsAndMessaging::*,
};

// Only touch the prepared window. Explicit process exits bypass Drop.
static SUPPRESSED: parking_lot::Mutex<Option<(isize, u32)>> = parking_lot::Mutex::new(None);

pub fn reset_transition() {
    if let Some((id, pid)) = SUPPRESSED.lock().take() {
        unsafe {
            let hwnd = HWND(id as _);
            let mut current = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut current));
            if current == pid {
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_TRANSITIONS_FORCEDISABLED,
                    (&BOOL(0) as *const BOOL).cast(),
                    4,
                );
            }
        }
    }
}
unsafe fn suppress(hwnd: HWND) {
    if SUPPRESSED
        .lock()
        .is_some_and(|(id, _)| id == hwnd.0 as isize)
    {
        return;
    }
    reset_transition();
    let mut pid = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    let mut disabled = BOOL(0);
    let _ = DwmGetWindowAttribute(
        hwnd,
        DWMWA_TRANSITIONS_FORCEDISABLED,
        (&mut disabled as *mut BOOL).cast(),
        4,
    );
    if pid != 0
        && !disabled.as_bool()
        && DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            (&BOOL(1) as *const BOOL).cast(),
            4,
        )
        .is_ok()
    {
        *SUPPRESSED.lock() = Some((hwnd.0 as isize, pid));
    }
}

pub(super) const ROWS: usize = 64;
static BUSY: AtomicBool = AtomicBool::new(false);
struct Pending {
    hwnd: HWND,
    start: Instant,
    to: Option<RECT>,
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
    front: Option<(HWND, Instant)>,
    ready: Option<Image>,
    image: Option<Image>,
    motion: Option<Motion>,
    last: Option<Instant>,
}

unsafe fn allowed(h: HWND) -> bool {
    let mut flags = 0;
    GetWindowDisplayAffinity(h, &mut flags).is_ok() && flags == 0
}

unsafe fn capture(h: HWND) -> Option<(RECT, Icon)> {
    if !allowed(h) {
        return None;
    }
    let mut r = RECT::default();
    GetWindowRect(h, &mut r).ok()?;
    let (w, hgt) = (r.right - r.left, r.bottom - r.top);
    if w <= 0 || hgt <= 0 || i64::from(w) * i64::from(hgt) > 10_000_000 {
        return None;
    }
    let divisor = if w * hgt > 5_000_000 {
        3
    } else if w * hgt > 1_250_000 {
        2
    } else {
        1
    };
    let screen = GetDC(None);
    let dc = CreateCompatibleDC(screen);
    let bitmap = CreateCompatibleBitmap(screen, w, hgt);
    ReleaseDC(None, screen);
    let old = SelectObject(dc, bitmap);
    let ok = !bitmap.is_invalid()
        && !dc.is_invalid()
        && PrintWindow(h, dc, PRINT_WINDOW_FLAGS(2)).as_bool();
    let image = if !ok {
        None
    } else if divisor == 1 {
        SelectObject(dc, old);
        read_bitmap_raw(bitmap)
    } else {
        let (sw, sh) = (w / divisor, hgt / divisor);
        let scaled = CreateCompatibleDC(dc);
        let small = CreateCompatibleBitmap(dc, sw, sh);
        let prev = SelectObject(scaled, small);
        let copied = !small.is_invalid()
            && StretchBlt(scaled, 0, 0, sw, sh, dc, 0, 0, w, hgt, SRCCOPY).as_bool();
        SelectObject(scaled, prev);
        let result = if copied { read_bitmap_raw(small) } else { None };
        let _ = DeleteObject(small);
        let _ = DeleteDC(scaled);
        result
    };
    SelectObject(dc, old);
    let _ = DeleteDC(dc);
    let _ = DeleteObject(bitmap);
    let image = image?;
    image
        .bgra
        .chunks_exact(4)
        .step_by(128)
        .any(|px| px[..3] != [0, 0, 0])
        .then_some((r, image))
}

unsafe fn animations_allowed() -> bool {
    let mut enabled = BOOL(1);
    let _ = SystemParametersInfoW(
        SPI_GETCLIENTAREAANIMATION,
        0,
        Some((&mut enabled as *mut BOOL).cast()),
        SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
    );
    enabled.as_bool()
}

impl Drop for Genie {
    fn drop(&mut self) {
        unsafe {
            self.stop();
        }
        reset_transition();
    }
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
    unsafe fn request(&mut self, h: HWND, to: Option<RECT>) -> bool {
        if BUSY.swap(true, Ordering::AcqRel) {
            return false;
        }
        let (tx, rx) = mpsc::channel();
        let id = h.0 as isize;
        if std::thread::Builder::new()
            .name("Dock image".into())
            .spawn(move || {
                let image = capture(HWND(id as _));
                BUSY.store(false, Ordering::Release);
                let _ = tx.send(image);
            })
            .is_err()
        {
            BUSY.store(false, Ordering::Release);
            return false;
        }
        self.pending = Some(Pending {
            hwnd: h,
            start: Instant::now(),
            to,
            rx,
        });
        true
    }

    unsafe fn play(&mut self, to: RECT, reverse: bool) {
        if self.gpu.is_none() {
            self.gpu = Gpu::new().ok();
        }
        let Some(image) = &self.image else { return };
        if self.gpu.is_none() {
            if reverse {
                restore(image.hwnd);
            }
            reset_transition();
            self.image = None;
            return;
        }
        suppress(image.hwnd);
        self.motion = Some(Motion {
            start: Instant::now(),
            to,
            restore: reverse,
        });
    }

    unsafe fn finish_minimize(&mut self, h: HWND, to: RECT) {
        if let Some(image) = self
            .ready
            .take()
            .filter(|im| im.hwnd == h && im.start.elapsed().as_secs() < 60 && allowed(h))
        {
            self.image = Some(image);
            self.play(to, false);
        } else {
            reset_transition();
        }
        if !IsIconic(h).as_bool() {
            minimize(h);
        }
        self.front = None;
        self.pending = None;
    }

    pub unsafe fn click(&mut self, h: HWND, to: RECT, enabled: bool) {
        let minimize_now = GetForegroundWindow() == h && !IsIconic(h).as_bool();
        self.stop();
        if !enabled || !animations_allowed() {
            self.clear_front();
            if minimize_now {
                minimize(h)
            } else {
                restore(h)
            }
        } else if minimize_now {
            if let Some(req) = self.pending.as_mut().filter(|req| req.hwnd == h) {
                req.to = Some(to);
            } else if self
                .ready
                .as_ref()
                .is_some_and(|im| im.hwnd == h && im.start.elapsed().as_millis() < 500)
                || !self.request(h, Some(to))
            {
                self.finish_minimize(h, to);
            }
        } else {
            self.clear_front();
            if IsIconic(h).as_bool()
                && self
                    .image
                    .as_ref()
                    .is_some_and(|i| i.hwnd == h && allowed(h) && i.start.elapsed().as_secs() < 60)
            {
                self.play(to, true);
            } else {
                restore(h)
            }
        }
    }

    fn clear_front(&mut self) {
        self.front = None;
        self.ready = None;
        self.pending = None;
        reset_transition();
    }

    // External minimizes have already hidden the real window when IsIconic changes.
    // Prepare only the active app, never a stream of desktop frames.
    unsafe fn observe(&mut self, h: HWND, target: impl Fn(HWND) -> Option<RECT>) {
        if let Some(req) = self.pending.take() {
            let clicked = req.to.is_some();
            if h == req.hwnd || IsIconic(req.hwnd).as_bool() {
                match req.rx.try_recv() {
                    Ok(Some((rect, pixels))) if allowed(req.hwnd) => {
                        self.ready = Some(Image {
                            hwnd: req.hwnd,
                            rect,
                            pixels: Arc::new(pixels),
                            start: req.start,
                        });
                        suppress(req.hwnd);
                    }
                    Err(mpsc::TryRecvError::Empty) if req.start.elapsed().as_millis() < 250 => {
                        self.pending = Some(req);
                        return;
                    }
                    _ => {
                        self.ready = None;
                        reset_transition();
                    }
                }
                if let Some(to) = req.to {
                    self.finish_minimize(req.hwnd, to);
                    return;
                }
            } else if clicked {
                self.clear_front();
                return;
            }
        }
        if let Some(img) = &self.ready {
            if IsIconic(img.hwnd).as_bool() {
                if let Some(to) = target(img.hwnd).filter(|_| animations_allowed()) {
                    self.finish_minimize(img.hwnd, to);
                } else {
                    self.clear_front();
                }
                return;
            }
        }
        if self.front.is_none_or(|(hwnd, _)| hwnd != h) {
            self.clear_front();
            self.front = Some((h, Instant::now()));
            return;
        }
        let Some((_, since)) = self.front else { return };
        if h.is_invalid() || since.elapsed().as_millis() < 200 || IsIconic(h).as_bool() {
            return;
        }
        if let Some(img) = &self.ready {
            let mut rect = RECT::default();
            if img.start.elapsed().as_secs() < 55
                && allowed(h)
                && GetWindowRect(h, &mut rect).is_ok()
                && rect == img.rect
            {
                return;
            }
            self.clear_front();
            self.front = Some((h, Instant::now()));
            return;
        }
        if target(h).is_some() && animations_allowed() {
            self.request(h, None);
            // Back off on unsupported or slow windows.
            self.front = Some((h, Instant::now() + std::time::Duration::from_secs(5)));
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
            reset_transition();
            self.last = Some(Instant::now());
        }
    }

    pub unsafe fn tick(&mut self, enabled: bool, target: impl Fn(HWND) -> Option<RECT>) -> bool {
        if !enabled {
            if self.motion.is_some() {
                self.stop();
            }
            if self.front.is_some() || self.pending.is_some() {
                self.clear_front();
            }
            self.image = None;
            self.gpu = None;
            return false;
        }
        if self.last.is_some_and(|t| t.elapsed().as_secs() > 5) && self.motion.is_none() {
            self.gpu = None;
            self.last = None;
        }
        if self.motion.is_none()
            && self.image.as_ref().is_some_and(|im| {
                im.start.elapsed().as_secs() >= 60
                    || !allowed(im.hwnd)
                    || !IsIconic(im.hwnd).as_bool()
            })
        {
            self.image = None;
        }
        if self.motion.is_none() {
            self.observe(GetForegroundWindow(), target)
        }
        let (Some(m), Some(img), Some(g)) = (&self.motion, &self.image, &mut self.gpu) else {
            return self.pending.as_ref().is_some_and(|p| p.to.is_some());
        };
        let t = m.start.elapsed().as_secs_f64() / 0.34;
        if t >= 1. || img.start.elapsed().as_secs() >= 60 || !allowed(img.hwnd) {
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

#[test]
#[ignore = "creates a disposable offscreen test window"]
fn genie_probe() {
    use std::time::Duration;
    use windows::core::{w, HSTRING};
    unsafe {
        let title = HSTRING::from(format!("Venu Genie probe {}", std::process::id()));
        if std::env::var_os("VENU_GENIE_TEST_CHILD").is_some() {
            let h = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"),
                &title,
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                -24000,
                -24000,
                2560,
                1440,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let time = Instant::now();
            while IsWindow(h).as_bool() && time.elapsed().as_secs() < 6 {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            return;
        }
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["genie_probe", "--ignored"])
            .env("VENU_GENIE_TEST_CHILD", "1")
            .spawn()
            .unwrap();
        let name = HSTRING::from(format!("Venu Genie probe {}", child.id()));
        let wait = Instant::now();
        let h = loop {
            if let Ok(window) = FindWindowW(w!("STATIC"), &name) {
                break window;
            }
            assert!(wait.elapsed().as_secs() < 4);
            std::thread::sleep(Duration::from_millis(10));
        };
        let mut genie = Genie::default();
        let target = RECT {
            left: -23000,
            right: -22952,
            top: -22500,
            bottom: -22452,
        };
        let started = Instant::now();
        genie.front = Some((h, started - Duration::from_secs(1)));
        while genie.ready.is_none() && started.elapsed().as_secs() < 1 {
            genie.observe(h, |_| Some(target));
            std::thread::sleep(Duration::from_millis(5));
        }
        let captured = genie.ready.as_ref().unwrap().start;
        let pixels = &genie.ready.as_ref().expect("window pixels").pixels;
        eprintln!(
            "capture {}x{} in {:?}, cross-process transition override accepted: {}",
            pixels.width,
            pixels.height,
            started.elapsed(),
            SUPPRESSED.lock().is_some()
        );
        let _ = ShowWindowAsync(h, SW_SHOWMINNOACTIVE);
        while !IsIconic(h).as_bool() && started.elapsed().as_secs() < 2 {
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(IsIconic(h).as_bool());
        assert!(genie.tick(true, |window| (window == h).then_some(target)));
        assert_eq!(genie.image.as_ref().unwrap().start, captured);
        assert_eq!(genie.motion.as_ref().unwrap().to, target);
        assert!(IsWindowVisible(genie.gpu.as_ref().unwrap().hwnd).as_bool());
        std::thread::sleep(Duration::from_millis(350));
        assert!(!genie.tick(true, |_| None));
        assert!(SUPPRESSED.lock().is_none());
        genie.gpu = None;
        genie.click(h, target, true);
        assert!(genie.tick(true, |_| None));
        assert!(genie.motion.as_ref().unwrap().restore);
        let _ = PostMessageW(h, WM_CLOSE, WPARAM(0), LPARAM(0));
        assert!(child.wait().unwrap().success());
    }
}
