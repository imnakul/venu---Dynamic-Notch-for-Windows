//! A bounded foreground snapshot lets us animate even after Windows hides a window.
use super::{
    gpu::{Gpu, Look},
    watch::Origin,
    GenieMode,
};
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

pub(super) const ROWS: usize = 128;
impl GenieMode {
    fn duration(self, dir: Direction) -> f64 {
        match (self, dir) {
            (Self::Instant, _) => 0.,
            (Self::Quick, Direction::Minimize) => 0.29,
            (Self::Quick, _) => 0.26,
            (Self::MacDock, Direction::Minimize) => 0.56,
            (Self::MacDock, _) => 0.50,
        }
    }
}

// Sample the compositor's refresh period once per flight. Quantizing the
// elapsed time keeps scheduling jitter out of the mesh without waiting on DWM.
fn refresh_period() -> Option<f64> {
    use windows::Win32::{
        Graphics::Dwm::{DwmGetCompositionTimingInfo, DWM_TIMING_INFO},
        System::Performance::QueryPerformanceFrequency,
    };
    unsafe {
        let mut info = DWM_TIMING_INFO {
            cbSize: std::mem::size_of::<DWM_TIMING_INFO>() as u32,
            ..Default::default()
        };
        DwmGetCompositionTimingInfo(None, &mut info).ok()?;
        let mut freq = 0;
        QueryPerformanceFrequency(&mut freq).ok()?;
        let period = info.qpcRefreshPeriod as f64 / freq as f64;
        (period > 0. && period <= 1. / 24.).then_some(period)
    }
}
static BUSY: AtomicBool = AtomicBool::new(false);
#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Prepare,
    Minimize(RECT),
    Reveal(Origin),
}
struct Pending {
    hwnd: HWND,
    start: Instant,
    action: Action,
    rx: Receiver<Option<(RECT, Icon)>>,
}
struct Image {
    hwnd: HWND,
    start: Instant,
    rect: RECT,
    pixels: Arc<Icon>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Direction {
    Minimize,
    // Only a cached Dock restore needs to show the real window at the end.
    Restore,
    Reveal(Origin),
}
// The overlay must be on screen before the real window disappears under it.
// Minimizing on the first drawn frame left one frame of desktop showing.
#[derive(Default)]
struct Handover {
    shown: Option<Instant>,
    frames: u32,
    sent: Option<Instant>,
}
const HANDOVER_FRAMES: u32 = 2;
const HANDOVER_MS: u128 = 32;
const HANDOVER_MAX_MS: u128 = 150;
// A restore's last frame stays up until the real window has been shown and
// has had a moment to paint, then dissolves into it. Maximized apps can
// show a blank frame for about 100 ms after SW_RESTORE.
struct Settle {
    sent: Instant,
    shown: Option<Instant>,
}
const SETTLE_WAIT: f64 = 0.6;
const SETTLE_PAINT: f64 = 0.05;
const SETTLE_FADE: f64 = 0.12;
// Pictures of windows minimized with the Genie, kept until each window comes
// back or closes. Memory only. Over budget, the oldest is halved, then dropped.
const KEPT_MAX: usize = 8;
const KEPT_BYTES: usize = 32 << 20;
struct Motion {
    start: Option<Instant>,
    initial: f64,
    last: f64,
    period: Option<f64>,
    handover: Option<Handover>,
    settle: Option<Settle>,
    to: RECT,
    direction: Direction,
}
impl Motion {
    fn advance(&mut self, mode: GenieMode) -> f64 {
        let elapsed = self
            .start
            .get_or_insert_with(Instant::now)
            .elapsed()
            .as_secs_f64();
        let elapsed = self
            .period
            .map_or(elapsed, |period| (elapsed / period).round() * period);
        self.last = (self.initial + elapsed / mode.duration(self.direction)).clamp(0., 1.);
        self.last
    }
    fn reverse(&mut self) {
        self.initial = 1. - self.last;
        self.last = self.initial;
        self.start = Some(Instant::now());
        self.direction = if self.direction == Direction::Restore {
            Direction::Minimize
        } else {
            Direction::Restore
        };
    }
}

#[derive(Default)]
pub struct Genie {
    pub(super) mode: GenieMode,
    instant: Option<(HWND, bool, Instant)>,
    gpu: Option<Gpu>,
    pending: Option<Pending>,
    front: Option<(HWND, Instant)>,
    ready: Option<Image>,
    image: Option<Image>,
    kept: Vec<Image>,
    motion: Option<Motion>,
    last: Option<Instant>,
    restored: Option<(HWND, Instant)>,
    retry: Option<(HWND, Origin, Instant, u8)>,
}

pub(super) unsafe fn allowed(h: HWND) -> bool {
    let mut flags = 0;
    GetWindowDisplayAffinity(h, &mut flags).is_ok() && flags == 0
}

unsafe fn capture(h: HWND) -> Option<(RECT, Icon)> {
    snapshot(h, false)
}

pub(super) unsafe fn snapshot(h: HWND, preview: bool) -> Option<(RECT, Icon)> {
    if !allowed(h) {
        return None;
    }
    let mut r = RECT::default();
    GetWindowRect(h, &mut r).ok()?;
    let (w, hgt) = (r.right - r.left, r.bottom - r.top);
    if w <= 0 || hgt <= 0 || i64::from(w) * i64::from(hgt) > 10_000_000 {
        return None;
    }
    let divisor = if preview {
        ((w + 479) / 480).max((hgt + 269) / 270)
    } else if w * hgt > 5_000_000 {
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
        scaled_capture(dc, w, hgt, divisor)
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

unsafe fn scaled_capture(dc: HDC, w: i32, hgt: i32, divisor: i32) -> Option<Icon> {
    let (sw, sh) = ((w / divisor).max(1), (hgt / divisor).max(1));
    let scaled = CreateCompatibleDC(dc);
    let small = CreateCompatibleBitmap(dc, sw, sh);
    let prev = SelectObject(scaled, small);
    // The default BLACKONWHITE reduction ANDs neighbouring channels.
    // Average them instead to preserve antialiased text and gradients.
    let copied = !small.is_invalid()
        && !scaled.is_invalid()
        && SetStretchBltMode(scaled, HALFTONE) != 0
        && SetBrushOrgEx(scaled, 0, 0, None).as_bool()
        && StretchBlt(scaled, 0, 0, sw, sh, dc, 0, 0, w, hgt, SRCCOPY).as_bool();
    SelectObject(scaled, prev);
    let result = if copied { read_bitmap_raw(small) } else { None };
    let _ = DeleteObject(small);
    let _ = DeleteDC(scaled);
    result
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
pub(super) unsafe fn restore(h: HWND) {
    if IsIconic(h).as_bool() {
        let _ = ShowWindowAsync(h, SW_RESTORE);
    }
    let _ = SetForegroundWindow(h);
}
fn halved(icon: &Icon) -> Icon {
    let (w, h) = ((icon.width / 2).max(1), (icon.height / 2).max(1));
    let src = |x: u32, y: u32, c: usize| {
        let (x, y) = (x.min(icon.width - 1), y.min(icon.height - 1));
        icon.bgra[((y * icon.width + x) * 4) as usize + c] as u32
    };
    let mut bgra = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            for c in 0..4 {
                let sum = src(2 * x, 2 * y, c)
                    + src(2 * x + 1, 2 * y, c)
                    + src(2 * x, 2 * y + 1, c)
                    + src(2 * x + 1, 2 * y + 1, c);
                bgra.push(((sum + 2) / 4) as u8);
            }
        }
    }
    Icon {
        width: w,
        height: h,
        bgra,
    }
}

fn fit_budget(kept: &mut Vec<Image>) {
    while kept.len() > KEPT_MAX {
        kept.remove(0);
    }
    let bytes = |kept: &Vec<Image>| kept.iter().map(|i| i.pixels.bgra.len()).sum::<usize>();
    // The newest picture is never shrunk: it is the one most likely restored next.
    let mut next = 0;
    while bytes(kept) > KEPT_BYTES && next + 1 < kept.len() {
        let image = &mut kept[next];
        if image.pixels.width > 640 {
            image.pixels = Arc::new(halved(&image.pixels));
        } else {
            next += 1;
        }
    }
    while bytes(kept) > KEPT_BYTES && kept.len() > 1 {
        kept.remove(0);
    }
}

impl Genie {
    pub(super) fn minimized_snapshot(&self, h: HWND) -> Option<Arc<Icon>> {
        self.kept
            .iter()
            .chain(self.image.as_ref())
            .find(|i| i.hwnd == h)
            .map(|i| i.pixels.clone())
    }
    fn keep(&mut self, mut image: Image) {
        image.start = Instant::now();
        self.kept.retain(|i| i.hwnd != image.hwnd);
        self.kept.push(image);
        fit_budget(&mut self.kept);
    }
    unsafe fn prune_kept(&mut self) {
        // A window that came back another way (taskbar, Alt+Tab) or closed
        // no longer matches its picture. Allow a moment for the async minimize.
        self.kept.retain(|i| {
            IsWindow(i.hwnd).as_bool()
                && allowed(i.hwnd)
                && (IsIconic(i.hwnd).as_bool() || i.start.elapsed().as_millis() < 500)
        });
    }
    unsafe fn request(&mut self, h: HWND, action: Action) -> bool {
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
            action,
            rx,
        });
        true
    }

