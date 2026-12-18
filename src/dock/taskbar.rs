//! The small companion owns Explorer's temporary styles. A pipe closing
//! (including on a parent crash) or a stalled Dock releases them. No writes
//! to Windows preferences or to the user's auto-hide setting.
use std::{
    io::{Read, Write},
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
    time::Duration,
};
use windows::{
    core::w,
    Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*},
};

#[derive(Default)]
pub struct Guard(Option<Child>);
impl Guard {
    pub fn refresh(&mut self) {
        if let Some(c) = self.0.as_mut() {
            if matches!(c.try_wait(), Ok(None)) {
                if let Some(pipe) = c.stdin.as_mut() {
                    let _ = pipe.write_all(b"D");
                }
                return;
            }
        }
        let Ok(path) = std::env::current_exe() else {
            return;
        };
        if let Ok(mut child) = Command::new(path)
            .arg("--dock-taskbar-guard")
            .creation_flags(0x08000000) // CREATE_NO_WINDOW
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(pipe) = child.stdin.as_mut() {
                let _ = pipe.write_all(b"D");
            }
            self.0 = Some(child);
        }
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(c) = self.0.as_mut() {
            drop(c.stdin.take());
            // Finish restoration before a rapid re-enable can inherit it.
            for _ in 0..30 {
                if !matches!(c.try_wait(), Ok(None)) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
}

const MASK: u32 = WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0;
unsafe fn style(h: HWND) -> u32 {
    GetWindowLongW(h, GWL_EXSTYLE) as u32
}

unsafe fn bars() -> Vec<HWND> {
    let mut list = vec![];
    let desktop = GetShellWindow();
    if desktop.is_invalid() {
        return list;
    }
    let mut shell = 0;
    GetWindowThreadProcessId(desktop, Some(&mut shell));
    for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut prev = HWND::default();
        while let Ok(h) = FindWindowExW(None, prev, class, None) {
            if h == prev || h.is_invalid() {
                break;
            }
            prev = h;
            let mut owner = 0;
            GetWindowThreadProcessId(h, Some(&mut owner));
            if shell != 0 && owner == shell {
                list.push(h);
            }
        }
    }
    list
}
unsafe fn attributes(h: HWND) -> Option<(COLORREF, u8, LAYERED_WINDOW_ATTRIBUTES_FLAGS)> {
    let (mut key, mut alpha, mut flags) = (COLORREF(0), 255, LWA_ALPHA);
    GetLayeredWindowAttributes(h, Some(&mut key), Some(&mut alpha), Some(&mut flags)).ok()?;
    Some((key, alpha, flags))
}
unsafe fn invisible(h: HWND) -> bool {
    style(h) & MASK == MASK
        && attributes(h).is_some_and(|(_, a, f)| a == 0 && f.contains(LWA_ALPHA))
}

// The normal Windows taskbar still reserves some of the bottom edge.
// Subtract that part when claiming space for the replacement Dock.
pub unsafe fn covered(monitor: HMONITOR) -> i32 {
    for h in bars() {
        let mut r = RECT::default();
        if MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) == monitor
            && invisible(h)
            && GetWindowRect(h, &mut r).is_ok()
            && r.right - r.left > r.bottom - r.top
        {
            return r.bottom - r.top;
        }
    }
    0
}

struct Saved {
    hwnd: HWND,
    original: u32,
    attrs: Option<(COLORREF, u8, LAYERED_WINDOW_ATTRIBUTES_FLAGS)>,
}
impl Saved {
    unsafe fn read(hwnd: HWND) -> Option<Self> {
        let original = style(hwnd);
        let attrs = if original & WS_EX_LAYERED.0 != 0 {
            Some(attributes(hwnd)?)
        } else {
            None
        };
        Some(Self {
            hwnd,
            original,
            attrs,
        })
    }
    unsafe fn hide(&self) -> bool {
        let h = self.hwnd;
        if invisible(h) {
            return true;
        }
        let old = style(h);
        if old & MASK != MASK {
            SetWindowLongW(h, GWL_EXSTYLE, (old | MASK) as i32);
        }
        if style(h) & MASK == MASK
            && SetLayeredWindowAttributes(h, COLORREF(0), 0, LWA_ALPHA).is_ok()
        {
            return true;
        }
        self.restore();
        false
    }
    unsafe fn restore(&self) {
        let h = self.hwnd;
        if let Some((key, alpha, flags)) = self.attrs {
            let _ = SetLayeredWindowAttributes(h, key, alpha, flags);
        }
        SetWindowLongW(
            h,
            GWL_EXSTYLE,
            ((style(h) & !MASK) | (self.original & MASK)) as i32,
        );
    }
}

