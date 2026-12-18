use super::{apps::Item, Config};
use crate::notch::{
    backdrop::{exclude_from_capture, BackdropCache},
    surface::D2DSurface,
    text::TextEngine,
};
use std::time::Instant;
use windows::{
    core::{w, Result},
    Foundation::Numerics::Matrix3x2,
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::DWRITE_FONT_WEIGHT_SEMI_BOLD,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::*,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
};

pub struct Layer {
    pub hwnd: HWND,
    pub surface: D2DSurface,
    pub text: TextEngine,
    cache: BackdropCache,
    sample: Option<(ID2D1BitmapBrush, Instant, POINT)>,
    blur: bool,
    icons: Vec<Option<ID2D1Bitmap>>,
}
impl Drop for Layer {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}
pub struct Layout {
    pub at: POINT,
    pub size: SIZE,
    pub rects: Vec<D2D_RECT_F>,
    pub plate: D2D_RECT_F,
    pub scale: f32,
}
fn rect(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
fn round(rect: D2D_RECT_F, r: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect,
        radiusX: r,
        radiusY: r,
    }
}

impl Layout {
    pub fn new(items: &[Item], area: RECT, base: f32, scale: f32, lifts: &[f32]) -> Self {
        let span = (area.right - area.left) as f32;
        let units = items
            .iter()
            .map(|i| if i.divider() { 0.43 } else { 1.22 })
            .sum::<f32>();
        let b = (base * scale).min((span - 16.) / (units + 2.8)).max(1.);
        let gap = b * 0.22;
        let size = SIZE {
            cx: ((units + 2.8) * b + 160. * scale).min(span).ceil() as i32,
            cy: (b * 2.1 + 42. * scale).ceil() as i32,
        };
        let at = POINT {
            x: area.left + (area.right - area.left - size.cx) / 2,
            y: area.bottom - size.cy - (4. * scale) as i32,
        };
        let baseline = size.cy as f32 - 0.45 * b;
        let widths: Vec<_> = items
            .iter()
            .enumerate()
            .map(|(i, it)| {
                if it.divider() {
                    b * 0.21
                } else {
                    b * (1. + 0.56 * lifts.get(i).copied().unwrap_or_default())
                }
            })
            .collect();
        let width = widths.iter().sum::<f32>() + gap * (items.len() as f32 + 1.);
        let left = (size.cx as f32 - width) * 0.5;
        let plate = rect(left, baseline - b - 0.18 * b, width, b * 1.48);
        let mut x = left + gap;
        let rects = widths
            .iter()
            .map(|&v| {
                let r = rect(x, baseline - v, v, v);
                x += v + gap;
                r
            })
            .collect();
        Self {
            at,
            size,
            rects,
            plate,
            scale,
        }
    }
    pub fn hit(&self, p: POINT) -> Option<usize> {
        let x = (p.x - self.at.x) as f32;
        let y = (p.y - self.at.y) as f32;
        if self.rects.is_empty()
            || x < self.plate.left
            || x >= self.plate.right
            || y > self.plate.bottom
        {
            return None;
        }
        // Partition the *drawn* gap. Every point belongs to exactly one slot.
        let i = self
            .rects
            .windows(2)
            .position(|pair| x < (pair[0].right + pair[1].left) * 0.5)
            .unwrap_or(self.rects.len() - 1);
        (y >= self.rects[i].top.min(self.plate.top)).then_some(i)
    }
}

