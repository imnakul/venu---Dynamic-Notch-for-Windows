use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetDC, IntersectRect, ReleaseDC, AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics, GetWindow, GetWindowRect,
    IsWindowVisible, RegisterClassW, SetLayeredWindowAttributes, SetWindowLongW, SetWindowPos,
    ShowWindow, UpdateLayeredWindow, GWL_EXSTYLE, GW_HWNDPREV, HMENU, HWND_NOTOPMOST, HWND_TOPMOST,
    LWA_ALPHA, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WINDOW_EX_STYLE, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::config::AppConfig;
use crate::overlay::d2d_renderer::{D2DRenderer, Edge};
use crate::overlay::gpu_strip::{Compositor, GpuStrip};

static CLASS_REGISTERED: AtomicBool = AtomicBool::new(false);

const CLASS_NAME: &str = "VenuOverlayClass";

fn ex_style(config: &AppConfig, composited: bool) -> WINDOW_EX_STYLE {
    let mut style = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    if config.always_on_top {
        style |= WS_EX_TOPMOST;
    }
    if config.click_through {
        style |= WS_EX_TRANSPARENT;
    }
    if composited {
        style |= WS_EX_NOREDIRECTIONBITMAP;
    }
    style
}

pub struct Win32OverlayWindow {
    hwnd: HWND,
    /// Scrolled by the desktop compositor; `None` draws every frame here.
    gpu: Option<GpuStrip>,
    /// Windows that stayed above this one after it was raised.
    unbeaten: Vec<isize>,
    renderer: D2DRenderer,
    pub edge: Edge,
    offset: f32,
    width: u32,
    height: u32,
    x: i32,
    y: i32,
}

unsafe impl Send for Win32OverlayWindow {}
unsafe impl Sync for Win32OverlayWindow {}

impl Win32OverlayWindow {
    fn register_class() -> windows::core::Result<()> {
        if CLASS_REGISTERED.load(Ordering::SeqCst) {
            return Ok(());
        }

        unsafe {
            let instance = GetModuleHandleW(None)?;
            let class_name_hstr = HSTRING::from(CLASS_NAME);
            let wnd_class = WNDCLASSW {
                hInstance: instance.into(),
                lpszClassName: PCWSTR(class_name_hstr.as_ptr()),
                lpfnWndProc: Some(Self::wnd_proc),
                ..Default::default()
            };

            RegisterClassW(&wnd_class);
            CLASS_REGISTERED.store(true, Ordering::SeqCst);
        }

        Ok(())
    }

    pub fn create(
        edge: Edge,
        config: &AppConfig,
        compositor: Option<&Compositor>,
    ) -> windows::core::Result<Self> {
        Self::register_class()?;

        let renderer = D2DRenderer::new()?;
        let class_name_hstr = HSTRING::from(CLASS_NAME);
        let title_hstr = HSTRING::from("VenuOverlay");

        let hwnd = unsafe {
            CreateWindowExW(
                ex_style(config, compositor.is_some()),
                PCWSTR(class_name_hstr.as_ptr()),
                PCWSTR(title_hstr.as_ptr()),
                WS_POPUP,
                0,
                0,
                100,
                100,
                None,
                HMENU::default(),
                GetModuleHandleW(None)?,
                None,
            )?
        };

        // Owns the window from here on, so a failure below destroys it.
        let mut window = Self {
            hwnd,
            gpu: None,
            unbeaten: Vec::new(),
            renderer,
            edge,
            offset: 0.0,
            width: 0,
            height: 0,
            x: 0,
            y: 0,
        };

        if let Some(compositor) = compositor {
            unsafe { SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)? };
            window.gpu = Some(GpuStrip::new(hwnd, compositor)?);
        }

        window.recalculate_geometry(config);
        window.show(true);

        Ok(window)
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn is_composited(&self) -> bool {
        self.gpu.is_some()
    }

    /// Visible windows stacked above this one that share some of its area.
    fn covered_by(&self, own: &[HWND]) -> Vec<isize> {
        let strip = RECT {
            left: self.x,
            top: self.y,
            right: self.x + self.width as i32,
            bottom: self.y + self.height as i32,
        };
        let mut above = Vec::new();
        let mut at = self.hwnd;
        unsafe {
            while let Ok(next) = GetWindow(at, GW_HWNDPREV) {
                at = next;
                let (mut rect, mut shared) = (RECT::default(), RECT::default());
                if !own.contains(&at)
                    && IsWindowVisible(at).as_bool()
                    && GetWindowRect(at, &mut rect).is_ok()
                    && IntersectRect(&mut shared, &rect, &strip).as_bool()
                {
                    above.push(at.0 as isize);
                }
            }
        }
        above
    }

