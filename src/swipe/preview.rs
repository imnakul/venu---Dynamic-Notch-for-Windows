//! One non-activating preview surface. Windows composites the visible
//! windows directly. No desktop capture, pixel copies or image cache.
use super::{Background, Trigger, Window};
use crate::dock::SwitchPlate;
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::{
                BeginBufferedPaint, BufferedPaintInit, BufferedPaintUnInit, EndBufferedPaint,
                BPBF_COMPATIBLEBITMAP,
            },
            HiDpi::*,
            WindowsAndMessaging::*,
        },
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
    title: Vec<u16>,
    rect: RECT,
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
        let Window { hwnd, pid } = window;
        let name = if pid == 0 {
            "Desktop".to_owned()
        } else if pid == std::process::id() {
            "Venu Settings".to_owned()
        } else {
            let mut buf = [0; 256];
            let n = GetWindowTextW(hwnd, &mut buf).max(0) as usize;
            let title = String::from_utf16_lossy(&buf[..n]);
            if title.is_empty() {
                "Window unavailable".into()
            } else if IsIconic(hwnd).as_bool() {
                format!("Minimized   ·   {title}")
            } else {
                title
            }
        };
        Self {
            index,
            image,
            title: name.encode_utf16().collect(),
            rect: RECT::default(),
        }
    }

    unsafe fn place(&mut self, viewport: RECT, distance: f32, clip: RECT) {
        let (card, emphasis) = layout(viewport, distance);
        self.rect = RECT {
            left: card.left.max(clip.left),
            right: card.right.min(clip.right),
            ..card
        };
        let Some((thumb, size)) = &self.image else {
            return;
        };
        let mut props = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_VISIBLE,
            ..Default::default()
        };
        let fitted = fit(card, clip, *size);
        if let Some((src, dst)) = fitted {
            props.dwFlags |= DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY;
            props.rcDestination = dst;
            props.rcSource = src;
            props.opacity = (156. + 99. * emphasis).round() as u8;
            props.fVisible = TRUE;
        }
        if DwmUpdateThumbnailProperties(thumb.0, &props).is_err() {
            self.image = None;
        } else {
            self.rect = fitted.map_or_else(RECT::default, |(_, dst)| dst);
        }
    }
}

// Share the visible range and the clip for passing cards with Settings.
pub(crate) fn visible_strip(
    view: RECT,
    len: usize,
    pos: f32,
    selected: usize,
) -> (usize, usize, RECT) {
    let mut first = (pos.floor() as usize).saturating_sub(1);
    let mut last = (pos.ceil() as usize + 1).min(len - 1);
    // When several notches arrive together, reserve the leading side
    // slot for the actual release target. Crop passing cards behind it.
    // Swap out the outermost neighbor to stay within four thumbnails.
    let delta = selected as f32 - pos;
    let mut clip = view;
    if delta.abs() > 1. {
        let center = layout(view, 0.).0;
        if delta > 0. {
            last = pos.ceil() as usize;
            clip.right = center.right;
        } else {
            first = pos.floor() as usize;
            clip.left = center.left;
        }
    }
    (first, last, clip)
}

// Adjacent cards trade the same amount of width. The gap stays constant
// even halfway through a reversal. The two outer cards peek in at the edges.
pub(crate) fn layout(view: RECT, distance: f32) -> (RECT, f32) {
    // Zero slope at the center and at either side prevents a hard reversal
    // in scale and brightness when a card passes through the middle.
    let strength = crate::notch::anim::smoothstep(0., 1., 1. - distance.abs());
    let width = (view.right - view.left) as f32;
    let height = (view.bottom - view.top) as f32;
    let x = (view.left + view.right) as f32 * 0.5 + width * 0.365 * distance;
    let y = (view.top + view.bottom) as f32 * 0.5;
    let half_w = width * (0.12 + 0.11 * strength);
    let half_h = height * (0.28 + 0.22 * strength);
    (
        RECT {
            left: (x - half_w).round() as i32,
            right: (x + half_w).round() as i32,
            top: (y - half_h).round() as i32,
            bottom: (y + half_h).round() as i32,
        },
        strength,
    )
}

