//! Window Swipe. Only the two button edges cross from the input thread.
//! The overlay thread owns the fixed window order and all preview resources.
mod preview;

use crate::{config::AppConfig, dock, frame_rate, notch};
use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicBool, AtomicU8, Ordering},
    mpsc::{self, Receiver, Sender},
    OnceLock,
};
use windows::Win32::{
    Foundation::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[repr(u8)]
pub enum Trigger {
    Back = 1,
    Forward = 2,
    #[default]
    AltLeft = 3,
}

struct Edge {
    down: bool,
    point: POINT,
    trigger: u8,
    foreground: isize,
}

// None cancels a gesture whose release Windows never delivered.
static EDGES: OnceLock<(Sender<Option<Edge>>, u32)> = OnceLock::new();
static WAKE: AtomicBool = AtomicBool::new(false);

pub fn take_input_wake() -> bool {
    WAKE.swap(false, Ordering::AcqRel)
}
static ENABLED: AtomicU8 = AtomicU8::new(0);
static HELD: AtomicU8 = AtomicU8::new(0);

fn pressed(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(key.0 as i32) < 0 }
}

fn binding(msg: u32, side: u16, alt: bool) -> Option<Trigger> {
    match msg {
        WM_LBUTTONDOWN if alt => Some(Trigger::AltLeft),
        WM_LBUTTONUP => Some(Trigger::AltLeft),
        WM_XBUTTONDOWN | WM_XBUTTONUP if side == XBUTTON1 => Some(Trigger::Back),
        WM_XBUTTONDOWN | WM_XBUTTONUP if side == XBUTTON2 => Some(Trigger::Forward),
        _ => None,
    }
}

pub(crate) fn button(msg: u32, info: &MSLLHOOKSTRUCT, reserved: impl FnOnce() -> bool) -> bool {
    if info.flags & LLMHF_INJECTED != 0 {
        return false;
    }
    let down = matches!(msg, WM_LBUTTONDOWN | WM_XBUTTONDOWN);
    let side = (info.mouseData >> 16) as u16;
    let held = HELD.load(Ordering::Acquire);
    if down && held != 0 && binding(msg, side, true).is_some_and(|key| key as u8 == held) {
        // A fresh press of the same physical button proves we missed its up.
        // Forget the previous modifier as well, so an ordinary click passes.
        HELD.store(0, Ordering::Release);
        send_edge(None);
    }
    // Always consume our matching release, even after Escape or a settings change.
    let expected = if down { &ENABLED } else { &HELD }.load(Ordering::Acquire);
    if expected == 0 {
        return false;
    }
    let alt = msg == WM_LBUTTONDOWN && pressed(VK_MENU) && !pressed(VK_CONTROL);
    let Some(key) = binding(msg, side, alt) else {
        return false;
    };
    if key as u8 != expected || (down && (HELD.load(Ordering::Acquire) != 0 || reserved())) {
        return false;
    }
    let sent = send_edge(Some(Edge {
        point: info.pt,
        down,
        trigger: expected,
        foreground: unsafe { GetForegroundWindow().0 as isize },
    }));
    HELD.store(if sent && down { expected } else { 0 }, Ordering::Release);
    sent || !down
}

