//! One non-activating preview surface. Windows composites the two visible
//! windows directly. No desktop capture, pixel copies or image cache.
use super::Window;
use windows::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
};

struct Thumbnail(isize);
impl Drop for Thumbnail {
    fn drop(&mut self) {
        unsafe {
            let _ = DwmUnregisterThumbnail(self.0);
        }
    }
}

struct Slide {
    index: usize,
    image: Option<(Thumbnail, SIZE)>,
}

impl Slide {
    unsafe fn new(panel: HWND, window: Window, index: usize) -> Self {
        let image = (|| {
            if Window::eligible(window.hwnd) != Some(window)
                || !crate::dock::preview_allowed(window.hwnd)
            {
                return None;
            }
            let handle = Thumbnail(DwmRegisterThumbnail(panel, window.hwnd).ok()?);
            let size = DwmQueryThumbnailSourceSize(handle.0).ok()?;
            (size.cx > 0 && size.cy > 0).then_some((handle, size))
        })();
        Self { index, image }
    }

    unsafe fn place(&mut self, viewport: RECT, offset: i32) {
        let Some((thumb, size)) = &self.image else {
            return;
        };
        let mut props = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_VISIBLE,
            ..Default::default()
        };
        if let Some((src, dst)) = fit(viewport, *size, offset) {
            props.dwFlags |= DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY;
            props.rcDestination = dst;
            props.rcSource = src;
            props.opacity = 255;
            props.fVisible = TRUE;
        }
        if DwmUpdateThumbnailProperties(thumb.0, &props).is_err() {
            self.image = None;
        }
    }
}

// Clip the source by exactly the fraction that slid outside the panel.
// Clamping only the destination would stretch the window as it leaves.
fn fit(view: RECT, size: SIZE, offset: i32) -> Option<(RECT, RECT)> {
    let w = view.right - view.left;
    let h = view.bottom - view.top;
    let ratio = (w as f32 / size.cx as f32).min(h as f32 / size.cy as f32);
    let width = (size.cx as f32 * ratio).round() as i32;
    let height = (size.cy as f32 * ratio).round() as i32;
    let x = view.left + (w - width) / 2 + offset;
    let y = view.top + (h - height) / 2;
    let dst = RECT {
        left: x.max(view.left),
        top: y,
        right: (x + width).min(view.right),
        bottom: y + height,
    };
    if dst.right <= dst.left || height == 0 {
        return None;
    }
    let source_x = |edge| ((edge - x) as f32 * size.cx as f32 / width as f32).round() as i32;
    let src = RECT {
        left: source_x(dst.left),
        right: source_x(dst.right),
        top: 0,
        bottom: size.cy,
    };
    (src.right > src.left).then_some((src, dst))
}

pub(super) struct Panel {
    hwnd: HWND,
    viewport: RECT,
    pub monitor: usize,
    pub screen_left: i32,
    pub scale: f32,
    reduced: bool,
    last: Option<f32>,
    slides: Vec<Slide>,
}