    // A real window already exists for an app launch, a system restore or a resize.
    // Take one fresh image asynchronously. Never show, hide or refocus it on completion.
    pub unsafe fn reveal(&mut self, h: HWND, origin: Origin) {
        // A cached reverse animation calls SW_RESTORE on completion. Its resulting
        // foreground event must not start a second, fresh animation.
        if matches!(origin, Origin::Icon(_))
            && self
                .restored
                .take()
                .is_some_and(|(window, at)| window == h && at.elapsed().as_millis() < 700)
        {
            return;
        }
        if !animations_allowed() || !allowed(h) || !IsWindowVisible(h).as_bool() {
            return;
        }
        if self.motion.is_some() {
            if self
                .motion
                .as_ref()
                .is_some_and(|m| m.direction == Direction::Restore)
            {
                return;
            }
            self.stop();
        }
        self.clear_front();
        self.retry = Some((h, origin, Instant::now(), 0));
    }

    unsafe fn play(&mut self, to: RECT, direction: Direction) {
        if self.gpu.is_none() {
            self.gpu = Gpu::new().ok();
        }
        let Some(image) = &self.image else { return };
        if self.gpu.is_none() {
            if direction == Direction::Restore {
                restore(image.hwnd);
            }
            reset_transition();
            self.image = None;
            return;
        }
        if !matches!(direction, Direction::Reveal(_)) {
            suppress(image.hwnd);
        }
        self.motion = Some(Motion {
            start: None,
            initial: 0.,
            last: 0.,
            period: refresh_period(),
            handover: (direction == Direction::Minimize && !IsIconic(image.hwnd).as_bool())
                .then(Handover::default),
            settle: None,
            to,
            direction,
        });
    }