impl Layer {
    pub unsafe fn new(tray: bool) -> Result<Self> {
        let surface = if tray {
            D2DSurface::lightweight()?
        } else {
            D2DSurface::new()?
        };
        let text = TextEngine::system_only()?;
        let h = GetModuleHandleW(None)?;
        let name = w!("VenuDockSurface");
        let _ = RegisterClassW(&WNDCLASSW {
            hInstance: h.into(),
            lpszClassName: name,
            lpfnWndProc: Some(super::proc),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        });
        let mut ex = WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED;
        if tray {
            ex |= WS_EX_TRANSPARENT;
        }
        let hwnd = CreateWindowExW(
            ex,
            name,
            w!("Venu Dock"),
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
        if !tray {
            windows::Win32::UI::Shell::DragAcceptFiles(hwnd, true);
        }
        let blur = !tray && exclude_from_capture(hwnd);
        Ok(Self {
            hwnd,
            surface,
            text,
            blur,
            cache: Default::default(),
            sample: None,
            icons: vec![],
        })
    }
    pub fn hide(&self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }
    pub fn invalidate(&mut self) {
        self.icons.clear();
        self.sample = None;
    }
    unsafe fn begin(&mut self, size: SIZE) -> Result<ID2D1DCRenderTarget> {
        let prev = self.surface.generation();
        self.surface.ensure(size.cx as u32, size.cy as u32)?;
        if self.surface.generation() != prev {
            self.invalidate();
        }
        let t = self.surface.target().unwrap().clone();
        t.BeginDraw();
        t.Clear(None);
        Ok(t)
    }
    pub unsafe fn present(&self, at: POINT, size: SIZE) -> Result<()> {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        UpdateLayeredWindow(
            self.hwnd,
            None,
            Some(&at),
            Some(&size),
            self.surface.dc(),
            Some(&POINT::default()),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        )?;
        if !IsWindowVisible(self.hwnd).as_bool() {
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        Ok(())
    }
    // A translucent surround only. Explorer still owns every pixel of input.
    pub unsafe fn tray(&mut self, area: RECT) -> Result<()> {
        let size = SIZE {
            cx: area.right - area.left,
            cy: area.bottom - area.top,
        };
        let t = self.begin(size)?;
        let r = round(
            rect(1., 2., size.cx as f32 - 2., size.cy as f32 - 4.),
            (size.cy as f32 * 0.36).min(20.),
        );
        let b = t.CreateSolidColorBrush(&color(1., 0.075), None)?;
        t.FillRoundedRectangle(&r, &b);
        b.SetColor(&color(1., 0.24));
        t.DrawRoundedRectangle(&r, &b, 1., None);
        t.EndDraw(None, None)?;
        self.present(
            POINT {
                x: area.left,
                y: area.top,
            },
            size,
        )
    }
    pub unsafe fn draw(
        &mut self,
        l: &Layout,
        items: &[Item],
        cfg: &Config,
        selected: Option<usize>,
        pressed: Option<usize>,
    ) -> Result<()> {
        let t = self.begin(l.size)?;
        let b = t.CreateSolidColorBrush(&color(0., 1. / 255.), None)?;
        // A zero-alpha gap on a layered window passes clicks to the desktop.
        // Cover the raised parts of each slot, including the spaces between icons.
        for (i, r) in l.rects.iter().enumerate() {
            if r.top >= l.plate.top {
                continue;
            }
            let left = if i == 0 {
                l.plate.left
            } else {
                (l.rects[i - 1].right + r.left) * 0.5
            };
            let right = l
                .rects
                .get(i + 1)
                .map_or(l.plate.right, |next| (next.left + r.right) * 0.5);
            t.FillRectangle(
                &rect(
                    left.floor(),
                    r.top,
                    (right.ceil() - left.floor()).max(1.),
                    l.plate.top - r.top,
                ),
                &b,
            );
        }
        b.SetColor(&color(0., 0.09));
        let p = l.plate;
        let rad = (p.bottom - p.top) * 0.31;
        for d in [5., 3., 1.] {
            t.FillRoundedRectangle(
                &round(
                    rect(
                        p.left - d,
                        p.top + 1.,
                        p.right - p.left + 2. * d,
                        p.bottom - p.top + d,
                    ),
                    rad + d,
                ),
                &b,
            );
        }
        let r = round(p, rad);
        if self.blur
            && self
                .sample
                .as_ref()
                .is_none_or(|(_, time, at)| time.elapsed().as_millis() > 250 || *at != l.at)
        {
            self.sample = self
                .cache
                .sample(&t, l.at.x, l.at.y, l.size.cx, l.size.cy, 14)
                .and_then(|(bitmap, sx, sy)| {
                    let brush = t.CreateBitmapBrush(&bitmap, None, None).ok()?;
                    brush.SetTransform(&Matrix3x2 {
                        M11: sx,
                        M22: sy,
                        ..Default::default()
                    });
                    brush.SetOpacity(0.72);
                    Some((brush, Instant::now(), l.at))
                });
        }
        if let Some((brush, _, _)) = &self.sample {
            t.FillRoundedRectangle(&r, brush);
        }
        b.SetColor(&D2D1_COLOR_F {
            r: 0.08,
            g: 0.09,
            b: 0.12,
            a: cfg.opacity as f32 / 100.,
        });
        t.FillRoundedRectangle(&r, &b);
        b.SetColor(&color(1., 0.3));
        t.DrawRoundedRectangle(&r, &b, 1.2, None);
        if self.icons.len() != items.len() {
            self.icons = items
                .iter()
                .map(|it| {
                    it.icon.as_ref().and_then(|img| {
                        let props = D2D1_BITMAP_PROPERTIES {
                            pixelFormat: D2D1_PIXEL_FORMAT {
                                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                            },
                            dpiX: 96.,
                            dpiY: 96.,
                        };
                        t.CreateBitmap(
                            D2D_SIZE_U {
                                width: img.width,
                                height: img.height,
                            },
                            Some(img.bgra.as_ptr().cast()),
                            img.width * 4,
                            &props,
                        )
                        .ok()
                    })
                })
                .collect();
        }
        let s = l.scale;
        if let (Some(from), Some(to)) = (pressed, selected) {
            if from != to && items[from].pin.is_some() && items[to].pin.is_some() {
                let (left, right) = if from < to {
                    (to, to + 1)
                } else {
                    (to.saturating_sub(1), to)
                };
                let x = if from > to && to == 0 {
                    p.left + 4. * s
                } else if right == items.len() {
                    p.right - 4. * s
                } else {
                    (l.rects[left].right + l.rects[right].left) * 0.5
                };
                b.SetColor(&color(1., 0.95));
                t.FillRoundedRectangle(
                    &round(
                        rect(
                            x - s,
                            p.top + 7. * s,
                            s * 2.,
                            (p.bottom - p.top - 14. * s).max(1.),
                        ),
                        s,
                    ),
                    &b,
                );
            }
        }
        for (i, (item, r)) in items.iter().zip(&l.rects).enumerate() {
            let cx = (r.left + r.right) * 0.5;
            if item.divider() {
                b.SetColor(&color(1., if selected == Some(i) { 0.85 } else { 0.34 }));
                let pad = (p.bottom - p.top) * 0.19;
                t.FillRoundedRectangle(
                    &round(
                        rect(
                            cx - s * 0.7,
                            p.top + pad,
                            s * 1.4,
                            p.bottom - p.top - 2. * pad,
                        ),
                        s,
                    ),
                    &b,
                );
                continue;
            }
            if let Some(bitmap) = &self.icons[i] {
                let dims = bitmap.GetSize();
                let k = (r.right - r.left) / dims.width.max(dims.height).max(1.);
                let dst = rect(
                    cx - dims.width * k / 2.,
                    r.bottom - dims.height * k,
                    dims.width * k,
                    dims.height * k,
                );
                t.DrawBitmap(
                    bitmap,
                    Some(&dst),
                    if pressed == Some(i) { 0.59 } else { 1. },
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                );
            } else {
                b.SetColor(&color(1., 0.16));
                t.FillRoundedRectangle(&round(*r, 9. * s), &b);
                let letter = item
                    .name
                    .chars()
                    .next()
                    .unwrap_or('?')
                    .to_uppercase()
                    .to_string();
                self.label(
                    &t,
                    &letter,
                    cx,
                    (r.bottom + r.top) * 0.5,
                    s,
                    false,
                    l.size.cx as f32,
                );
            }
            if !item.windows.is_empty() {
                b.SetColor(&color(1., 0.93));
                t.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: D2D_POINT_2F {
                            x: cx,
                            y: (r.bottom + p.bottom) / 2.,
                        },
                        radiusX: s * 2.15,
                        radiusY: s * 2.15,
                    },
                    &b,
                );
            }
            if selected == Some(i) {
                self.label(
                    &t,
                    &item.name,
                    cx,
                    p.top.min(r.top) - 22. * s,
                    s,
                    true,
                    l.size.cx as f32,
                );
            }
        }
        t.EndDraw(None, None)
    }
    #[allow(clippy::too_many_arguments)]
    unsafe fn label(
        &self,
        t: &ID2D1DCRenderTarget,
        txt: &str,
        cx: f32,
        cy: f32,
        s: f32,
        bubble: bool,
        extent: f32,
    ) {
        let Ok(fmt) = self.text.format(
            "Segoe UI",
            if bubble { 13. } else { 19. } * s,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
        ) else {
            return;
        };
        self.text.set_ellipsis(&fmt);
        let Ok(layout) =
            self.text
                .layout(txt, &fmt, (250. * s).min(extent - 26. * s).max(1.), 24. * s)
        else {
            return;
        };
        let (w, h) = TextEngine::measure(&layout);
        let x = (cx - w * 0.5).max(12. * s).min(extent - w - 12. * s);
        let Ok(b) = t.CreateSolidColorBrush(&color(0.07, 0.91), None) else {
            return;
        };
        if bubble {
            let r = round(
                rect(x - 10. * s, cy - h / 2. - 5. * s, w + 20. * s, h + 10. * s),
                9. * s,
            );
            t.FillRoundedRectangle(&r, &b);
            b.SetColor(&color(1., 0.22));
            t.DrawRoundedRectangle(&r, &b, 1., None);
        }
        b.SetColor(&color(1., 1.));
        t.DrawTextLayout(
            D2D_POINT_2F { x, y: cy - h / 2. },
            &layout,
            &b,
            D2D1_DRAW_TEXT_OPTIONS_NONE,
        );
    }
}
fn color(c: f32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c,
        g: c,
        b: c,
        a,
    }
}