// Crop a thumbnail as it crosses the panel edge, preserving its aspect.
fn fit(card: RECT, view: RECT, size: SIZE) -> Option<(RECT, RECT)> {
    let w = card.right - card.left;
    let h = card.bottom - card.top;
    let ratio = (w as f32 / size.cx as f32).min(h as f32 / size.cy as f32);
    let width = (size.cx as f32 * ratio).round() as i32;
    let height = (size.cy as f32 * ratio).round() as i32;
    let x = card.left + (w - width) / 2;
    let y = card.top + (h - height) / 2;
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

unsafe fn caption_font(unit: i32, family: &str) -> HFONT {
    CreateFontW(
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
        &HSTRING::from(family),
    )
}

/// Whether the font in `dc` has a letter for everything in `title`. GDI
/// draws an empty box for one it lacks instead of borrowing it elsewhere.
unsafe fn covers(dc: HDC, title: &[u16]) -> bool {
    let mut glyphs = vec![0u16; title.len()];
    let mut text = title.to_vec();
    text.push(0);
    let found = GetGlyphIndicesW(
        dc,
        PCWSTR(text.as_ptr()),
        title.len() as i32,
        glyphs.as_mut_ptr(),
        GGI_MARK_NONEXISTING_GLYPHS,
    );
    title.is_empty() || (found != GDI_ERROR as u32 && !glyphs.contains(&0xffff))
}

struct Paint {
    buffered: bool,
    /// The notch's font, and Windows' own for titles it has no letters for.
    font: HFONT,
    fallback: HFONT,
    accent: COLORREF,
    unit: i32,
    selected: usize,
    slides: Vec<Slide>,
}

impl Paint {
    /// Put the font this title can be written in onto `dc`.
    unsafe fn use_font(&self, dc: HDC, title: &[u16]) {
        SelectObject(dc, self.font);
        if !covers(dc, title) {
            SelectObject(dc, self.fallback);
        }
    }

    /// Keep the thumbnail host opaque. Cut out the gaps so the separate
    /// backdrop (or the actual desktop) shows through between the cards.
    unsafe fn clip(&self, hwnd: HWND) {
        let region = CreateRectRgn(0, 0, 0, 0);
        let dc = GetDC(hwnd);
        let old = SelectObject(dc, self.font);
        for slide in self.visible() {
            let r = slide.rect;
            let pad = (self.unit / 4).max(2) + 2;
            let frame = CreateRoundRectRgn(
                r.left - pad,
                r.top - pad,
                r.right + pad + 1,
                r.bottom + pad + 1,
                self.unit,
                self.unit,
            );
            CombineRgn(region, region, frame, RGN_OR);
            let _ = DeleteObject(frame);
            if slide.image.is_some() {
                self.use_font(dc, &slide.title);
                let mut measured = SIZE::default();
                let _ = GetTextExtentPoint32W(dc, &slide.title, &mut measured);
                let cx = (r.left + r.right) / 2;
                let half = (measured.cx.min(r.right - r.left) / 2 + self.unit).max(1);
                let cy = r.bottom + (self.unit * 4 + pad - 2) / 2;
                let height = (measured.cy / 2 + self.unit / 2).max(self.unit);
                let label = CreateRoundRectRgn(
                    cx - half,
                    cy - height,
                    cx + half + 1,
                    cy + height + 1,
                    height * 2,
                    height * 2,
                );
                CombineRgn(region, region, label, RGN_OR);
                let _ = DeleteObject(label);
            }
        }
        SelectObject(dc, old);
        ReleaseDC(hwnd, dc);
        // Windows owns a successfully installed region.
        if SetWindowRgn(hwnd, region, false) == 0 {
            let _ = DeleteObject(region);
        }
    }

    unsafe fn new(unit: i32, accent: [f32; 4], family: &str) -> Self {
        let [r, g, b, _] = accent.map(|v| (v.clamp(0., 1.) * 255.).round() as u32);
        let font = caption_font(unit, crate::fonts::gdi_family(family));
        let fallback = caption_font(unit, crate::fonts::SYSTEM_FALLBACK);
        Self {
            buffered: BufferedPaintInit().is_ok(),
            font,
            fallback,
            accent: COLORREF(r | g << 8 | b << 16),
            unit,
            selected: 0,
            slides: Vec::with_capacity(4),
        }
    }

    // Publish the background, outlines and captions together. Windows keeps
    // compositing the live thumbnails separately, without copying their pixels.
    unsafe fn present(&self, dc: HDC, rect: &RECT) {
        let mut scratch = HDC::default();
        let buffer = if self.buffered {
            BeginBufferedPaint(dc, rect, BPBF_COMPATIBLEBITMAP, None, &mut scratch)
        } else {
            0
        };
        let draw = |target| {
            let brush = CreateSolidBrush(COLORREF(0x271e20));
            FillRect(target, rect, brush);
            let _ = DeleteObject(brush);
            self.draw(target);
        };
        if buffer != 0 {
            draw(scratch);
            if EndBufferedPaint(buffer, true).is_ok() {
                return;
            }
        }
        draw(dc);
    }

    fn visible(&self) -> impl Iterator<Item = &Slide> {
        self.slides.iter().filter(|s| s.rect.right > s.rect.left)
    }

    unsafe fn draw(&self, dc: HDC) {
        let old = SelectObject(dc, self.font);
        SetBkMode(dc, TRANSPARENT);
        for slide in self.visible() {
            let r = slide.rect;
            let active = slide.index == self.selected;
            let stroke = if active {
                self.accent
            } else {
                COLORREF(0x40373b)
            };
            let edge = (self.unit / 4).max(2);
            let radius = self.unit;
            let outer = CreateSolidBrush(stroke);
            let inner = CreateSolidBrush(COLORREF(0x2b2326));
            let pen = SelectObject(dc, GetStockObject(NULL_PEN));
            let brush = SelectObject(dc, outer);
            let pad = if active { edge + 2 } else { 2 };
            let _ = RoundRect(
                dc,
                r.left - pad,
                r.top - pad,
                r.right + pad + 1,
                r.bottom + pad + 1,
                radius,
                radius,
            );
            SelectObject(dc, inner);
            let _ = RoundRect(
                dc,
                r.left - 1,
                r.top - 1,
                r.right + 2,
                r.bottom + 2,
                radius,
                radius,
            );
            SelectObject(dc, brush);
            SelectObject(dc, pen);
            let _ = DeleteObject(outer);
            let _ = DeleteObject(inner);
            let mut label = if slide.image.is_none() {
                r
            } else {
                RECT {
                    left: r.left,
                    right: r.right,
                    top: r.bottom + edge,
                    bottom: r.bottom + self.unit * 4,
                }
            };
            SetTextColor(
                dc,
                if active {
                    COLORREF(0xfff5f7)
                } else {
                    COLORREF(0xc1b6ba)
                },
            );
            self.use_font(dc, &slide.title);
            let mut buf = [0; 300];
            let len = slide.title.len().min(buf.len());
            buf[..len].copy_from_slice(&slide.title[..len]);
            DrawTextW(
                dc,
                &mut buf[..len],
                &mut label,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
        }
        SelectObject(dc, old);
    }
}

pub(super) struct Panel {
    hwnd: HWND,
    background: Background,
    plate: Option<SwitchPlate>,
    viewport: RECT,
    pub monitor: usize,
    pub screen: RECT,
    pub scale: f32,
    pub reduced: bool,
    paint: Box<Paint>,
    last: Option<f32>,
}

impl Drop for Panel {
    fn drop(&mut self) {
        unsafe {
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            self.paint.slides.clear();
            let _ = DeleteObject(self.paint.font);
            let _ = DeleteObject(self.paint.fallback);
            let _ = DestroyWindow(self.hwnd);
            if self.paint.buffered {
                let _ = BufferedPaintUnInit();
            }
        }
    }
}

fn bounds(work: RECT) -> RECT {
    let mx = (work.right - work.left) / 24;
    let h = work.bottom - work.top;
    let my = (h - (h * 2 / 3).min((work.right - work.left) * 3 / 10 + 60)) / 2;
    RECT {
        left: work.left + mx,
        top: work.top + my,
        right: work.right - mx,
        bottom: work.bottom - my,
    }
}

pub(super) unsafe fn at_edge(start: POINT, x: i32) -> bool {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    GetMonitorInfoW(MonitorFromPoint(start, MONITOR_DEFAULTTONEAREST), &mut info).as_bool()
        && (x <= info.rcMonitor.left || x >= info.rcMonitor.right - 1)
}

impl Panel {
    pub unsafe fn new(
        start: POINT,
        settings: &crate::config::SettingsWindowConfig,
        background: Background,
        family: &str,
    ) -> Option<Self> {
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
            top: inset * 2,
            bottom: height - inset * 5,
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
            background,
            plate: None,
            viewport,
            monitor,
            screen: info.rcMonitor,
            scale,
            reduced: settings.reduce_motion || crate::gui::motion::system_reduced(),
            paint: Box::new(Paint::new(inset, settings.accent, family)),
            last: None,
        })
    }

    pub unsafe fn show(&mut self, windows: &[Window], position: f32, selected: usize) -> bool {
        let pos = if self.reduced {
            selected as f32
        } else {
            // The wheel destination may still be entering from offscreen.
            // Never teleport the strip or flash an outline on intervening apps.
            position.clamp(0., (windows.len() - 1) as f32)
        };
        if self.last == Some(pos) && self.paint.selected == selected {
            return true;
        }
        let (first, last, clip) = visible_strip(self.viewport, windows.len(), pos, selected);
        let delta = selected as f32 - pos;
        // A Win32 call can synchronously dispatch paint while changing slides.
        // Reattach the immutable state only after the layout is complete.
        SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
        let p = &mut self.paint;
        p.selected = selected;
        p.slides
            .retain(|s| (first..=last).contains(&s.index) || s.index == selected);
        let extra = (delta.abs() > 1.).then_some(selected);
        for index in (first..=last).chain(extra) {
            if !p.slides.iter().any(|s| s.index == index) {
                p.slides.push(Slide::new(self.hwnd, windows[index], index));
            }
        }
        for slide in &mut p.slides {
            if slide.index == selected {
                slide.place(self.viewport, delta.clamp(-1., 1.), self.viewport);
            } else {
                slide.place(self.viewport, slide.index as f32 - pos, clip);
            }
        }
        // Stable address for synchronous paint on this thread. Cleared before destruction.
        SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, (&**p as *const Paint) as isize);
        if self.background != Background::Solid {
            p.clip(self.hwnd);
        }
        let _ = InvalidateRect(self.hwnd, None, false);
        if self.last.is_none() {
            if matches!(self.background, Background::Frosted | Background::Tint) {
                let mut r = RECT::default();
                if GetWindowRect(self.hwnd, &mut r).is_ok() {
                    self.plate = SwitchPlate::switch_plate(
                        POINT {
                            x: r.left,
                            y: r.top,
                        },
                        SIZE {
                            cx: r.right - r.left,
                            cy: r.bottom - r.top,
                        },
                        self.scale,
                        self.background == Background::Frosted,
                        None,
                    )
                    .ok();
                }
            }
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            );
        }
        let _ = UpdateWindow(self.hwnd);
        self.last = Some(pos);
        true
    }
}

