//! The clean floor: the desktop wallpaper painted over the strip reserved for
//! the Dock. Without it, the shadows of windows that stop just above the strip
//! (tiling managers, snapped windows) fall into it and read as a dark band
//! across the whole screen, which the hidden taskbar used to cover.

use windows::{
    core::{w, Result},
    Win32::{
        Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
};

pub struct Floor {
    hwnd: HWND,
    at: RECT,
}

impl Drop for Floor {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            // PaintDesktop aligns the wallpaper to the screen, so the strip
            // continues the picture around it.
            if !PaintDesktop(dc).as_bool() {
                FillRect(dc, &ps.rcPaint, HBRUSH(GetStockObject(BLACK_BRUSH).0));
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_DPICHANGED => {
            let _ = InvalidateRect(hwnd, None, false);
            DefWindowProcW(hwnd, msg, w, l)
        }
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

impl Floor {
    pub unsafe fn new() -> Result<Self> {
        let h = GetModuleHandleW(None)?;
        let name = w!("VenuDockFloor");
        let _ = RegisterClassW(&WNDCLASSW {
            hInstance: h.into(),
            lpszClassName: name,
            lpfnWndProc: Some(proc),
            ..Default::default()
        });
        // Layered and transparent to input: clicks fall through to whatever
        // the floor covers, exactly as if it weren't there.
        let ex =
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT;
        let hwnd = CreateWindowExW(
            ex,
            name,
            w!("Venu Dock floor"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            h,
            None,
        )?;
        SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
        Ok(Self {
            hwnd,
            at: RECT::default(),
        })
    }

    /// Cover `strip` and sit directly under `below`, the lowest Dock surface.
    pub unsafe fn show(&mut self, strip: RECT, below: HWND) {
        if strip.right <= strip.left || strip.bottom <= strip.top {
            return self.hide();
        }
        let moved = self.at != strip;
        self.at = strip;
        let mut flags = SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW;
        if !moved {
            flags |= SWP_NOMOVE | SWP_NOSIZE;
        }
        let _ = SetWindowPos(
            self.hwnd,
            below,
            strip.left,
            strip.top,
            strip.right - strip.left,
            strip.bottom - strip.top,
            flags,
        );
        if moved {
            let _ = InvalidateRect(self.hwnd, None, false);
        }
    }

    pub fn hide(&mut self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }
}

/// Of two top-level windows, the one lower in the z-order.
pub unsafe fn lower(a: HWND, b: HWND) -> HWND {
    let mut next = GetWindow(a, GW_HWNDNEXT).unwrap_or_default();
    while !next.is_invalid() {
        if next == b {
            return b;
        }
        next = GetWindow(next, GW_HWNDNEXT).unwrap_or_default();
    }
    a
}
