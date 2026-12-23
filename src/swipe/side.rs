//! A side mouse button as the hold key.
//!
//! The mouse hook holds the press back so the app underneath does not go back
//! or forward a page mid-gesture. A quick tap that never became a gesture is
//! sent on afterwards. Windows does not count a held-back press as down, so
//! the button's state is tracked here.

use super::{conflict, other_shortcut, wake, HINT_DELAY};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, Ordering};
use windows::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*};

/// Saved in the config, so these names must stay stable.
pub const BACK: &str = "Mouse Back";
pub const FORWARD: &str = "Mouse Forward";

/// The side button set as the hold key, as a virtual key. Zero for none.
static ARMED: AtomicU16 = AtomicU16::new(0);
/// Settings is waiting for a new key, so side buttons go to it untouched.
static RECORDING: AtomicBool = AtomicBool::new(false);
/// The button being held back right now, and when it went down.
static HELD: AtomicU16 = AtomicU16::new(0);
static SINCE: AtomicU32 = AtomicU32::new(0);
/// This press browsed windows or was cancelled, so it is not a tap.
static USED: AtomicBool = AtomicBool::new(false);
/// A quick release waiting for the overlay thread to send it on.
static TAP: AtomicU16 = AtomicU16::new(0);

pub(super) fn from_name(name: &str) -> Option<u16> {
    match name {
        BACK => Some(VK_XBUTTON1.0),
        FORWARD => Some(VK_XBUTTON2.0),
        _ => None,
    }
}

pub(super) fn is_side(key: u16) -> bool {
    key == VK_XBUTTON1.0 || key == VK_XBUTTON2.0
}

pub(super) fn arm(key: u16) {
    ARMED.store(if is_side(key) { key } else { 0 }, Ordering::Release);
}

pub fn set_recording(on: bool) {
    RECORDING.store(on, Ordering::Release);
}

pub(super) fn held(key: u16) -> bool {
    is_side(key) && HELD.load(Ordering::Acquire) == key
}

pub(super) fn mark_used() {
    USED.store(true, Ordering::Release);
}

pub(super) fn tap_waiting() -> bool {
    TAP.load(Ordering::Acquire) != 0
}

fn button(info: &MSLLHOOKSTRUCT) -> u16 {
    match (info.mouseData >> 16) as u16 {
        XBUTTON1 => VK_XBUTTON1.0,
        XBUTTON2 => VK_XBUTTON2.0,
        _ => 0,
    }
}

/// A side button went down. Returns whether to hold it back.
pub(crate) fn press(info: &MSLLHOOKSTRUCT) -> bool {
    let key = button(info);
    if key == 0
        || key != ARMED.load(Ordering::Acquire)
        || RECORDING.load(Ordering::Acquire)
        // Our own replayed tap arrives here too.
        || info.flags & LLMHF_INJECTED != 0
        // Ctrl + Back and the like belong to the app.
        || conflict(key)
        || other_shortcut(key)
    {
        return false;
    }
    USED.store(false, Ordering::Release);
    SINCE.store(info.time, Ordering::Release);
    HELD.store(key, Ordering::Release);
    true
}

/// A side button came up. Returns whether its press was held back, whatever
/// the settings say by now: a release must never arrive without its press.
pub(crate) fn release(info: &MSLLHOOKSTRUCT) -> bool {
    let key = button(info);
    if info.flags & LLMHF_INJECTED != 0 || !held(key) {
        return false;
    }
    if is_tap(SINCE.load(Ordering::Acquire), info.time) {
        TAP.store(key, Ordering::Release);
    }
    HELD.store(0, Ordering::Release);
    wake();
    true
}

/// Event times are milliseconds since startup and wrap after 49 days.
fn is_tap(down: u32, up: u32) -> bool {
    u128::from(up.wrapping_sub(down)) < HINT_DELAY.as_millis()
}

/// Send a tap on to the app. Runs on the overlay thread because the hook
/// must return at once.
pub(super) fn replay_tap() {
    let key = TAP.swap(0, Ordering::AcqRel);
    if key == 0 || USED.load(Ordering::Acquire) {
        return;
    }
    let data = if key == VK_XBUTTON1.0 {
        XBUTTON1
    } else {
        XBUTTON2
    };
    let event = |flags| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                mouseData: u32::from(data),
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let events = [event(MOUSEEVENTF_XDOWN), event(MOUSEEVENTF_XUP)];
    unsafe {
        SendInput(&events, std::mem::size_of::<INPUT>() as i32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(data: u16, time: u32, flags: u32) -> MSLLHOOKSTRUCT {
        MSLLHOOKSTRUCT {
            mouseData: u32::from(data) << 16,
            time,
            flags,
            ..Default::default()
        }
    }

    // One test, because the state is shared by the whole process.
    #[test]
    fn side_button_is_held_back_and_only_a_quick_unused_press_is_a_tap() {
        let back = VK_XBUTTON1.0;
        assert!(!release(&event(XBUTTON1, 0, 0)), "nothing was held back");
        arm(0x46);
        assert!(!press(&event(XBUTTON1, 0, 0)), "a keyboard key is set");
        arm(back);
        assert!(!press(&event(XBUTTON2, 0, 0)), "the other side button");
        assert!(!press(&event(XBUTTON1, 0, LLMHF_INJECTED)));
        set_recording(true);
        assert!(!press(&event(XBUTTON1, 0, 0)), "Settings needs the press");
        set_recording(false);

        // The state from here on stands in for an accepted press, which also
        // depends on the real keyboard.
        HELD.store(back, Ordering::Release);
        SINCE.store(1000, Ordering::Release);
        assert!(held(back) && !held(VK_XBUTTON2.0));
        assert!(!release(&event(XBUTTON1, 1100, LLMHF_INJECTED)));
        arm(0);
        assert!(
            release(&event(XBUTTON1, 1100, 0)),
            "settings changed mid-hold"
        );
        assert!(!held(back) && tap_waiting());
        mark_used();
        replay_tap();
        assert!(!tap_waiting());

        assert!(is_tap(u32::MAX - 10, 50));
        assert!(!is_tap(1000, 1300));
    }
}