pub(super) unsafe fn hint(at: POINT, mode: Trigger) -> Option<SwitchPlate> {
    let screen = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !GetMonitorInfoW(screen, &mut info).as_bool() {
        return None;
    }
    let (mut x, mut y) = (96, 96);
    let _ = GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    let scale = x as f32 / 96.;
    let size = SIZE {
        cx: (206. * scale).round() as i32,
        cy: (38. * scale).round() as i32,
    };
    let gap = (20. * scale) as i32;
    let r = info.rcWork;
    let pos = POINT {
        x: (at.x + gap).min(r.right - size.cx).max(r.left),
        y: if at.y + gap + size.cy <= r.bottom {
            at.y + gap
        } else {
            (at.y - gap - size.cy).max(r.top)
        },
    };
    let label = match mode {
        Trigger::Swipe => "↔  Move to switch windows",
        Trigger::Scroll => "↕  Scroll to switch windows",
    };
    SwitchPlate::switch_plate(pos, size, scale, true, Some(label)).ok()
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => return LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut paint);
            let state = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Paint;
            if let Some(data) = state.as_ref() {
                data.present(dc, &paint.rcPaint);
            }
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

    /// The notch's font is really the one in use, and a title it has no
    /// letters for goes to the fallback instead of showing boxes.
    #[test]
    fn captions_use_the_notch_font_where_it_can_spell_the_title() {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let face = |family: &str, title: &str| {
                let paint = Paint::new(12, [1.; 4], family);
                let title: Vec<u16> = title.encode_utf16().collect();
                let old = SelectObject(dc, paint.font);
                paint.use_font(dc, &title);
                let mut name = [0u16; 64];
                let len = GetTextFaceW(dc, Some(&mut name)).max(1) as usize;
                SelectObject(dc, old);
                let _ = DeleteObject(paint.font);
                let _ = DeleteObject(paint.fallback);
                if paint.buffered {
                    let _ = BufferedPaintUnInit();
                }
                String::from_utf16_lossy(&name[..len - 1])
            };
            assert_eq!(face("Geist", "Notes"), "Geist SemiBold");
            assert_eq!(face("Geist Mono", "Notes"), "Geist Mono");
            assert_eq!(face("Geist", ""), "Geist SemiBold");
            assert_eq!(face("Geist", "\u{8A2D}\u{5B9A}"), "Segoe UI");
            assert_eq!(face("Geist", "\u{0938}\u{0947}"), "Segoe UI");
            let _ = DeleteDC(dc);
        }
    }

    #[test]
    #[ignore = "uses four disposable offscreen windows on a Windows desktop"]
    fn swipe_preview_probe() {
        use std::time::{Duration, Instant};
        use windows::core::HSTRING;
        unsafe {
            if std::env::var_os("VENU_SWIPE_TEST_CHILD").is_some() {
                let mut handles = Vec::new();
                for i in 0..4 {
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
                        if i != 1 {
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
            let windows = [0, 1, 2, 3].map(|i| {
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
            assert_eq!(&list[..4], &windows);
            let desktop = Window::origin(GetShellWindow()).unwrap();
            assert_eq!(desktop.pid, 0);
            let from_desktop = super::super::candidates(desktop, &windows);
            assert_eq!(&from_desktop[..3], &[desktop, windows[0], windows[1]]);
            for mode in [
                Background::Tint,
                Background::None,
                Background::Solid,
                Background::Frosted,
            ] {
                let mut probe =
                    Panel::new(POINT::default(), &Default::default(), mode, "Geist").unwrap();
                SetWindowPos(
                    probe.hwnd,
                    None,
                    -27000,
                    -27000,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOSIZE,
                )
                .unwrap();
                assert!(probe.show(&windows, 1., 1));
                assert_eq!(
                    probe.plate.is_some(),
                    matches!(mode, Background::Tint | Background::Frosted)
                );
                if mode != Background::Solid {
                    let region = CreateRectRgn(0, 0, 0, 0);
                    GetWindowRgn(probe.hwnd, region);
                    assert!(!PtInRegion(region, 1, 1).as_bool());
                    let r = probe
                        .paint
                        .slides
                        .iter()
                        .find(|s| s.index == 1)
                        .unwrap()
                        .rect;
                    assert!(
                        PtInRegion(region, (r.left + r.right) / 2, (r.top + r.bottom) / 2)
                            .as_bool()
                    );
                    let _ = DeleteObject(region);
                }
                assert_eq!(GetForegroundWindow(), before);
            }
            let mut panel = Panel::new(
                POINT::default(),
                &Default::default(),
                Background::Frosted,
                "Geist",
            )
            .unwrap();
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
            assert!(at_edge(POINT::default(), panel.screen.left));
            assert!(at_edge(POINT::default(), panel.screen.right - 1));
            panel.show(&windows, 1., 1);
            // Inspect the actual paint output in memory, without capturing
            // the desktop or storing any image.
            let dc = GetDC(panel.hwnd);
            let scratch = CreateCompatibleDC(dc);
            let bitmap = CreateCompatibleBitmap(dc, panel.viewport.right, panel.viewport.bottom);
            let old = SelectObject(scratch, bitmap);
            panel.paint.present(scratch, &panel.viewport);
            for slide in &panel.paint.slides {
                let rect = slide.rect;
                let pixel = GetPixel(scratch, rect.left - 2, (rect.top + rect.bottom) / 2);
                assert_eq!(pixel == panel.paint.accent, slide.index == 1);
            }
            let mut selection = 1;
            for (pos, expected) in [
                (1.49, 1),
                (1.51, 1),
                (1.56, 2),
                (1.51, 2),
                (1.49, 2),
                (1.44, 1),
                (1.5, 1),
            ] {
                selection =
                    super::super::swipe_selection(selection, pos, |px| pos + px as f32 / 180.);
                panel.show(&windows, pos, selection);
                panel.paint.present(scratch, &panel.viewport);
                for index in [1, 2] {
                    let r = panel
                        .paint
                        .slides
                        .iter()
                        .find(|s| s.index == index)
                        .unwrap()
                        .rect;
                    let pixel = GetPixel(scratch, r.left - 2, (r.top + r.bottom) / 2);
                    assert_eq!(
                        pixel == panel.paint.accent,
                        index == expected,
                        "position {pos}"
                    );
                }
            }
            SelectObject(scratch, old);
            let _ = DeleteObject(bitmap);
            let _ = DeleteDC(scratch);
            ReleaseDC(panel.hwnd, dc);
            for position in [1., 0.75, 0.5, 0.25, 0., 1., 1.25, 1.5, 2., 3., 1., 0.] {
                assert!(panel.show(&windows, position, position.round() as usize));
                let expected = match position {
                    0. | 3. => 2,
                    p if p > 1. && p < 2. => 4,
                    _ => 3,
                };
                assert_eq!(panel.paint.slides.len(), expected);
                assert!(panel.paint.slides.iter().all(|s| s.image.is_some()));
                assert_eq!(panel.paint.selected, position.round() as usize);
                assert_eq!(GetForegroundWindow(), before);
                assert_eq!(windows.map(rect), original);
            }
            // A burst or reversal updates the destination immediately but
            // must not move the strip until the next animation frame.
            for target in [0, 2, 3, 1] {
                panel.show(&windows, 1., target);
                assert_eq!(panel.paint.selected, target);
                assert_eq!(panel.last, Some(1.));
                assert!(panel.paint.visible().any(|s| s.index == target));
                panel.show(&windows, target as f32, target);
                assert!(panel.paint.slides.iter().any(|s| s.index == target));
                assert_eq!(panel.last, Some(target as f32));
            }
            // A multiple-notch jump keeps the outlined window visible at
            // the leading edge without covering the cards passing through.
            for (start, target) in [(0., 3), (3., 0)] {
                for i in 0..=36 {
                    let pos = start + (target as f32 - start) * (i as f32 / 36.);
                    panel.show(&windows, pos, target);
                    assert_eq!(panel.last, Some(pos));
                    assert!(panel.paint.slides.len() <= 4);
                    let chosen = panel
                        .paint
                        .visible()
                        .find(|s| s.index == target)
                        .unwrap()
                        .rect;
                    for other in panel.paint.visible().filter(|s| s.index != target) {
                        assert!(other.rect.right <= chosen.left || other.rect.left >= chosen.right);
                    }
                }
            }
            let mut samples = Vec::new();
            for i in 0..120 {
                let frame = Instant::now();
                panel.show(&windows, 1. + i as f32 / 120., 2);
                samples.push(frame.elapsed());
            }
            samples.sort();
            eprintln!(
                "Offscreen preview submissions, median {:?}, p95 {:?}",
                samples[60], samples[114]
            );
            panel.show(&windows, 0., 0);
            panel
                .paint
                .slides
                .iter_mut()
                .find(|s| s.index == 0)
                .unwrap()
                .image = None;
            assert!(panel.show(&windows, 0.1, 0));
            let fallback = panel.paint.slides.iter().find(|s| s.index == 0).unwrap();
            assert!(fallback.image.is_none() && !fallback.title.is_empty());
            panel.reduced = true;
            assert!(panel.show(&windows, 0.65, 1));
            assert_eq!(panel.last, Some(1.));
            assert_eq!(panel.paint.selected, 1);
            let popup = panel.hwnd;
            drop(panel);
            assert!(!IsWindow(popup).as_bool());
            for (steps, expected) in [(vec![-2], 3), (vec![-2, 1], 2)] {
                let mut preview = Panel::new(
                    POINT::default(),
                    &Default::default(),
                    Background::None,
                    "Geist",
                )
                .unwrap();
                SetWindowPos(
                    preview.hwnd,
                    None,
                    -27000,
                    -27000,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOSIZE,
                )
                .unwrap();
                preview.reduced = false;
                let mut session = super::super::Session {
                    windows: windows.to_vec(),
                    preview,
                    fps: 120,
                    target: 1,
                    slide: Default::default(),
                    started: Instant::now(),
                };
                for step in steps {
                    session.update(POINT::default(), 0, step, Trigger::Scroll, 100);
                    assert!(session
                        .preview
                        .paint
                        .visible()
                        .any(|s| s.index == session.target));
                }
                assert_eq!(session.into_selection(), windows[expected]);
            }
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
        let moved = |x| {
            fit(
                RECT {
                    left: view.left + x,
                    right: view.right + x,
                    ..view
                },
                view,
                size,
            )
        };
        let (left, a) = moved(-250).unwrap();
        let (right, b) = moved(750).unwrap();
        assert_eq!(
            (left.left, left.right, a.left, a.right),
            (500, 2000, 10, 760)
        );
        assert_eq!(
            (right.left, right.right, b.left, b.right),
            (0, 500, 760, 1010)
        );
        assert_eq!((a.top, a.bottom), (60, 560));
        assert!(moved(-1000).is_none());
    }

    #[test]
    fn scale_and_opacity_level_off_at_center_and_on_the_sides() {
        let strength = |distance| layout(RECT::default(), distance).1;
        assert_eq!(strength(0.), 1.);
        assert_eq!(strength(1.), 0.);
        assert!(1. - strength(0.01) < 0.001);
        assert!(strength(0.99) < 0.001);
        for i in 1..=100 {
            let p = i as f32 / 100.;
            assert!(strength(p) <= strength(p - 0.01));
            assert_eq!(strength(p), strength(-p));
        }
    }

    #[test]
    fn center_grows_and_neighbours_stay_separate_throughout_a_slide() {
        let v = RECT {
            left: 0,
            top: 0,
            right: 2000,
            bottom: 600,
        };
        let width = |r: RECT| r.right - r.left;
        let center = layout(v, 0.).0;
        let left = layout(v, -1.).0;
        let right = layout(v, 1.).0;
        assert!(left.left >= 0 && right.right <= v.right);
        assert!(width(center) > width(left) && width(left) == width(right));
        for step in 0..=100 {
            let p = step as f32 / 100.;
            let a = layout(v, -p).0;
            let b = layout(v, 1. - p).0;
            assert!(a.right < b.left);
            assert!((width(a) + width(b) - width(center) - width(left)).abs() <= 2);
        }
    }
}
