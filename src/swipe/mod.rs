//! The overlay thread owns the gesture, frozen window order and previews.
//! The shared mouse hook only consumes wheel input for the configured shortcut.
mod preview;
pub(crate) mod side;
pub(crate) use preview::{layout as preview_layout, visible_strip};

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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub enum Background {
    #[default]
    Frosted,
    Tint,
    None,
    Solid,
}

const HINT_DELAY: std::time::Duration = std::time::Duration::from_millis(300);

pub const SENSITIVITY: std::ops::RangeInclusive<u16> = 25..=200;

fn sensitivity(cfg: &AppConfig) -> u16 {
    let value = match cfg.swipe_trigger {
        Trigger::Swipe => cfg.swipe_sensitivity,
        Trigger::Scroll => cfg.scroll_sensitivity,
    };
    value.clamp(*SENSITIVITY.start(), *SENSITIVITY.end())
}

// Low byte holds a custom virtual key. High bits are required modifiers.
const ALT: u16 = 256;
const CTRL: u16 = 512;
const SHIFT: u16 = 1024;

pub fn custom_key(name: &str) -> Option<u16> {
    if let Some(button) = side::from_name(name) {
        return Some(button);
    }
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
        side::held(key) || pressed(VIRTUAL_KEY(key))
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
    DELTA.load(Ordering::Acquire) != 0 || side::tap_waiting()
}

pub(crate) fn wheel(info: &MSLLHOOKSTRUCT) -> bool {
    let key = WHEEL_KEY.load(Ordering::Acquire);
    if key == 0
        || info.flags & LLMHF_INJECTED != 0
        || !held(key)
        || conflict(key)
        || other_shortcut(key)
    {
        return false;
    }
    side::mark_used();
    let delta = (info.mouseData >> 16) as i16 as i32;
    if DELTA.fetch_add(delta, Ordering::AcqRel) == 0 {
        wake();
    }
    true
}