    /// Raise the strip when another window has come to cover it. Raising it
    /// blindly on every frame made Windows restack the desktop each time.
    pub fn stay_on_top(&mut self, own: &[HWND]) {
        let above = self.covered_by(own);
        // One that went away or dropped below gets no free pass next time.
        self.unbeaten.retain(|w| above.contains(w));
        if above.iter().all(|w| self.unbeaten.contains(w)) {
            return;
        }
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        // Windows keeps some of its own surfaces above every app.
        self.unbeaten = self.covered_by(own);
    }

    pub fn recalculate_geometry(&mut self, config: &AppConfig) {
        unsafe {
            let screen_w = GetSystemMetrics(SM_CXSCREEN);
            let screen_h = GetSystemMetrics(SM_CYSCREEN);

            let pad = &config.padding;
            let thick = config.thickness as i32;

            let (x, y, w, h) = match self.edge {
                Edge::Top => (
                    pad.left as i32,
                    pad.top as i32,
                    (screen_w - pad.left as i32 - pad.right as i32).max(1),
                    thick,
                ),
                Edge::Bottom => (
                    pad.left as i32,
                    (screen_h - pad.bottom as i32 - thick).max(0),
                    (screen_w - pad.left as i32 - pad.right as i32).max(1),
                    thick,
                ),
                Edge::Left => (
                    pad.left as i32,
                    pad.top as i32,
                    thick,
                    (screen_h - pad.top as i32 - pad.bottom as i32).max(1),
                ),
                Edge::Right => (
                    (screen_w - pad.right as i32 - thick).max(0),
                    pad.top as i32,
                    thick,
                    (screen_h - pad.top as i32 - pad.bottom as i32).max(1),
                ),
            };

            self.x = x;
            self.y = y;
            self.width = w as u32;
            self.height = h as u32;

            // Update window styles (click-through & always-on-top)
            let style = ex_style(config, self.gpu.is_some());
            SetWindowLongW(self.hwnd, GWL_EXSTYLE, style.0 as i32);

            let hwnd_insert_after = if config.always_on_top {
                HWND_TOPMOST
            } else {
                HWND_NOTOPMOST
            };

            let _ = SetWindowPos(
                self.hwnd,
                hwnd_insert_after,
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }

    /// Returns whether the text only keeps moving if this keeps being called.
    /// `stale` asks for a repaint even if the text stands still.
    pub fn update_and_render(
        &mut self,
        config: &AppConfig,
        dt: f32,
        smooth: bool,
        stale: bool,
    ) -> windows::core::Result<bool> {
        if self.width == 0 || self.height == 0 {
            return Ok(false);
        }
        if let Some(gpu) = &mut self.gpu {
            return gpu.update(
                &mut self.renderer,
                self.width,
                self.height,
                config,
                self.edge,
                smooth,
            );
        }

        let speed = config.animation.velocity();
        let moving = speed != 0.0;
        if !moving && !stale {
            return Ok(false);
        }
        self.offset += speed * dt;
        if self.offset < 0.0 {
            self.offset += 100000.0;
        }

        match self
            .renderer
            .render_frame(self.width, self.height, config, self.offset, self.edge)
        {
            Ok(Some(mem_dc)) => unsafe {
                let screen_dc = GetDC(None);
                let p_dst = POINT {
                    x: self.x,
                    y: self.y,
                };
                let p_size = SIZE {
                    cx: self.width as i32,
                    cy: self.height as i32,
                };
                let p_src = POINT { x: 0, y: 0 };

                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };

                let res = UpdateLayeredWindow(
                    self.hwnd,
                    screen_dc,
                    Some(&p_dst),
                    Some(&p_size),
                    mem_dc,
                    Some(&p_src),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                );
                if let Err(e) = res {
                    eprintln!("[Win32OverlayWindow] UpdateLayeredWindow error: {:?}", e);
                }

                let _ = ReleaseDC(None, screen_dc);
            },
            Ok(None) => {}
            Err(e) => {
                eprintln!("[Win32OverlayWindow] render_frame error: {:?}", e);
            }
        }

        Ok(moving)
    }

    pub fn show(&self, visible: bool) {
        unsafe {
            if visible {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            } else {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

impl Drop for Win32OverlayWindow {
    fn drop(&mut self) {
        unsafe {
            if !self.hwnd.is_invalid() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}