    unsafe fn finish_minimize(&mut self, h: HWND, to: RECT) {
        if let Some(image) = self
            .ready
            .take()
            .filter(|im| im.hwnd == h && im.start.elapsed().as_secs() < 60 && allowed(h))
        {
            self.image = Some(image);
            self.play(to, Direction::Minimize);
        } else {
            reset_transition();
        }
        if self.motion.is_none() && !IsIconic(h).as_bool() {
            minimize(h);
        }
        self.front = None;
        self.pending = None;
    }

    pub unsafe fn click(&mut self, h: HWND, to: RECT, enabled: bool) {
        self.retry = None;
        // A second Dock click reverses the same mesh without showing the
        // real window or recapturing pixels halfway through the transition.
        if enabled
            && IsIconic(h).as_bool()
            && self.image.as_ref().is_some_and(|i| i.hwnd == h)
            && self.motion.as_ref().is_some_and(|m| m.settle.is_none())
            && animations_allowed()
            && allowed(h)
        {
            if let Some(m) = self
                .motion
                .as_mut()
                .filter(|m| !matches!(m.direction, Direction::Reveal(_)))
            {
                m.reverse();
                return;
            }
        }
        let minimize_now = GetForegroundWindow() == h && !IsIconic(h).as_bool();
        self.stop();
        if !enabled || !animations_allowed() {
            self.clear_front();
            if self.mode == GenieMode::Instant && (minimize_now || IsIconic(h).as_bool()) {
                suppress(h);
                self.instant = Some((h, minimize_now, Instant::now()));
            }
            if minimize_now {
                minimize(h)
            } else {
                restore(h)
            }
        } else if minimize_now {
            if let Some(req) = self.pending.as_mut().filter(|req| req.hwnd == h) {
                req.action = Action::Minimize(to);
            } else if self
                .ready
                .as_ref()
                .is_some_and(|im| im.hwnd == h && im.start.elapsed().as_millis() < 500)
                || !self.request(h, Action::Minimize(to))
            {
                self.finish_minimize(h, to);
            }
        } else {
            self.clear_front();
            // Only a picture taken as the window went into the Dock gives a
            // clean restore. Without one, Windows plays its own animation.
            let kept = self.kept.iter().position(|i| i.hwnd == h);
            match kept.filter(|_| IsIconic(h).as_bool() && allowed(h)) {
                Some(index) => {
                    self.image = Some(self.kept.remove(index));
                    self.play(to, Direction::Restore);
                }
                None => restore(h),
            }
        }
    }

