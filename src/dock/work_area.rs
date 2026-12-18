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
    /// From the top of our strip to the bottom of the monitor, including the
    /// hidden taskbar's own reservation when we share it.
    floor: RECT,
}
impl Drop for Reservation {
    fn drop(&mut self) {
        release()
    }
}

impl Reservation {
    /// The strip of screen reserved for the Dock, in screen pixels.
    pub fn strip(&self) -> RECT {
        self.floor
    }
    pub unsafe fn area(
        &mut self,
        hwnd: HWND,
        info: MONITORINFO,
        size: u32,
        gap: u32,
        scale: f32,
    ) -> RECT {
        let mut area = info.rcWork;
        let monitor = info.rcMonitor;
        // The plate's height and a little room above it.
        let dock = ((size.clamp(32, 72) as f32 * 1.48 + 4.) * scale).ceil() as i32;
        let lift = lift(gap, scale, dock, monitor.bottom - monitor.top);
        let height = dock + lift;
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
        let bottom = bottom_edge(monitor.bottom, self.granted.bottom, covered);
        self.floor = RECT {
            top: self.granted.top,
            bottom,
            ..monitor
        };
        area.bottom = bottom - lift;
        area
    }
}

/// The space under the Dock, in pixels. It gives way first when the Dock and
/// the space together would take more than a fifth of the screen.
fn lift(gap: u32, scale: f32, dock: i32, screen: i32) -> i32 {
    let wanted = (gap.min(24) as f32 * scale).round() as i32;
    wanted.min(screen / 5 - dock).max(0)
}

#[test]
fn bottom_space_gives_way_before_the_dock() {
    assert_eq!(lift(0, 1., 86, 1080), 0);
    assert_eq!(lift(24, 1.5, 86, 1440), 36);
    assert_eq!(lift(99, 1., 86, 1080), 24);
    assert_eq!(lift(24, 2., 180, 900), 0);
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
