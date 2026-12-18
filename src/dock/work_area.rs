//! Reserve only the resting plate. The visible surface grows above it on hover.
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use windows::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::{MonitorFromRect, MONITORINFO, MONITOR_DEFAULTTONEAREST},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

pub const CALLBACK: u32 = WM_APP + 71;
pub static CHANGED: AtomicBool = AtomicBool::new(false);
static REGISTERED: AtomicIsize = AtomicIsize::new(0);

fn message(hwnd: HWND) -> APPBARDATA {
    APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        uCallbackMessage: CALLBACK,
        uEdge: ABE_BOTTOM,
        ..Default::default()
    }
}

pub fn release() {
    let id = REGISTERED.swap(0, Ordering::AcqRel);
    if id != 0 {
        unsafe {
            SHAppBarMessage(ABM_REMOVE, &mut message(HWND(id as _)));
        }
    }
}

#[derive(Default)]
pub struct Reservation {
    requested: Option<(RECT, i32, HWND, i32)>,
    granted: RECT,
}
impl Drop for Reservation {
    fn drop(&mut self) {
        release()
    }
}

impl Reservation {
    pub unsafe fn area(&mut self, hwnd: HWND, info: MONITORINFO, size: u32, scale: f32) -> RECT {
        let mut area = info.rcWork;
        let monitor = info.rcMonitor;
        let height = ((size.clamp(32, 72) as f32 * 1.63 + 8.) * scale).ceil() as i32;
        let shell = FindWindowW(w!("Shell_TrayWnd"), None).unwrap_or_default();
        let covered = super::taskbar::covered(MonitorFromRect(&monitor, MONITOR_DEFAULTTONEAREST));
        let key = (monitor, height, shell, covered);
        let changed = CHANGED.swap(false, Ordering::Relaxed);
        if self.requested.is_some_and(|(_, _, last, _)| last != shell) {
            release();
            self.requested = None;
        }
        let mut data = message(hwnd);
        if REGISTERED.load(Ordering::Acquire) == 0 {
            if shell.is_invalid() || SHAppBarMessage(ABM_NEW, &mut data) == 0 {
                return area;
            }
            REGISTERED.store(hwnd.0 as isize, Ordering::Release);
        }
        if self.requested != Some(key) || changed || area.bottom > self.granted.top {
            data.rc = RECT {
                top: monitor.bottom - height,
                ..monitor
            };
            SHAppBarMessage(ABM_QUERYPOS, &mut data);
            let bottom = bottom_edge(monitor.bottom, data.rc.bottom, covered);
            data.rc.top = (bottom - height).min(data.rc.bottom - 1);
            // Do not resend SETPOS for the position-change notification we generated.
            if self.requested != Some(key)
                || data.rc != self.granted
                || area.bottom > self.granted.top
            {
                SHAppBarMessage(ABM_SETPOS, &mut data);
                self.granted = data.rc;
                self.requested = Some(key);
            }
        }
        // rcWork already excludes our strip from the second refresh onward.
        area.bottom = bottom_edge(monitor.bottom, self.granted.bottom, covered);
        area
    }
}

fn bottom_edge(edge: i32, granted: i32, covered: i32) -> i32 {
    if covered > 0 && (0..=covered + 2).contains(&(edge - granted)) {
        edge
    } else {
        granted
    }
}

#[test]
fn shares_only_the_hidden_taskbars_space() {
    assert_eq!(bottom_edge(1440, 1392, 48), 1440);
    assert_eq!(bottom_edge(1440, 1438, 48), 1440);
    assert_eq!(bottom_edge(1440, 1392, 0), 1392);
    assert_eq!(bottom_edge(1440, 1310, 48), 1310);
}
