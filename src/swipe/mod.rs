//! The overlay thread owns the gesture, frozen window order and previews.
//! The shared mouse hook only consumes wheel input for the configured shortcut.
mod preview;

use crate::{config::AppConfig, dock, frame_rate, gui::motion, notch};
use serde::{Deserialize, Serialize};
use std::{
    sync::atomic::{AtomicI32, AtomicU16, AtomicU32, Ordering},
    time::Instant,
};
use windows::Win32::{
    Foundation::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub enum Trigger {
    #[default]
    #[serde(alias = "AltLeft", alias = "Back", alias = "Forward")]
    Swipe,
    Scroll,
}

// Low byte holds a custom virtual key. High bits are required modifiers.
const ALT: u16 = 256;
const CTRL: u16 = 512;
const SHIFT: u16 = 1024;

pub fn custom_key(name: &str) -> Option<u16> {
    let code = notch::keys::vk_for(name)?;
    matches!(code, 0x30..=0x39 | 0x41..=0x5A | 0x70..=0x87).then_some(code as u16)
}

fn shortcut(name: &str) -> u16 {
    match name {
        "Ctrl" => CTRL,
        "Shift" => SHIFT,
        "Ctrl + Alt" => CTRL | ALT,
        "Ctrl + Shift" => CTRL | SHIFT,
        "Alt + Shift" => ALT | SHIFT,
        _ => custom_key(name).unwrap_or(ALT),
    }
}

fn pressed(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(key.0 as i32) < 0 }
}

fn modifiers() -> u16 {
    (pressed(VK_MENU) as u16 * ALT)
        | (pressed(VK_CONTROL) as u16 * CTRL)
        | (pressed(VK_SHIFT) as u16 * SHIFT)
}

fn held(key: u16) -> bool {
    if key < ALT {
        pressed(VIRTUAL_KEY(key))
    } else {
        modifiers() & key == key
    }
}

fn conflict(key: u16) -> bool {
    modifiers() & !key != 0
        || pressed(VK_TAB)
        || pressed(VK_ESCAPE)
        || pressed(VK_LWIN)
        || pressed(VK_RWIN)
        || pressed(VK_LBUTTON)
        || pressed(VK_RBUTTON)
        || pressed(VK_MBUTTON)
}

static WHEEL_KEY: AtomicU16 = AtomicU16::new(0);
static THREAD: AtomicU32 = AtomicU32::new(0);
static DELTA: AtomicI32 = AtomicI32::new(0);

pub fn take_input_wake() -> bool {
    DELTA.load(Ordering::Acquire) != 0
}