fn send_edge(edge: Option<Edge>) -> bool {
    EDGES.get().is_some_and(|(tx, thread)| unsafe {
        let sent = tx.send(edge).is_ok();
        if sent {
            WAKE.store(true, Ordering::Release);
            let _ = PostThreadMessageW(*thread, WM_NULL, WPARAM(0), LPARAM(0));
        }
        sent
    })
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

struct Drag {
    start: POINT,
    front: Window,
    session: Option<Session>,
    recent: Vec<Window>,
}

struct Session {
    windows: Vec<Window>,
    preview: preview::Panel,
    step: f32,
    available: i32,
    fps: u32,
}

fn position(dx: i32, step: f32, available: i32, count: usize) -> f32 {
    let last = count.saturating_sub(1) as f32;
    let travel = available.max(1) as f32;
    let first = step.min(if count > 2 { travel / 2. } else { travel });
    // Reserve a predictable first switch, then fit the rest before the edge.
    if dx as f32 <= first || count <= 2 {
        return (dx as f32 / first).clamp(0., last);
    }
    let rest = step.min((travel - first) / (last - 1.));
    (1. + (dx as f32 - first) / rest).min(last)
}

impl Drag {
    unsafe fn update(&mut self, at: POINT, release: bool, cfg: &AppConfig) -> bool {
        let dx = self.start.x - at.x;
        if GetForegroundWindow() != self.front.hwnd || pressed(VK_ESCAPE) {
            return false;
        }
        if self.session.is_none() {
            if dx <= GetSystemMetrics(SM_CXDRAG) || dx < (at.y - self.start.y).abs() {
                return !release;
            }
            let windows = candidates(self.front, &self.recent);
            if windows.len() < 2 || windows.first() != Some(&self.front) {
                return false;
            }
            let Some(preview) = preview::Panel::new(self.start) else {
                return false;
            };
            let fps = cfg
                .frame_rate
                .target_fps(frame_rate::screen_hz(preview.monitor));
            let step = 180. * preview.scale;
            let available = self.start.x - preview.screen_left;
            self.session = Some(Session {
                windows,
                preview,
                fps,
                step,
                available,
            });
        }
        let session = self.session.as_mut().unwrap();
        let position = position(dx, session.step, session.available, session.windows.len());
        if release {
            let i = position.round() as usize;
            let selected = session.windows[i];
            if i != 0
                && Window::eligible(selected.hwnd) == Some(selected)
                && GetForegroundWindow() == self.front.hwnd
            {
                self.session = None;
                dock::restore(selected.hwnd);
            }
            return false;
        }
        session.preview.show(&session.windows, position)
    }
}

#[derive(Default)]
pub struct Manager {
    trigger: u8,
    rx: Option<Receiver<Option<Edge>>>,
    drag: Option<Drag>,
    recent: Vec<Window>,
    last: HWND,
}

impl Manager {
    pub fn tick(&mut self, cfg: &AppConfig) -> Option<u32> {
        let trigger = if cfg.window_swipe {
            cfg.swipe_trigger as u8
        } else {
            0
        };
        if self.trigger != trigger {
            if self.rx.is_none() {
                let (tx, rx) = mpsc::channel();
                let thread = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
                EDGES.set((tx, thread)).ok()?;
                self.rx = Some(rx);
                notch::hook::install();
            }
            self.drag = None;
            self.recent.clear();
            self.last = HWND::default();
            self.trigger = trigger;
            if let Some(rx) = &self.rx {
                while rx.try_recv().is_ok() {}
            }
            ENABLED.store(trigger, Ordering::Release);
        }
        if trigger == 0 {
            return None;
        }
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd != self.last {
                self.drag = None;
                self.last = hwnd;
                if let Some(front) = Window::eligible(hwnd) {
                    self.recent.retain(|w| w.hwnd != hwnd);
                    self.recent.insert(0, front);
                    self.recent.truncate(128);
                }
            }
            while let Ok(edge) = self.rx.as_ref()?.try_recv() {
                let Some(edge) = edge else {
                    self.drag = None;
                    continue;
                };
                if edge.trigger != trigger {
                    continue;
                }
                if hwnd.0 as isize != edge.foreground {
                    self.drag = None;
                    continue;
                }
                if edge.down {
                    self.drag = Window::origin(hwnd).map(|front| Drag {
                        start: edge.point,
                        front,
                        session: None,
                        recent: self.recent.clone(),
                    });
                } else if let Some(mut drag) = self.drag.take() {
                    drag.update(edge.point, true, cfg);
                }
            }
            let drag = self.drag.as_mut()?;
            let mut point = POINT::default();
            if GetCursorPos(&mut point).is_err() || !drag.update(point, false, cfg) {
                self.drag = None;
                return None;
            }
            Some(
                drag.session
                    .as_ref()
                    .map_or_else(|| frame_rate::target_fps(cfg), |s| s.fps),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missed_release_recovers_and_disabled_gesture_consumes_its_own_release() {
        let (tx, rx) = mpsc::channel();
        let thread = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
        assert!(EDGES.set((tx, thread)).is_ok());
        let back = MSLLHOOKSTRUCT {
            mouseData: 1 << 16,
            ..Default::default()
        };
        ENABLED.store(Trigger::Back as u8, Ordering::Release);
        assert!(!button(WM_XBUTTONDOWN, &back, || true));
        assert!(button(WM_XBUTTONDOWN, &back, || false));
        assert!(button(WM_XBUTTONDOWN, &back, || false));
        ENABLED.store(0, Ordering::Release);
        assert!(button(WM_XBUTTONUP, &back, || false));
        assert!(!button(WM_XBUTTONDOWN, &back, || false));
        assert!(!button(WM_XBUTTONUP, &back, || false));
        let events: Vec<_> = rx.try_iter().map(|edge| edge.map(|e| e.down)).collect();
        assert_eq!(events, [Some(true), None, Some(true), Some(false)]);
    }

    #[test]
    fn gesture_defaults_are_opt_in_and_preserve_navigation() {
        let cfg = AppConfig::default();
        assert!(!cfg.window_swipe);
        assert_eq!(cfg.swipe_trigger, Trigger::AltLeft);
        assert_eq!(binding(WM_LBUTTONDOWN, 0, false), None);
        assert_eq!(binding(WM_LBUTTONDOWN, 0, true), Some(Trigger::AltLeft));
        assert_eq!(binding(WM_LBUTTONUP, 0, false), Some(Trigger::AltLeft));
        assert_eq!(binding(WM_XBUTTONDOWN, 1, false), Some(Trigger::Back));
        assert_eq!(binding(WM_XBUTTONUP, 2, false), Some(Trigger::Forward));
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
    fn all_windows_are_reachable_from_a_short_run_up() {
        assert_eq!(position(0, 180., 240, 11), 0.);
        assert_eq!(position(120, 180., 240, 11), 1.);
        assert_eq!(position(240, 180., 240, 11), 10.);
        assert_eq!(position(0, 180., 0, 2), 0.);
    }

    #[test]
    fn old_settings_load_disabled_and_side_button_round_trips() {
        let mut json = serde_json::to_value(AppConfig::default()).unwrap();
        json.as_object_mut().unwrap().remove("window_swipe");
        json.as_object_mut().unwrap().remove("swipe_trigger");
        let mut cfg: AppConfig = serde_json::from_value(json).unwrap();
        assert!(!cfg.window_swipe);
        assert_eq!(cfg.swipe_trigger, Trigger::AltLeft);
        cfg.window_swipe = true;
        cfg.swipe_trigger = Trigger::Forward;
        let read: AppConfig = serde_json::from_value(serde_json::to_value(cfg).unwrap()).unwrap();
        assert!(read.window_swipe);
        assert_eq!(read.swipe_trigger, Trigger::Forward);
    }

    #[test]
    fn slide_is_reversible_and_bounded() {
        let path = [0, 85, 120, 225, 800, 361, 90, 15, -125];
        assert_eq!(
            path.map(|x| position(x, 200., 900, 4).round() as usize),
            [0, 0, 1, 1, 3, 2, 0, 0, 0]
        );
    }
}