impl Drop for Panel {
    fn drop(&mut self) {
        self.slides.clear();
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

fn bounds(work: RECT) -> RECT {
    let mx = (work.right - work.left) / 9;
    let my = (work.bottom - work.top) / 9;
    RECT {
        left: work.left + mx,
        top: work.top + my,
        right: work.right - mx,
        bottom: work.bottom - my,
    }
}

impl Panel {
    pub unsafe fn new(start: POINT) -> Option<Self> {
        let screen = MonitorFromPoint(start, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(screen, &mut info).as_bool() {
            return None;
        }
        let monitor = crate::notch::window::monitor_rects()
            .iter()
            .position(|r| *r == info.rcMonitor)
            .unwrap_or(0);
        let (mut x, mut y) = (96, 96);
        let _ = GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        let scale = x as f32 / 96.;
        let r = bounds(info.rcWork);
        let width = r.right - r.left;
        let height = r.bottom - r.top;
        let inset = (12. * scale).round() as i32;
        let viewport = RECT {
            left: inset,
            right: width - inset,
            top: inset,
            bottom: height - inset * 4,
        };
        if viewport.bottom <= viewport.top || viewport.right <= viewport.left {
            return None;
        }
        let instance: HINSTANCE = GetModuleHandleW(None).ok()?.into();
        let class = w!("VenuWindowSwipe");
        let _ = RegisterClassW(&WNDCLASSW {
            hInstance: instance,
            lpszClassName: class,
            lpfnWndProc: Some(proc),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT,
            class,
            None,
            WS_POPUP,
            r.left,
            r.top,
            width,
            height,
            None,
            None,
            instance,
            None,
        )
        .ok()?;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&DWMWCP_ROUND as *const DWM_WINDOW_CORNER_PREFERENCE).cast(),
            4,
        );
        Some(Self {
            hwnd,
            viewport,
            monitor,
            screen_left: info.rcMonitor.left,
            scale,
            reduced: crate::gui::motion::system_reduced(),
            last: None,
            slides: Vec::with_capacity(2),
        })
    }

    pub unsafe fn show(&mut self, windows: &[Window], position: f32) -> bool {
        let selected = position.round() as usize;
        let pos = if self.reduced {
            selected as f32
        } else {
            position
        };
        if self.last == Some(pos) {
            return true;
        }
        let first = pos.floor() as usize;
        let last = pos.ceil() as usize;
        self.slides.retain(|s| (first..=last).contains(&s.index));
        let stride = self.viewport.right;
        for (index, &window) in windows.iter().enumerate().take(last + 1).skip(first) {
            if !self.slides.iter().any(|s| s.index == index) {
                self.slides.push(Slide::new(self.hwnd, window, index));
            }
        }
        for slide in &mut self.slides {
            slide.place(
                self.viewport,
                ((slide.index as f32 - pos) * stride as f32).round() as i32,
            );
        }
        let missing = self
            .slides
            .iter()
            .any(|s| s.index == selected && s.image.is_none());
        if self.last.map(|p| p.round() as usize) != Some(selected)
            || GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) != missing as isize
        {
            let Window { hwnd, pid } = windows[selected];
            let title = if pid == 0 {
                "Desktop".to_owned()
            } else if pid == std::process::id() {
                // The Settings thread can be waiting for the config lock.
                "Venu Settings".to_owned()
            } else {
                let mut buf = [0; 256];
                let n = GetWindowTextW(hwnd, &mut buf).max(0) as usize;
                String::from_utf16_lossy(&buf[..n])
            };
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, missing as isize);
            let status = if pid == 0 {
                ""
            } else if missing {
                "Preview unavailable   ·   "
            } else if IsIconic(hwnd).as_bool() {
                "Minimized   ·   "
            } else {
                ""
            };
            let caption = format!(
                "{} / {}     {}{}\0",
                selected + 1,
                windows.len(),
                status,
                title
            );
            let text: Vec<u16> = caption.encode_utf16().collect();
            let _ = SetWindowTextW(self.hwnd, windows::core::PCWSTR(text.as_ptr()));
            let _ = InvalidateRect(self.hwnd, None, false);
        }
        if self.last.is_none() {
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            let _ = UpdateWindow(self.hwnd);
        }
        self.last = Some(pos);
        true
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => return LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut paint);
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            let brush = CreateSolidBrush(COLORREF(0x271e20));
            FillRect(dc, &rect, brush);
            let _ = DeleteObject(brush);
            let mut caption = [0; 350];
            let n = GetWindowTextW(hwnd, &mut caption).max(0) as usize;
            let unit = (GetDpiForWindow(hwnd) as f32 / 96. * 12.).round() as i32;
            if GetWindowLongPtrW(hwnd, GWLP_USERDATA) == 0 {
                rect.top = rect.bottom - unit * 4;
            }
            rect.left += unit * 2;
            rect.right -= unit * 2;
            let font = CreateFontW(
                -unit * 5 / 4,
                0,
                0,
                0,
                FW_SEMIBOLD.0 as i32,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                w!("Segoe UI"),
            );
            let old = SelectObject(dc, font);
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF(0xfff5f7));
            DrawTextW(
                dc,
                &mut caption[..n],
                &mut rect,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
            SelectObject(dc, old);
            let _ = DeleteObject(font);
            let _ = EndPaint(hwnd, &paint);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, w, l)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "uses two disposable offscreen windows on a Windows desktop"]
    fn swipe_preview_probe() {
        use std::time::{Duration, Instant};
        use windows::core::HSTRING;
        unsafe {
            if std::env::var_os("VENU_SWIPE_TEST_CHILD").is_some() {
                let mut handles = Vec::new();
                for i in 0..2 {
                    let name =
                        HSTRING::from(format!("Venu swipe probe {}-{i}", std::process::id()));
                    let hwnd = CreateWindowExW(
                        WINDOW_EX_STYLE::default(),
                        w!("STATIC"),
                        &name,
                        WS_POPUP | WS_CAPTION | WS_MINIMIZEBOX,
                        -24000,
                        -24000,
                        1024,
                        768,
                        None,
                        None,
                        None,
                        None,
                    )
                    .unwrap();
                    let _ = ShowWindow(
                        hwnd,
                        if i == 0 {
                            SW_SHOWNOACTIVATE
                        } else {
                            SW_SHOWMINNOACTIVE
                        },
                    );
                    handles.push(hwnd);
                }
                let start = Instant::now();
                while start.elapsed().as_secs() < 6
                    && handles.iter().any(|&h| IsWindow(h).as_bool())
                {
                    let mut msg = MSG::default();
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&msg);
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
                return;
            }
            let mut child = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["swipe_preview_probe", "--ignored"])
                .env("VENU_SWIPE_TEST_CHILD", "1")
                .spawn()
                .unwrap();
            let start = Instant::now();
            let windows = [0, 1].map(|i| {
                let name = HSTRING::from(format!("Venu swipe probe {}-{i}", child.id()));
                loop {
                    if let Ok(h) = FindWindowW(w!("STATIC"), &name) {
                        if let Some(window) = Window::eligible(h) {
                            break window;
                        }
                    }
                    assert!(start.elapsed().as_secs() < 4);
                    std::thread::sleep(Duration::from_millis(10));
                }
            });
            // Establish a baseline after the shell has processed both shows.
            DwmFlush().unwrap();
            let before = GetForegroundWindow();
            let rect = |w: Window| {
                let mut r = RECT::default();
                GetWindowRect(w.hwnd, &mut r).unwrap();
                r
            };
            let original = windows.map(rect);
            assert_eq!(original[0].left, -24000);
            assert!(IsIconic(windows[1].hwnd).as_bool());
            let list = super::super::candidates(windows[0], &windows);
            assert_eq!(&list[..2], &windows);
            let desktop = Window::origin(GetShellWindow()).unwrap();
            assert_eq!(desktop.pid, 0);
            let from_desktop = super::super::candidates(desktop, &windows);
            assert_eq!(&from_desktop[..3], &[desktop, windows[0], windows[1]]);
            let mut panel = Panel::new(POINT::default()).unwrap();
            SetWindowPos(
                panel.hwnd,
                None,
                -27000,
                -27000,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOSIZE,
            )
            .unwrap();
            panel.reduced = false;
            for position in [0., 0.25, 0.5, 0.75, 1., 0.75, 0.] {
                assert!(panel.show(&windows, position));
                assert_eq!(
                    panel.slides.len(),
                    if position.fract() == 0. { 1 } else { 2 }
                );
                assert!(panel.slides.iter().all(|s| s.image.is_some()));
                assert_eq!(GetForegroundWindow(), before);
                assert_eq!(windows.map(rect), original);
            }
            panel.slides[0].image = None;
            assert!(panel.show(&windows, 0.1));
            assert_eq!(GetWindowLongPtrW(panel.hwnd, GWLP_USERDATA), 1);
            panel.reduced = true;
            assert!(panel.show(&windows, 0.65));
            assert_eq!(panel.slides.len(), 1);
            assert_eq!(panel.slides[0].index, 1);
            let popup = panel.hwnd;
            drop(panel);
            assert!(!IsWindow(popup).as_bool());
            assert_eq!(original, windows.map(rect));
            assert!(IsIconic(windows[1].hwnd).as_bool());
            for w in windows {
                let _ = PostMessageW(w.hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            assert!(child.wait().unwrap().success());
        }
    }

    #[test]
    fn preview_stays_inside_negative_monitor_work_area() {
        let work = RECT {
            left: -1920,
            top: -120,
            right: 0,
            bottom: 900,
        };
        let panel = bounds(work);
        assert!(panel.left > work.left && panel.right < 0);
        assert!(panel.top > work.top && panel.bottom < work.bottom);
    }

    #[test]
    fn sliding_crops_without_squashing_either_window() {
        let view = RECT {
            left: 10,
            top: 10,
            right: 1010,
            bottom: 610,
        };
        let size = SIZE { cx: 2000, cy: 1000 };
        let (left, a) = fit(view, size, -250).unwrap();
        let (right, b) = fit(view, size, 750).unwrap();
        assert_eq!(
            (left.left, left.right, a.left, a.right),
            (500, 2000, 10, 760)
        );
        assert_eq!(
            (right.left, right.right, b.left, b.right),
            (0, 500, 760, 1010)
        );
        assert_eq!((a.top, a.bottom), (60, 560));
        assert!(fit(view, size, -1000).is_none());
    }
}