pub(crate) fn wheel(info: &MSLLHOOKSTRUCT) -> bool {
    let key = WHEEL_KEY.load(Ordering::Acquire);
    if key == 0 || info.flags & LLMHF_INJECTED != 0 || !held(key) || conflict(key) {
        return false;
    }
    let delta = (info.mouseData >> 16) as i16 as i32;
    if DELTA.fetch_add(delta, Ordering::AcqRel) == 0 {
        unsafe {
            let _ = PostThreadMessageW(
                THREAD.load(Ordering::Relaxed),
                WM_NULL,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Window {
    hwnd: HWND,
    pid: u32,
}

impl Window {
    // The desktop can be the starting point when every app is minimized.
    // It is a cancel position only, never a thumbnail or activation target.
    unsafe fn origin(hwnd: HWND) -> Option<Self> {
        if let Some(w) = Self::eligible(hwnd) {
            return Some(w);
        }
        let shell = GetShellWindow();
        if shell.is_invalid() || hwnd.is_invalid() {
            return None;
        }
        if hwnd != shell {
            let mut class = [0u16; 32];
            let n = GetClassNameW(hwnd, &mut class).max(0) as usize;
            if !class[..n].iter().copied().eq("WorkerW".encode_utf16()) {
                return None;
            }
            let (mut desktop_pid, mut pid) = (0, 0);
            GetWindowThreadProcessId(shell, Some(&mut desktop_pid));
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if desktop_pid == 0 || pid != desktop_pid {
                return None;
            }
        }
        Some(Self { hwnd, pid: 0 })
    }

    unsafe fn eligible(hwnd: HWND) -> Option<Self> {
        let pid = dock::window_pid(hwnd, crate::gui::find_settings_hwnd())?;
        (GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE.0 == 0)
            .then_some(Self { hwnd, pid })
    }
}

unsafe fn candidates(front: Window, recent: &[Window]) -> Vec<Window> {
    unsafe extern "system" fn collect(hwnd: HWND, l: LPARAM) -> BOOL {
        if let Some(window) = Window::eligible(hwnd) {
            (*(l.0 as *mut Vec<Window>)).push(window);
        }
        TRUE
    }
    let mut windows = Vec::new();
    let _ = EnumWindows(Some(collect), LPARAM(&mut windows as *mut _ as isize));
    if front.pid == 0 {
        windows.push(front);
    }
    order(&mut windows, front, recent);
    windows
}

fn order(windows: &mut [Window], front: Window, recent: &[Window]) {
    // Stable sort preserves desktop stacking order for apps predating Venu.
    windows.sort_by_key(|w| {
        if *w == front {
            0
        } else {
            recent
                .iter()
                .position(|r| r == w)
                .map_or(usize::MAX, |i| i + 1)
        }
    });
}

// Selection starts on the active window. Its immediate predecessor is
// the only window to the left. Older windows extend to the right.
fn arrange(windows: &mut [Window]) {
    if windows.len() >= 2 {
        windows.swap(0, 1);
    }
}

fn position(dx: i32, step: f32, left: i32, right: i32, count: usize) -> f32 {
    let remaining = count.saturating_sub(2);
    if dx <= 0 || remaining == 0 {
        return (1. + dx as f32 / step.min(left.max(1) as f32)).clamp(0., 1.);
    }
    let travel = right.max(1) as f32;
    let first = step.min(if remaining > 1 { travel / 2. } else { travel });
    if dx as f32 <= first || remaining == 1 {
        return 1. + (dx as f32 / first).min(1.);
    }
    let rest = step.min((travel - first) / (remaining - 1) as f32);
    2. + ((dx as f32 - first) / rest).min((remaining - 1) as f32)
}

#[derive(Default)]
struct Wheel {
    remainder: i32,
}

impl Wheel {
    fn steps(&mut self, delta: i32) -> i32 {
        self.remainder += delta;
        let steps = self.remainder / 120;
        self.remainder %= 120;
        steps
    }
}

struct Session {
    windows: Vec<Window>,
    preview: preview::Panel,
    fps: u32,
    target: usize,
    slide: motion::Tween,
    started: Instant,
}

impl Session {
    unsafe fn new(front: Window, start: POINT, recent: &[Window], cfg: &AppConfig) -> Option<Self> {
        let mut windows = candidates(front, recent);
        if windows.len() < 2 || windows.first() != Some(&front) {
            return None;
        }
        arrange(&mut windows);
        let preview = preview::Panel::new(start, &cfg.settings_window)?;
        let fps = cfg
            .frame_rate
            .target_fps(frame_rate::screen_hz(preview.monitor));
        Some(Self {
            windows,
            preview,
            fps,
            target: 1,
            slide: motion::Tween::settled(1.),
            started: Instant::now(),
        })
    }

    unsafe fn update(&mut self, start: POINT, dx: i32, steps: i32, mode: Trigger) {
        let pos = match mode {
            Trigger::Swipe => {
                let pos = position(
                    dx,
                    180. * self.preview.scale,
                    start.x - self.preview.screen.left,
                    self.preview.screen.right - 1 - start.x,
                    self.windows.len(),
                );
                self.target = pos.round() as usize;
                pos
            }
            Trigger::Scroll => {
                let now = self.started.elapsed().as_secs_f64();
                self.target =
                    (self.target as i32 - steps).clamp(0, self.windows.len() as i32 - 1) as usize;
                self.slide.retarget(
                    self.target as f32,
                    now,
                    motion::SWITCH_SECS,
                    motion::FEEDBACK,
                );
                if self.preview.reduced {
                    self.target as f32
                } else {
                    self.slide.value(now)
                }
            }
        };
        self.preview.show(&self.windows, pos, self.target);
    }

    unsafe fn finish(self, front: HWND) {
        let selected = self.windows[self.target];
        drop(self);
        if selected.hwnd != front
            && GetForegroundWindow() == front
            && Window::eligible(selected.hwnd) == Some(selected)
        {
            dock::restore(selected.hwnd);
        }
    }
}

#[derive(Default)]
pub struct Manager {
    binding: Option<(Trigger, u16)>,
    start: Option<POINT>,
    session: Option<Session>,
    wheel: Wheel,
    cancelled: bool,
    recent: Vec<Window>,
    last: HWND,
}

impl Manager {
    fn reset(&mut self) {
        self.start = None;
        self.session = None;
        self.wheel = Wheel::default();
        self.cancelled = false;
    }

    pub fn tick(&mut self, cfg: &AppConfig) -> Option<u32> {
        let binding = cfg
            .window_swipe
            .then(|| (cfg.swipe_trigger, shortcut(&cfg.swipe_key)));
        if self.binding != binding {
            self.reset();
            self.binding = binding;
            WHEEL_KEY.store(0, Ordering::Release);
            DELTA.store(0, Ordering::Release);
            if binding.is_none() {
                self.recent.clear();
                self.last = HWND::default();
            }
            if let Some((Trigger::Scroll, key)) = binding {
                THREAD.store(
                    unsafe { windows::Win32::System::Threading::GetCurrentThreadId() },
                    Ordering::Release,
                );
                notch::hook::install();
                WHEEL_KEY.store(key, Ordering::Release);
            }
        }
        let (mode, key) = binding?;
        unsafe {
            let hwnd = GetForegroundWindow();
            if self.last != hwnd {
                self.cancelled |= self.start.is_some();
                self.last = hwnd;
                if let Some(front) = Window::eligible(hwnd) {
                    self.recent.retain(|w| w.hwnd != hwnd);
                    self.recent.insert(0, front);
                    self.recent.truncate(128);
                }
            }
            let delta = DELTA.swap(0, Ordering::AcqRel);
            let down = held(key);
            if !down && self.start.is_none() && delta == 0 {
                self.cancelled = false;
                return None;
            }
            let mut cursor = POINT::default();
            if self.cancelled || conflict(key) || GetCursorPos(&mut cursor).is_err() {
                self.reset();
                self.cancelled = down;
                return None;
            }
            let start = *self.start.get_or_insert(cursor);
            let dx = cursor.x - start.x;
            let steps = self.wheel.steps(delta);
            if self.session.is_none() {
                let deliberate = match mode {
                    Trigger::Swipe => {
                        dx.abs() > (cursor.y - start.y).abs()
                            && (dx.abs() >= GetSystemMetrics(SM_CXDRAG).max(24)
                                || preview::at_edge(start, cursor.x))
                    }
                    Trigger::Scroll => steps != 0,
                };
                if deliberate {
                    self.session = Window::origin(hwnd)
                        .and_then(|front| Session::new(front, start, &self.recent, cfg));
                    if self.session.is_none() {
                        self.cancelled = down;
                    }
                }
            }
            if let Some(session) = &mut self.session {
                session.update(start, dx, steps, mode);
            }
            if !down {
                if let Some(session) = self.session.take() {
                    session.finish(hwnd);
                }
                self.reset();
                return None;
            }
            self.session.as_ref().map(|s| s.fps)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_accumulates_high_resolution_input_and_reverses() {
        let mut wheel = Wheel::default();
        assert_eq!(
            [30, 60, 30, -240, 120].map(|x| wheel.steps(x)),
            [0, 0, 1, -2, 1]
        );
    }

    #[test]
    fn gesture_defaults_are_opt_in_and_preserve_navigation() {
        let cfg = AppConfig::default();
        assert!(!cfg.window_swipe);
        assert_eq!(cfg.swipe_trigger, Trigger::Swipe);
        assert_eq!(shortcut(&cfg.swipe_key), ALT);
        assert_eq!(shortcut("Ctrl + Shift"), CTRL | SHIFT);
        assert_eq!(shortcut("F9"), VK_F9.0);
        assert_eq!(custom_key("Escape"), None);
        assert_eq!(custom_key("Tab"), None);
    }

    #[test]
    fn recent_order_preserves_individual_windows_and_ignores_stale_handles() {
        let w = |n: usize| Window {
            hwnd: HWND(n as _),
            pid: 9,
        };
        let mut windows = [w(3), w(2), w(1), w(4)];
        order(&mut windows, w(1), &[Window { pid: 8, ..w(3) }, w(4), w(1)]);
        assert_eq!(windows, [w(1), w(4), w(3), w(2)]);
    }

    #[test]
    fn windows_start_with_recent_left_and_current_centered() {
        let w = |n: usize| Window {
            hwnd: HWND(n as _),
            pid: 9,
        };
        let mut windows = [w(1), w(2), w(3), w(4)];
        arrange(&mut windows);
        assert_eq!(windows, [w(2), w(1), w(3), w(4)]);
        assert_eq!(position(-60, 180., 60, 240, 11), 0.);
        assert_eq!(position(0, 180., 60, 240, 11), 1.);
        assert_eq!(position(240, 180., 60, 240, 11), 10.);
        assert_eq!(position(180, 180., 60, 240, 2), 1.);
    }

    #[test]
    fn legacy_settings_load_without_losing_preferences() {
        let mut json = serde_json::to_value(AppConfig::default()).unwrap();
        json.as_object_mut().unwrap().remove("swipe_key");
        json.as_object_mut().unwrap().remove("window_swipe");
        json.as_object_mut().unwrap().remove("swipe_trigger");
        let legacy: AppConfig = serde_json::from_value(json.clone()).unwrap();
        assert!(!legacy.window_swipe);
        assert_eq!(legacy.swipe_key, "Alt");
        assert_eq!(legacy.swipe_trigger, Trigger::Swipe);
        json["window_swipe"] = true.into();
        for old in ["AltLeft", "Back", "Forward"] {
            json["swipe_trigger"] = old.into();
            let cfg: AppConfig = serde_json::from_value(json.clone()).unwrap();
            assert!(cfg.window_swipe);
            assert_eq!(cfg.swipe_key, "Alt");
            assert_eq!(cfg.swipe_trigger, Trigger::Swipe);
        }
        json["swipe_trigger"] = "Scroll".into();
        json["swipe_key"] = "F8".into();
        let cfg: AppConfig = serde_json::from_value(json).unwrap();
        assert_eq!(cfg.swipe_trigger, Trigger::Scroll);
        assert_eq!(cfg.swipe_key, "F8");
    }

    #[test]
    fn slide_is_reversible_and_bounded() {
        let path = [0, -110, -200, 0, 120, 225, 800, 361, 90, 15, -125];
        assert_eq!(
            path.map(|x| position(x, 200., 900, 900, 4).round() as usize),
            [1, 0, 0, 1, 2, 2, 3, 3, 1, 1, 0]
        );
    }
}