pub fn run_guard() {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let mut byte = [0];
        let mut input = std::io::stdin().lock();
        while input.read_exact(&mut byte).is_ok() && byte == *b"D" {
            if tx.send(()).is_err() {
                break;
            }
        }
    });
    let mut saved = Vec::<Saved>::new();
    unsafe {
        while rx.recv_timeout(Duration::from_secs(6)).is_ok() {
            let current = bars();
            saved.retain(|s| current.contains(&s.hwnd));
            for h in current {
                if let Some(s) = saved.iter().find(|s| s.hwnd == h) {
                    s.hide();
                } else if let Some(s) = Saved::read(h) {
                    if s.hide() {
                        saved.push(s);
                    }
                }
            }
        }
        let current = bars();
        for s in saved {
            if current.contains(&s.hwnd) {
                s.restore();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restores_original_window_styles() {
        unsafe {
            for ex in [WS_EX_TOOLWINDOW, WS_EX_TOOLWINDOW | WS_EX_LAYERED] {
                let h = CreateWindowExW(
                    ex,
                    w!("STATIC"),
                    w!("Guard test"),
                    WS_POPUP,
                    -30000,
                    -30000,
                    200,
                    40,
                    None,
                    None,
                    None,
                    None,
                )
                .unwrap();
                if ex.contains(WS_EX_LAYERED) {
                    SetLayeredWindowAttributes(h, COLORREF(0), 183, LWA_ALPHA).unwrap();
                }
                let before = style(h);
                let s = Saved::read(h).unwrap();
                assert!(s.hide() && invisible(h));
                assert!(s.hide());
                s.restore();
                assert_eq!(style(h), before);
                if ex.contains(WS_EX_LAYERED) {
                    assert_eq!(attributes(h).unwrap().1, 183);
                }
                let _ = DestroyWindow(h);
            }
        }
    }
}

#[test]
#[ignore = "briefly hides and restores Explorer taskbars with the release helper and opens the real tray"]
fn live_guard_probe() {
    use windows::Win32::System::Com::*;
    unsafe {
        let list = bars();
        assert!(!list.is_empty());
        let before = list.iter().map(|&h| style(h)).collect::<Vec<_>>();
        assert!(list.iter().all(|&h| !invisible(h)));
        let exe = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("venu.exe");
        let mut child = Command::new(exe)
            .arg("--dock-taskbar-guard")
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let mut pipe = child.stdin.take().unwrap();
        pipe.write_all(b"D").unwrap();
        std::thread::sleep(Duration::from_millis(400));
        let hidden = list.iter().filter(|&&h| invisible(h)).count();
        eprintln!("{hidden}/{} hidden, helper pid {}", list.len(), child.id());
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
        let layer = super::Layer::new(false).unwrap();
        let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let info = || {
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            assert!(GetMonitorInfoW(monitor, &mut info).as_bool());
            info
        };
        let original = info();
        let mut reservation = super::work_area::Reservation::default();
        let area = reservation.area(layer.hwnd, original, 48, 0, 1.);
        let during = info();
        eprintln!(
            "screen {}, Dock edge {}, work area {}",
            original.rcMonitor.bottom, area.bottom, during.rcWork.bottom
        );
        let visible = || {
            [
                w!("TopLevelWindowForOverflowXamlIsland"),
                w!("NotifyIconOverflowWindow"),
            ]
            .iter()
            .any(|&cls| FindWindowW(cls, None).is_ok_and(|h| IsWindowVisible(h).as_bool()))
        };
        let toggle = |expected: bool| {
            super::status::invoke().unwrap();
            for _ in 0..20 {
                std::thread::sleep(Duration::from_millis(70));
                if visible() == expected {
                    std::thread::sleep(Duration::from_millis(230));
                    return;
                }
            }
            panic!("Expected Windows tray visibility {expected}");
        };
        if visible() {
            toggle(false);
        }
        for _ in 0..2 {
            toggle(true);
            toggle(false);
        }
        eprintln!("tray opened and closed twice");
        drop(reservation);
        drop(pipe);
        let exit = child.wait().unwrap();
        CoUninitialize();
        assert!(exit.success());
        assert_eq!(before, list.iter().map(|&h| style(h)).collect::<Vec<_>>());
        assert_eq!(hidden, list.len());
        assert!(!visible());
        assert_eq!(info().rcWork, original.rcWork);
        assert_eq!(area.bottom, original.rcMonitor.bottom);
        assert_eq!(area.bottom - during.rcWork.bottom, 87);
    }
}