    fn clear_front(&mut self) {
        self.front = None;
        self.ready = None;
        self.pending = None;
        self.retry = None;
        reset_transition();
    }

    // External minimizes have already hidden the real window when IsIconic changes.
    // Prepare only the active app, never a stream of desktop frames.
    unsafe fn observe(&mut self, h: HWND, target: impl Fn(HWND) -> Option<RECT>) {
        if let Some((window, origin, started, attempts)) = self.retry {
            if window != h
                || started.elapsed().as_millis() > 240
                || IsIconic(h).as_bool()
                || attempts >= 3
            {
                self.retry = None;
            } else if self.pending.is_none() {
                if self.request(h, Action::Reveal(origin)) {
                    self.retry = Some((window, origin, started, attempts + 1));
                }
                return;
            }
        }
        if let Some(req) = self.pending.take() {
            let clicked = matches!(req.action, Action::Minimize(_));
            if h == req.hwnd || IsIconic(req.hwnd).as_bool() {
                match req.rx.try_recv() {
                    Ok(Some((rect, pixels))) if allowed(req.hwnd) => {
                        let image = Image {
                            hwnd: req.hwnd,
                            rect,
                            pixels: Arc::new(pixels),
                            start: req.start,
                        };
                        if let Action::Reveal(origin) = req.action {
                            let mut current = RECT::default();
                            if req.hwnd == h
                                && !IsIconic(h).as_bool()
                                && req.start.elapsed().as_millis() < 250
                                && GetWindowRect(h, &mut current).is_ok()
                                && current == rect
                            {
                                self.retry = None;
                                self.image = Some(image);
                                let Origin::Icon(from) = origin;
                                self.play(from, Direction::Reveal(origin));
                            }
                            return;
                        }
                        self.ready = Some(image);
                        suppress(req.hwnd);
                    }
                    Err(mpsc::TryRecvError::Empty) if req.start.elapsed().as_millis() < 250 => {
                        self.pending = Some(req);
                        return;
                    }
                    _ if matches!(req.action, Action::Reveal(_)) => return,
                    _ => {
                        self.ready = None;
                        reset_transition();
                    }
                }
                if let Action::Minimize(to) = req.action {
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
            self.request(h, Action::Prepare);
            // Back off on unsupported or slow windows.
            self.front = Some((h, Instant::now() + std::time::Duration::from_secs(5)));
        }
    }

    unsafe fn stop(&mut self) {
        if let Some(m) = self.motion.take() {
            if m.handover.is_some_and(|hand| hand.sent.is_none()) {
                if let Some(img) = &self.image {
                    minimize(img.hwnd);
                }
            }
            if matches!(m.direction, Direction::Reveal(_)) {
                self.image = None;
            } else if m.direction == Direction::Minimize {
                if let Some(img) = self.image.take() {
                    self.keep(img);
                }
            } else if m.direction == Direction::Restore {
                if let Some(img) = self.image.take() {
                    self.restored = Some((img.hwnd, Instant::now()));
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

    pub unsafe fn tick(
        &mut self,
        enabled: bool,
        front: HWND,
        target: impl Fn(HWND) -> Option<RECT>,
    ) -> bool {
        if let Some((h, minimized, started)) = self.instant {
            if IsIconic(h).as_bool() == minimized
                || started.elapsed().as_millis() > 250
                || !IsWindow(h).as_bool()
            {
                self.instant = None;
                reset_transition();
            }
        }
        if !enabled {
            if self.motion.is_some() {
                self.stop();
            }
            if self.front.is_some() || self.pending.is_some() {
                self.clear_front();
            }
            self.retry = None;
            self.restored = None;
            self.image = None;
            self.kept.clear();
            self.gpu = None;
            return false;
        }
        if self.last.is_some_and(|t| t.elapsed().as_secs() > 5) && self.motion.is_none() {
            self.gpu = None;
            self.last = None;
        }
        if self.motion.is_none() {
            if let Some(image) = self.image.take() {
                self.keep(image);
            }
            self.prune_kept();
        }
        if self.motion.is_none() {
            self.observe(front, target)
        }
        let (Some(m), Some(img), Some(g)) = (&mut self.motion, &self.image, &mut self.gpu) else {
            return self.retry.is_some()
                || self
                    .pending
                    .as_ref()
                    .is_some_and(|p| p.action != Action::Prepare);
        };
        let reveal = matches!(m.direction, Direction::Reveal(_));
        // Hold the first frame still until the window has gone under it.
        let handing = match &mut m.handover {
            None => false,
            Some(hand) => {
                if hand.sent.is_none()
                    && hand.frames >= HANDOVER_FRAMES
                    && hand
                        .shown
                        .is_some_and(|s| s.elapsed().as_millis() >= HANDOVER_MS)
                {
                    minimize(img.hwnd);
                    hand.sent = Some(Instant::now());
                }
                !hand.sent.is_some_and(|s| {
                    (IsIconic(img.hwnd).as_bool() && s.elapsed().as_millis() >= 16)
                        || s.elapsed().as_millis() > HANDOVER_MAX_MS
                })
            }
        };
        if !handing && m.handover.take().is_some() {
            m.start = None;
        }
        let first_frame = !handing && m.start.is_none();
        let t = if handing { 0. } else { m.advance(self.mode) };
        if reveal {
            let mut current = RECT::default();
            if front != img.hwnd
                || IsIconic(img.hwnd).as_bool()
                || GetWindowRect(img.hwnd, &mut current).is_err()
                || current != img.rect
            {
                self.stop();
                return false;
            }
        }
        let mut alpha = 1_f32;
        if t >= 1. && m.direction == Direction::Restore && allowed(img.hwnd) {
            if m.settle.is_none() {
                restore(img.hwnd);
                self.restored = Some((img.hwnd, Instant::now()));
                m.settle = Some(Settle {
                    sent: Instant::now(),
                    shown: None,
                });
            }
            if let Some(s) = &mut m.settle {
                if s.shown.is_none()
                    && (!IsIconic(img.hwnd).as_bool()
                        || s.sent.elapsed().as_secs_f64() > SETTLE_WAIT)
                {
                    s.shown = Some(Instant::now());
                }
                let fade = s
                    .shown
                    .map_or(-1., |at| at.elapsed().as_secs_f64() - SETTLE_PAINT);
                if fade >= SETTLE_FADE {
                    self.stop();
                    return false;
                }
                if fade > 0. {
                    let x = fade / SETTLE_FADE;
                    alpha = (1. - x * x * (3. - 2. * x)) as f32;
                }
            }
        } else if t >= 1. || !allowed(img.hwnd) {
            self.stop();
            return false;
        }
        let (r, d) = (img.rect, m.to);
        let (x, y) = (r.left.min(d.left), r.top.min(d.top));
        let (w, h) = (r.right.max(d.right) - x, r.bottom.max(d.bottom) - y);
        let progress = if m.direction == Direction::Minimize {
            t
        } else {
            1. - t
        };
        let rows = mesh(r, d, progress);
        let look = Look::flat((r.right - r.left) as f64, (r.bottom - r.top) as f64);
        let backing = [
            (r.left as f64, r.right as f64, r.top as f64),
            (r.left as f64, r.right as f64, r.bottom as f64),
        ];
        let covers_destination = reveal;
        let frost = Look {
            frost: ((1. - t) * 4.).min(1.) as f32,
            ..look
        };
        let layers = [
            (&img.pixels, &backing[..], frost),
            (&img.pixels, &rows[..], look),
        ];
        let first = usize::from(!covers_destination);
        if w as i64 * h as i64 > 12_000_000
            || g.set_area(x, y, w as u32, h as u32).is_err()
            || g.draw_many(&layers[first..], (x as f64, y as f64), alpha)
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
        if let Some(hand) = &mut m.handover {
            hand.frames += 1;
            hand.shown.get_or_insert_with(Instant::now);
        }
        if first_frame {
            // Exclude the one-time upload cost from the first movement.
            m.start = Some(Instant::now());
        }
        true
    }
}

// Two-stage funnel adapted from MacDock 2372501, src/genie.rs (MIT).
// Move each scan line through the narrowing opening instead of compressing
// the entire window vertically. Rows disappear at the icon's bottom edge.
fn mesh(r: RECT, d: RECT, t: f64) -> [(f64, f64, f64); ROWS + 1] {
    let smooth = |u: f64| {
        let x = u.clamp(0., 1.);
        x * x * (3. - 2. * x)
    };
    let squeeze = smooth(t / 0.45);
    let u = ((t - 0.22) / 0.78).clamp(0., 1.);
    let slide = u * u * u * (10. + u * (6. * u - 15.));
    // On another display or a partly offscreen window, slide the lower
    // edge back into view first so the first frame still matches the app.
    let top = r.top as f64;
    let travel = (d.bottom - r.top) as f64;
    let end = d.bottom as f64;
    let funnel = ((d.top - r.top) as f64).max(1.);
    std::array::from_fn(|i| {
        let v = i as f64 / ROWS as f64;
        let y0 = top + (r.bottom - r.top) as f64 * v;
        let y = if r.bottom <= d.bottom {
            (y0 + slide * travel).min(end)
        } else {
            y0 + (end - y0) * slide
        };
        let bend = if r.top < d.top {
            smooth((y - top) / funnel)
        } else {
            smooth(v + slide)
        };
        let f = bend * squeeze;
        (
            r.left as f64 + (d.left - r.left) as f64 * f,
            r.right as f64 + (d.right - r.right) as f64 * f,
            y,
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
        assert!(lines.windows(2).all(|pair| pair[0].2 <= pair[1].2));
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
                WS_EX_NOACTIVATE,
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
        // Use a real child process but supply foreground identity here so the probe
        // never takes focus from the person running it.
        let item = super::apps::Item {
            path: "Probe.lnk".into(),
            target: std::env::current_exe()
                .unwrap()
                .to_string_lossy()
                .into_owned(),
            name: "Probe".into(),
            system: false,
            pin: Some(0),
            icon: None,
            windows: vec![],
        };
        let mut items = [item];
        let area = RECT {
            left: -24000,
            top: -24000,
            right: -21440,
            bottom: -22500,
        };
        let layout = super::Layout::new(&items, area, 48., 1., Default::default(), &[], 12);
        let mut watch = super::watch::Watch::default();
        super::note_open("Probe.lnk");
        let (_, icon) = watch
            .poll(true, h, &items, Some(&layout))
            .expect("match Venu launch");
        assert!(matches!(icon, Origin::Icon(_)));
        items[0].windows.push(h.0 as isize);
        assert!(watch.poll(true, h, &items, Some(&layout)).is_none());
        super::note_open("Probe.lnk");
        assert!(
            watch.poll(true, h, &items, Some(&layout)).is_none(),
            "no animation switching to an existing app"
        );
        for origin in [icon] {
            let start = Instant::now();
            genie.reveal(h, origin);
            let mut frames = 0;
            while genie.tick(true, h, |_| Some(target)) {
                if let Some(m) = &genie.motion {
                    assert_eq!(m.direction, Direction::Reveal(origin));
                    frames += 1;
                }
                assert!(start.elapsed().as_secs() < 2);
                std::thread::sleep(Duration::from_millis(7));
            }
            eprintln!("{origin:?}: {frames} frames in {:?}", start.elapsed());
            assert!(frames > 1);
            assert!(genie.image.is_none());
            assert!(!IsIconic(h).as_bool());
            assert!(IsWindowVisible(h).as_bool());
        }
        genie.reveal(h, icon);
        assert!(genie.tick(true, h, |_| Some(target)));
        let switched = Instant::now();
        while genie.motion.is_none() && switched.elapsed().as_secs() < 1 {
            assert!(genie.tick(true, h, |_| Some(target)));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(genie.motion.is_some());
        assert!(!genie.tick(true, HWND::default(), |_| None));
        assert!(genie.image.is_none());
        assert!(!IsWindowVisible(genie.gpu.as_ref().unwrap().hwnd).as_bool());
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
        assert!(genie.tick(true, h, |window| (window == h).then_some(target)));
        assert_eq!(genie.image.as_ref().unwrap().start, captured);
        assert_eq!(genie.motion.as_ref().unwrap().to, target);
        assert!(IsWindowVisible(genie.gpu.as_ref().unwrap().hwnd).as_bool());
        std::thread::sleep(Duration::from_millis(600));
        assert!(!genie.tick(true, h, |_| None));
        assert!(SUPPRESSED.lock().is_none());
        // The picture is kept after the minimize, for a later Dock restore.
        assert!(genie.minimized_snapshot(h).is_some());
        // A Windows restore without a Dock click is left to Windows.
        let _ = ShowWindowAsync(h, SW_SHOWNOACTIVATE);
        let until = Instant::now();
        while IsIconic(h).as_bool() && until.elapsed().as_secs() < 1 {
            std::thread::sleep(Duration::from_millis(3));
        }
        assert!(watch.poll(true, h, &items, Some(&layout)).is_none());
        let _ = ShowWindowAsync(h, SW_SHOWMINNOACTIVE);
        while !IsIconic(h).as_bool() && until.elapsed().as_secs() < 2 {
            std::thread::sleep(Duration::from_millis(3));
        }
        genie.gpu = None;
        genie.click(h, target, true);
        assert!(genie.tick(true, h, |_| None));
        assert_eq!(genie.motion.as_ref().unwrap().direction, Direction::Restore);
        genie.click(h, target, true);
        assert_eq!(
            genie.motion.as_ref().unwrap().direction,
            Direction::Minimize
        );
        genie.click(h, target, true);
        assert_eq!(genie.motion.as_ref().unwrap().direction, Direction::Restore);
        let _ = PostMessageW(h, WM_CLOSE, WPARAM(0), LPARAM(0));
        assert!(child.wait().unwrap().success());
    }
}

#[test]
fn downsampling_averages_opposing_pixels_instead_of_turning_them_black() {
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, 32, 32);
        ReleaseDC(None, screen);
        let old = SelectObject(dc, bitmap);
        for y in 0..32 {
            for x in 0..32 {
                SetPixel(
                    dc,
                    x,
                    y,
                    COLORREF(if x % 2 == 0 { 0x373737 } else { 0xc8c8c8 }),
                );
            }
        }
        let out = scaled_capture(dc, 32, 32, 2).unwrap();
        SelectObject(dc, old);
        let _ = DeleteObject(bitmap);
        let _ = DeleteDC(dc);
        assert!(
            out.bgra
                .chunks_exact(4)
                .all(|p| p[..3].iter().all(|v| (120..=135).contains(v))),
            "sample {:?}",
            &out.bgra[..4]
        );
    }
}

#[test]
fn kept_pictures_stay_within_budget() {
    let picture = |w: u32, h: u32| Image {
        hwnd: HWND::default(),
        start: Instant::now(),
        rect: RECT::default(),
        pixels: Arc::new(Icon {
            width: w,
            height: h,
            bgra: vec![200; (w * h * 4) as usize],
        }),
    };
    let mut kept: Vec<Image> = (0..12).map(|_| picture(1280, 720)).collect();
    fit_budget(&mut kept);
    let bytes: usize = kept.iter().map(|i| i.pixels.bgra.len()).sum();
    assert!(kept.len() <= KEPT_MAX);
    assert!(bytes <= KEPT_BYTES);
    // The newest picture keeps its full size.
    assert_eq!(kept.last().unwrap().pixels.width, 1280);
    let half = halved(&picture(5, 3).pixels);
    assert_eq!((half.width, half.height), (2, 1));
    assert!(half.bgra.iter().all(|&v| v == 200));
}