/// Cut the overlay thread's idle sleep short.
fn wake() {
    unsafe {
        let _ = PostThreadMessageW(
            THREAD.load(Ordering::Relaxed),
            WM_NULL,
            WPARAM(0),
            LPARAM(0),
        );
    }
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

pub(crate) fn position(
    dx: i32,
    step: f32,
    left: i32,
    right: i32,
    count: usize,
    sensitivity: u16,
) -> f32 {
    // A slower swipe must still reach the last window on a crowded screen.
    // Ease the extra distance back in near the edge. This mapping depends only
    // on displacement so reversing always retraces the same path.
    let travel = if dx < 0 { left } else { right }.max(1) as f32;
    let gain = sensitivity as f32 / 100.;
    let fraction = (dx.unsigned_abs() as f32 / travel).min(1.);
    let dx = dx as f32 * (gain + (1. - gain).max(0.) * fraction.powi(4));
    let remaining = count.saturating_sub(2);
    if dx <= 0. || remaining == 0 {
        return (1. + dx / step.min(left.max(1) as f32)).clamp(0., 1.);
    }
    let first = step.min(if remaining > 1 { travel / 2. } else { travel });
    if dx <= first || remaining == 1 {
        return 1. + (dx / first).min(1.);
    }
    let rest = step.min((travel - first) / (remaining - 1) as f32);
    2. + ((dx - first) / rest).min((remaining - 1) as f32)
}

#[derive(Default, Clone)]
pub(crate) struct Wheel {
    remainder: i64,
    last_step: Option<(Instant, i32)>,
    bonus: i32,
}

impl Wheel {
    pub(crate) fn steps(&mut self, delta: i32, sensitivity: u16) -> i32 {
        if delta == 0 {
            return 0;
        }
        self.steps_at(delta, sensitivity, Instant::now())
    }

    fn steps_at(&mut self, delta: i32, sensitivity: u16, now: Instant) -> i32 {
        // Keep fractional notches across frames, including precision wheels.
        const STEP: i64 = 120 * 100;
        self.remainder += i64::from(delta) * i64::from(sensitivity.min(100));
        let steps = (self.remainder / STEP) as i32;
        self.remainder %= STEP;
        if steps == 0 || sensitivity <= 100 {
            return steps;
        }
        // At high speeds the first notch after a pause or reversal must still
        // land on the adjacent window. Accelerate while slides overlap.
        let direction = steps.signum();
        let continuing = self.last_step.is_some_and(|(last, sign)| {
            sign == direction && now.duration_since(last).as_secs_f64() < motion::SWITCH_SECS
        });
        self.last_step = Some((now, direction));
        if !continuing {
            self.bonus = 0;
        }
        let extra = steps.abs() - i32::from(!continuing);
        self.bonus += extra * i32::from(sensitivity - 100);
        let accelerated = steps + direction * (self.bonus / 100);
        self.bonus %= 100;
        accelerated
    }
}

pub(crate) fn scroll_target(current: usize, steps: i32, count: usize) -> usize {
    (current as i32 - steps).clamp(0, count as i32 - 1) as usize
}

// Keep the current selection in a narrow band around each midpoint.
// Only the outline and release choice use this. The previews track dx directly.
fn swipe_selection(current: usize, pos: f32, pixels_to_position: impl FnOnce(i32) -> f32) -> usize {
    const MARGIN: f32 = 0.05;
    let delta = pos - current as f32;
    if delta.abs() <= 0.5 + MARGIN {
        return current;
    }
    // At the screen edge a whole window can be only a few pixels away.
    // Require two pixels past halfway unless we already reached the center.
    let direction = delta.signum();
    if delta.abs() < 1. {
        let behind = pixels_to_position(-2 * direction as i32);
        if (behind - current as f32) * direction <= 0.5 {
            return current;
        }
    }
    (pos - direction * MARGIN).round() as usize
}

pub(crate) fn selection_at(current: usize, at: impl Fn(i32) -> f32) -> (f32, usize) {
    let pos = at(0);
    (pos, swipe_selection(current, pos, at))
}

/// Each wheel step contributes its remaining distance over the existing
/// switch interval. Overlapping steps add speed without restarting the slide.
#[derive(Default, Clone)]
pub(crate) struct WheelSlide {
    pending: Vec<(f64, f32)>,
}

impl WheelSlide {
    pub(crate) fn settle_from(&mut self, pos: f32, target: usize, now: f64) {
        self.pending.clear();
        self.pending.push((now, target as f32 - pos));
    }

    pub(crate) fn advance(&mut self, from: usize, to: usize, now: f64) -> f32 {
        let mut remaining = 0.;
        self.pending.retain(|&(start, distance)| {
            let elapsed = (now - start) / motion::SWITCH_SECS;
            if elapsed >= 1. {
                return false;
            }
            remaining += distance * notch::anim::smoothstep(0., 1., (1. - elapsed) as f32);
            true
        });
        let shown = from as f32 - remaining;
        if from != to {
            let mut distance = to as f32 - from as f32;
            if distance * remaining < 0. {
                // Reverse from the displayed position. Don't finish an old
                // step first, or let its momentum carry past the new target.
                self.pending.clear();
                distance = to as f32 - shown;
            }
            if distance != 0. {
                self.pending.push((now, distance));
            }
        }
        shown
    }
}

struct Session {
    windows: Vec<Window>,
    preview: preview::Panel,
    fps: u32,
    target: usize,
    slide: WheelSlide,
    started: Instant,
}

impl Session {
    unsafe fn new(front: Window, start: POINT, recent: &[Window], cfg: &AppConfig) -> Option<Self> {
        let mut windows = candidates(front, recent);
        if windows.len() < 2 || windows.first() != Some(&front) {
            return None;
        }
        arrange(&mut windows);
        let preview = preview::Panel::new(
            start,
            &cfg.settings_window,
            cfg.switch_background,
            &cfg.notch.font_family,
        )?;
        let fps = cfg
            .frame_rate
            .target_fps(frame_rate::screen_hz(preview.monitor));
        Some(Self {
            windows,
            preview,
            fps,
            target: 1,
            slide: WheelSlide::default(),
            started: Instant::now(),
        })
    }

    unsafe fn update(
        &mut self,
        start: POINT,
        dx: i32,
        steps: i32,
        mode: Trigger,
        sensitivity: u16,
    ) {
        let pos = match mode {
            Trigger::Swipe => {
                let at = |offset| {
                    position(
                        dx + offset,
                        180. * self.preview.scale,
                        start.x - self.preview.screen.left,
                        self.preview.screen.right - 1 - start.x,
                        self.windows.len(),
                        sensitivity,
                    )
                };
                let (pos, target) = selection_at(self.target, at);
                self.target = target;
                pos
            }
            Trigger::Scroll => {
                let now = self.started.elapsed().as_secs_f64();
                let previous = self.target;
                self.target = scroll_target(previous, steps, self.windows.len());
                if self.preview.reduced {
                    self.target as f32
                } else {
                    self.slide.advance(previous, self.target, now)
                }
            }
        };
        self.preview.show(&self.windows, pos, self.target);
    }

    fn into_selection(self) -> Window {
        self.windows[self.target]
    }

    unsafe fn finish(self, front: HWND) {
        // Destroy the preview before checking focus and restoring the window.
        let selected = self.into_selection();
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
    hint_due: Option<Instant>,
    hint: Option<dock::SwitchPlate>,
    binding: Option<(Trigger, u16, u16)>,
    start: Option<POINT>,
    session: Option<Session>,
    wheel: Wheel,
    cancelled: bool,
    recent: Vec<Window>,
    last: HWND,
}

impl Manager {
    fn show_hint(&mut self, enabled: bool, deliberate: bool, now: Instant) -> bool {
        if deliberate || !enabled {
            self.hint = None;
            self.hint_due = None;
        } else if self.hint_due.is_some_and(|t| now >= t) {
            self.hint_due = None;
            return true;
        }
        false
    }

    fn reset(&mut self) {
        self.hint_due = None;
        self.hint = None;
        self.start = None;
        self.session = None;
        self.wheel = Wheel::default();
        self.cancelled = false;
    }

    pub fn tick(&mut self, cfg: &AppConfig) -> Option<u32> {
        let rate = self.step(cfg);
        if self.cancelled {
            side::mark_used();
        }
        // After the gesture has had its say: a quick flick is not a tap.
        side::replay_tap();
        rate
    }

    fn step(&mut self, cfg: &AppConfig) -> Option<u32> {
        let binding = cfg.window_swipe.then(|| {
            (
                cfg.swipe_trigger,
                shortcut(&cfg.swipe_key),
                sensitivity(cfg),
            )
        });
        if self.binding != binding {
            self.reset();
            self.binding = binding;
            WHEEL_KEY.store(0, Ordering::Release);
            DELTA.store(0, Ordering::Release);
            if binding.is_none() {
                self.recent.clear();
                self.last = HWND::default();
            }
            let key = binding.map_or(0, |(_, key, _)| key);
            let scroll = matches!(binding, Some((Trigger::Scroll, ..)));
            if scroll || side::is_side(key) {
                THREAD.store(
                    unsafe { windows::Win32::System::Threading::GetCurrentThreadId() },
                    Ordering::Release,
                );
                notch::hook::install();
            }
            if scroll {
                WHEEL_KEY.store(key, Ordering::Release);
            }
            side::arm(key);
        }
        let (mode, key, sensitivity) = binding?;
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
                if self.cancelled && mode == Trigger::Scroll {
                    WHEEL_KEY.store(key, Ordering::Release);
                }
                self.cancelled = false;
                return None;
            }
            let mut cursor = POINT::default();
            if self.cancelled
                || conflict(key)
                || other_shortcut(key)
                || GetCursorPos(&mut cursor).is_err()
            {
                self.reset();
                self.cancelled = down;
                if mode == Trigger::Scroll {
                    WHEEL_KEY.store(if down { 0 } else { key }, Ordering::Release);
                }
                return None;
            }
            if self.start.is_none() && cfg.switch_hint {
                self.hint_due = Some(Instant::now() + HINT_DELAY);
            }
            let start = *self.start.get_or_insert(cursor);
            let dx = cursor.x - start.x;
            let steps = self.wheel.steps(delta, sensitivity);
            if self.session.is_none() {
                let deliberate = match mode {
                    Trigger::Swipe => {
                        dx.abs() > (cursor.y - start.y).abs()
                            && (dx.abs() >= GetSystemMetrics(SM_CXDRAG).max(24)
                                || preview::at_edge(start, cursor.x))
                    }
                    // Show the current window on the first partial notch too.
                    Trigger::Scroll => delta != 0,
                };
                if self.show_hint(down && cfg.switch_hint, deliberate, Instant::now()) {
                    self.hint = preview::hint(cursor, mode);
                }
                if deliberate {
                    side::mark_used();
                    self.session = Window::origin(hwnd)
                        .and_then(|front| Session::new(front, start, &self.recent, cfg));
                    if self.session.is_none() {
                        self.cancelled = down;
                        if down && mode == Trigger::Scroll {
                            WHEEL_KEY.store(0, Ordering::Release);
                        }
                    }
                }
            }
            if let Some(session) = &mut self.session {
                session.update(start, dx, steps, mode, sensitivity);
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

// Query shortcut state only while the hold key is down. A second key
// disarms the gesture through release, including Alt+F4 and menu shortcuts.
fn other_shortcut(key: u16) -> bool {
    shortcut_keys(key).any(pressed)
}

fn shortcut_keys(key: u16) -> impl Iterator<Item = VIRTUAL_KEY> {
    // Include navigation, editing, numpad and punctuation shortcuts, but
    // leave Shift/Ctrl/Alt and their left and right variants to modifiers().
    (VK_BACK.0..=VK_RETURN.0)
        .chain(VK_PAUSE.0..=VK_F24.0)
        .chain(VK_OEM_1.0..=VK_OEM_102.0)
        .filter(move |&vk| vk != key)
        .map(VIRTUAL_KEY)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hint_only_appears_once_after_a_quiet_hold() {
        let start = Instant::now();
        let mut manager = Manager::default();
        let due = start + HINT_DELAY;
        manager.hint_due = Some(due);
        assert!(!manager.show_hint(true, false, start + std::time::Duration::from_millis(299)));
        assert!(manager.show_hint(true, false, start + std::time::Duration::from_millis(300)));
        assert!(!manager.show_hint(true, false, due));
        for (enabled, deliberate) in [(true, true), (false, false)] {
            manager.hint_due = Some(due);
            assert!(!manager.show_hint(enabled, deliberate, start));
            assert!(!manager.show_hint(true, false, due));
        }
        manager.hint_due = Some(due);
        manager.reset();
        assert!(!manager.show_hint(true, false, due));
        for vk in [VK_BACK, VK_DELETE, VK_F4, VK_LEFT, VK_OEM_1] {
            assert!(shortcut_keys(CTRL).any(|v| v == vk));
        }
        assert!(!shortcut_keys(VK_F4.0).any(|v| v == VK_F4));
        assert!(!shortcut_keys(ALT).any(|v| v == VK_LMENU || v == VK_MENU));
    }

    #[test]
    fn swipe_border_ignores_midpoint_jitter_in_both_directions() {
        let mut selected = 1;
        let mut advance = |pos| {
            selected = swipe_selection(selected, pos, |px| pos + px as f32 / 180.);
            selected
        };
        for p in [1.49, 1.51, 1.48, 1.54] {
            assert_eq!(advance(p), 1);
        }
        assert_eq!(advance(1.56), 2);
        for p in [1.5, 1.46, 1.51, 1.49] {
            assert_eq!(advance(p), 2);
        }
        assert_eq!(advance(1.44), 1);
        assert_eq!(advance(0.), 0);
        assert_eq!(advance(4.7), 5);
        assert_eq!(advance(1.), 1);
    }

    #[test]
    fn swipe_near_either_screen_edge_resists_one_pixel_reversals() {
        for sign in [-1, 1] {
            let mut selected = 1;
            let side = (1 + sign) as usize;
            for (dx, expected) in [
                (9, side),
                (5, side),
                (4, side),
                (5, side),
                (4, side),
                (0, 1),
                (4, 1),
                (5, 1),
                (9, side),
            ] {
                let at = |offset| position(dx * sign + offset, 180., 9, 9, 3, 100);
                selected = swipe_selection(selected, at(0), at);
                assert_eq!(selected, expected);
            }
        }
    }

    #[test]
    fn wheel_bursts_and_reversals_continue_from_the_visible_position() {
        let mut slide = WheelSlide::default();
        let duration = motion::SWITCH_SECS;
        assert_eq!(slide.advance(1, 2, 0.), 1.);
        let halfway = slide.advance(2, 5, duration / 2.);
        assert_eq!(halfway, 1.5);
        let mut last = halfway;
        for frame in 1..=8 {
            let pos = slide.advance(5, 5, duration * (0.5 + frame as f64 / 16.));
            assert!(pos > last && pos < 5.);
            last = pos;
        }
        assert_eq!(slide.advance(5, 0, duration), last);
        for frame in 1..=16 {
            let pos = slide.advance(0, 0, duration * (1. + frame as f64 / 16.));
            assert!(pos < last && pos >= 0.);
            last = pos;
        }
        assert_eq!(last, 0.);
        assert!(slide.pending.is_empty());
    }

    #[test]
    fn wheel_accumulates_high_resolution_input_and_reverses() {
        let mut wheel = Wheel::default();
        assert_eq!(
            [30, 60, 30, -240, 120].map(|x| wheel.steps(x, 100)),
            [0, 0, 1, -2, 1]
        );
    }

    #[test]
    fn sensitivity_matches_the_selected_gesture_and_persists() {
        let cfg = AppConfig {
            swipe_sensitivity: 50,
            scroll_sensitivity: 150,
            ..Default::default()
        };
        let mut saved: AppConfig =
            serde_json::from_value(serde_json::to_value(cfg).unwrap()).unwrap();
        assert_eq!(sensitivity(&saved), 50);
        saved.swipe_trigger = Trigger::Scroll;
        assert_eq!(sensitivity(&saved), 150);
        saved.scroll_sensitivity = 0;
        assert_eq!(sensitivity(&saved), 25);
        saved.scroll_sensitivity = 65535;
        assert_eq!(sensitivity(&saved), 200);
    }

    #[test]
    fn slower_scrolling_accumulates_instead_of_skipping_windows() {
        let mut wheel = Wheel::default();
        assert_eq!(
            [120, 120, 120, 120, -120, -120].map(|d| wheel.steps(d, 50)),
            [0, 1, 0, 1, 0, -1]
        );
        assert_eq!(wheel.steps(480, 25), 1);
    }

    #[test]
    fn fast_wheel_keeps_the_previous_and_current_windows_reachable() {
        let mut wheel = Wheel::default();
        let mut index = 1;
        let start = Instant::now();
        for (ms, delta, expected) in [
            (0, 120, 0),
            (20, -120, 1),
            (40, -120, 3),
            (60, -120, 4),
            (80, 120, 3),
            (300, 120, 2),
            (500, 120, 1),
        ] {
            let steps = wheel.steps_at(delta, 200, start + std::time::Duration::from_millis(ms));
            index = scroll_target(index, steps, 5);
            assert_eq!(index, expected);
        }
        let mut precision = Wheel::default();
        assert_eq!(
            [60, 60, 120, 120].map(|d| precision.steps_at(d, 150, start)),
            [0, 1, 1, 2]
        );
        assert_eq!(Wheel::default().steps_at(360, 150, start), 4);
    }

    #[test]
    fn sensitivity_changes_swipe_distance_in_both_directions() {
        for dx in [-120, 120] {
            let index = |speed| position(dx, 180., 900, 900, 7, speed).round();
            assert_eq!(index(50), 1.);
            assert_ne!(index(100), 1.);
        }
        assert!(position(180, 180., 900, 900, 7, 150) > position(180, 180., 900, 900, 7, 100));
        assert!(position(150, 180., 900, 250, 12, 50) < position(150, 180., 900, 250, 12, 100));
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
        assert_eq!(shortcut(side::BACK), VK_XBUTTON1.0);
        assert_eq!(shortcut(side::FORWARD), VK_XBUTTON2.0);
        // Holding a side button must not count as its own conflicting key.
        assert!(!shortcut_keys(ALT).any(|v| side::is_side(v.0)));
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
        for speed in [25, 50, 100, 150, 200] {
            assert_eq!(position(-60, 180., 60, 240, 11, speed), 0.);
            assert_eq!(position(0, 180., 60, 240, 11, speed), 1.);
            assert_eq!(position(240, 180., 60, 240, 11, speed), 10.);
            assert_eq!(position(180, 180., 60, 240, 2, speed), 1.);
        }
    }

    #[test]
    fn legacy_settings_load_without_losing_preferences() {
        let mut json = serde_json::to_value(AppConfig::default()).unwrap();
        json.as_object_mut().unwrap().remove("swipe_key");
        json.as_object_mut().unwrap().remove("scroll_sensitivity");
        json.as_object_mut().unwrap().remove("swipe_sensitivity");
        json.as_object_mut().unwrap().remove("window_swipe");
        json.as_object_mut().unwrap().remove("swipe_trigger");
        json.as_object_mut().unwrap().remove("switch_hint");
        json.as_object_mut().unwrap().remove("switch_background");
        let legacy: AppConfig = serde_json::from_value(json.clone()).unwrap();
        assert!(legacy.switch_hint);
        assert_eq!(legacy.switch_background, Background::Frosted);
        assert!(!legacy.window_swipe);
        assert_eq!(legacy.swipe_key, "Alt");
        assert_eq!(legacy.swipe_sensitivity, 100);
        assert_eq!(legacy.scroll_sensitivity, 100);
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
            path.map(|x| position(x, 200., 900, 900, 4, 100).round() as usize),
            [1, 0, 0, 1, 2, 2, 3, 3, 1, 1, 0]
        );
    }
}
