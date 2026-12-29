use super::{apps::Item, Styled};
use crate::{
    design::{self, Rgba},
    notch::{
        backdrop::{exclude_from_capture, include_in_capture, BackdropCache},
        surface::D2DSurface,
        text::TextEngine,
    },
    underlay::{self, Shape, Underlay},
};
use std::time::Instant;
use windows::{
    core::{w, Interface, Result},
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
    /// Sample the screen for the blur, where Windows cannot draw it.
    blur: bool,
    /// Windows' own blur, under this window.
    under: Option<Underlay>,
    shapes: Vec<Shape>,
    icons: Vec<Option<ID2D1Bitmap>>,
    /// The plate sits on the screen's bottom edge: square bottom corners.
    pub flush: bool,
}
impl Drop for Layer {
    fn drop(&mut self) {
        unsafe {
            if !self.hwnd.is_invalid() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}
#[derive(Clone)]
pub struct Layout {
    pub dragging: Option<usize>,
    pub at: POINT,
    pub size: SIZE,
    pub rects: Vec<D2D_RECT_F>,
    pub plate: D2D_RECT_F,
    pub scale: f32,
}
/// On the screen edge the plate continues past the window's bottom, so the
/// window cuts off its lower corners and it sits flush like a shelf.
pub(super) fn flush_plate(p: D2D_RECT_F, radius: f32, flush: bool) -> D2D_RECT_F {
    if flush {
        D2D_RECT_F {
            bottom: p.bottom + radius + 2.,
            ..p
        }
    } else {
        p
    }
}

pub(super) fn rect(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
pub(super) fn round(rect: D2D_RECT_F, r: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect,
        radiusX: r,
        radiusY: r,
    }
}

/// Icon size relative to the Dock's base size for a top and bottom padding
/// (percent of the Dock's height per side). The default 12% gives 1.0.
/// More padding shrinks the icons; the Dock keeps its height.
pub(super) fn icon_factor(padding: u32) -> f32 {
    let p = padding.clamp(super::PADDING_MIN, super::PADDING_MAX) as f32 / 100.;
    1. + 2.96 * (super::PADDING_DEFAULT as f32 / 100. - p)
}

pub(super) fn plate_metrics(
    items: &[Item],
    area: RECT,
    base: f32,
    scale: f32,
    spacing: super::Spacing,
    padding: u32,
) -> (f32, f32) {
    let units = items
        .iter()
        .map(|i| (if i.divider() { 0.21 } else { 1. }) + spacing.gap())
        .sum::<f32>();
    let span = (area.right - area.left) as f32;
    let wide = icon_factor(padding).max(1.);
    let b = (base * scale)
        .min((span - 16.) / (units * wide + 2.8))
        .max(1.);
    (units, b)
}
impl Layout {
    pub(super) fn advance_lifts(
        &self,
        items: &[Item],
        lifts: &mut [f32],
        focus: Option<f32>,
        dt: f32,
        reduced: bool,
    ) -> (bool, bool) {
        let (mut changed, mut moving) = (false, false);
        for ((v, item), r) in lifts.iter_mut().zip(items).zip(&self.rects) {
            let dist = focus.map_or(1., |x| {
                (x - (r.left + r.right) * 0.5).abs() / ((r.right - r.left) * 3.).max(1.)
            });
            let target = if !reduced && !item.divider() && dist < 1. {
                0.5 + 0.5 * (std::f32::consts::PI * dist).cos()
            } else {
                0.
            };
            if *v != target {
                *v += (target - *v) * (1. - (-dt * 32.).exp());
                if reduced || (*v - target).abs() < 0.003 {
                    *v = target;
                } else {
                    moving = true;
                }
                changed = true;
            }
        }
        (changed, moving)
    }

    pub fn new(
        items: &[Item],
        area: RECT,
        base: f32,
        scale: f32,
        spacing: super::Spacing,
        lifts: &[f32],
        padding: u32,
    ) -> Self {
        let span = (area.right - area.left) as f32;
        let (units, b) = plate_metrics(items, area, base, scale, spacing, padding);
        // b sets the Dock's height; the padding decides how much of it the icons fill.
        let icon = b * icon_factor(padding);
        let height = (b * 1.48).round();
        // Room under each icon for the running dot.
        let below =
            height * padding.clamp(super::PADDING_MIN, super::PADDING_MAX) as f32 / 100. + 0.12 * b;
        let gap = icon * spacing.gap();
        let size = SIZE {
            cx: ((units * icon.max(b)) + 2.8 * b + 160. * scale)
                .min(span)
                .ceil() as i32,
            cy: (below + icon * 1.56 + 0.09 * b + 42. * scale).ceil() as i32,
        };
        // The plate's bottom is the area's bottom: with no space below the
        // Dock it sits on the screen edge.
        let at = POINT {
            x: area.left + (area.right - area.left - size.cx) / 2,
            y: area.bottom - size.cy,
        };
        let baseline = size.cy as f32 - below;
        let widths: Vec<_> = items
            .iter()
            .enumerate()
            .map(|(i, it)| {
                if it.divider() {
                    icon * 0.21
                } else {
                    icon * (1. + 0.56 * lifts.get(i).copied().unwrap_or_default())
                }
            })
            .collect();
        let width = widths.iter().sum::<f32>() + gap * (items.len() as f32 + 1.);
        let left = (size.cx as f32 - width) * 0.5;
        let plate = rect(left, size.cy as f32 - height, width, height);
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
            dragging: None,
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
    /// A non-interactive surface for the switcher. Paint once per gesture,
    /// independent of the moving native thumbnails.
    pub(crate) unsafe fn switch_plate(
        at: POINT,
        size: SIZE,
        scale: f32,
        blur: bool,
        hint: Option<&str>,
    ) -> Result<Self> {
        let mut layer = Self::new(true)?;
        let style = GetWindowLongW(layer.hwnd, GWL_EXSTYLE) as u32;
        SetWindowLongW(
            layer.hwnd,
            GWL_EXSTYLE,
            (style | WS_EX_TRANSPARENT.0) as i32,
        );
        let t = layer.begin(size)?;
        let (w, h) = (size.cx as f32, size.cy as f32);
        let radius = if hint.is_some() { h * 0.5 } else { 22. * scale };
        let plate = round(rect(1., 1., w - 2., h - 2.), radius);
        if !blur {
            layer.under = None;
            if std::mem::take(&mut layer.blur) {
                include_in_capture(layer.hwnd);
            }
        }
        layer.glass(
            &t,
            at,
            size,
            &plate,
            if hint.is_some() {
                0.76
            } else if blur {
                0.44
            } else {
                0.32
            },
        )?;
        if let Some(text) = hint {
            let font = crate::fonts::GEIST;
            layer.label(&t, text, [w * 0.5, h * 0.5], scale * 0.74, None, font, w);
        }
        t.EndDraw(None, None)?;
        layer.present(at, size)?;
        Ok(layer)
    }

    /// A Settings drawing target. No desktop window, capture or input.
    pub(super) unsafe fn offscreen() -> Result<Self> {
        Ok(Self {
            hwnd: HWND::default(),
            surface: D2DSurface::lightweight()?,
            text: TextEngine::new()?,
            blur: false,
            under: None,
            shapes: vec![],
            cache: Default::default(),
            sample: None,
            icons: vec![],
            flush: false,
        })
    }

    pub unsafe fn new(tray: bool) -> Result<Self> {
        let surface = if tray {
            D2DSurface::lightweight()?
        } else {
            D2DSurface::new()?
        };
        let text = TextEngine::new()?;
        let h = GetModuleHandleW(None)?;
        let name = w!("VenuDockSurface");
        let _ = RegisterClassW(&WNDCLASSW {
            hInstance: h.into(),
            lpszClassName: name,
            lpfnWndProc: Some(super::proc),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        });
        let ex = WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED;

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

        // The sampled blur would see its own window, so only that one hides.
        let under = Underlay::new();
        let blur = under.is_none() && exclude_from_capture(hwnd);
        Ok(Self {
            hwnd,
            surface,
            text,
            blur,
            under,
            shapes: vec![],
            cache: Default::default(),
            sample: None,
            icons: vec![],
            flush: false,
        })
    }
    pub fn hide(&mut self) {
        if let Some(under) = &mut self.under {
            under.hide();
        }
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }
    /// Keep the glass directly under the window after it was raised.
    pub fn raised(&self) {
        if let Some(under) = &self.under {
            under.place(self.hwnd);
        }
    }
    pub unsafe fn move_to(&self, at: POINT) {
        let _ = SetWindowPos(
            self.hwnd,
            None,
            at.x,
            at.y,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
        );
        if let Some(under) = &self.under {
            under.move_to(at);
        }
    }
    /// The lowest window that belongs to this surface.
    pub fn lowest(&self) -> HWND {
        self.under
            .as_ref()
            .and_then(Underlay::hwnd)
            .unwrap_or(self.hwnd)
    }
    pub fn invalidate(&mut self) {
        self.icons.clear();
        self.sample = None;
    }
    pub(super) unsafe fn glass(
        &mut self,
        t: &ID2D1DCRenderTarget,
        at: POINT,
        size: SIZE,
        r: &D2D1_ROUNDED_RECT,
        tint: f32,
    ) -> Result<()> {
        if self.under.is_some() {
            let shape = t.GetFactory()?.CreateRoundedRectangleGeometry(r)?.cast()?;
            let geometry = underlay::placed(t, &shape)?;
            underlay::punch(t, &geometry, 1.)?;
            self.shapes.push(Shape {
                geometry,
                opacity: design::BACKDROP,
            });
        }
        if self.blur
            && self
                .sample
                .as_ref()
                .is_none_or(|(_, time, prev)| time.elapsed().as_millis() > 250 || *prev != at)
        {
            self.sample = self
                .cache
                .sample(t, at.x, at.y, size.cx, size.cy, 14)
                .and_then(|(bitmap, sx, sy)| {
                    let brush = t.CreateBitmapBrush(&bitmap, None, None).ok()?;
                    brush.SetTransform(&Matrix3x2 {
                        M11: sx,
                        M22: sy,
                        ..Default::default()
                    });
                    brush.SetOpacity(design::BACKDROP);
                    Some((brush, Instant::now(), at))
                });
        }
        if let Some((brush, _, _)) = &self.sample {
            t.FillRoundedRectangle(r, brush);
        }
        let [red, green, blue] = design::GLASS;
        let b = t.CreateSolidColorBrush(&ink([red, green, blue, 1.], tint), None)?;
        t.FillRoundedRectangle(r, &b);
        sheen(t, r, 1.)
    }
    pub(super) unsafe fn begin(&mut self, size: SIZE) -> Result<ID2D1DCRenderTarget> {
        let prev = self.surface.generation();
        self.surface.ensure(size.cx as u32, size.cy as u32)?;
        if self.surface.generation() != prev {
            self.invalidate();
        }
        let t = self.surface.target().unwrap().clone();
        self.shapes.clear();
        t.BeginDraw();
        t.Clear(None);
        Ok(t)
    }
    pub unsafe fn present(&mut self, at: POINT, size: SIZE) -> Result<()> {
        self.present_alpha(at, size, 255)
    }
    pub unsafe fn present_alpha(&mut self, at: POINT, size: SIZE, alpha: u8) -> Result<()> {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: alpha,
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
        if let Some(under) = &mut self.under {
            under.update(
                self.hwnd,
                at,
                size,
                POINT::default(),
                &self.shapes,
                alpha as f32 / 255.,
            );
        }
        Ok(())
    }
    pub unsafe fn draw(
        &mut self,
        l: &Layout,
        items: &[Item],
        cfg: &Styled,
        selected: Option<usize>,
        pressed: Option<usize>,
    ) -> Result<()> {
        let t = self.begin(l.size)?;
        let b = t.CreateSolidColorBrush(&color(0., 1. / 255.), None)?;
        // A zero-alpha gap on a layered window passes clicks to the desktop.
        // Cover the raised parts of each slot, including the spaces between icons.
        for (i, r) in l.rects.iter().enumerate() {
            if l.dragging.is_some() || r.top >= l.plate.top {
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
        let p = l.plate;
        let rad = radius((p.bottom - p.top).min(p.right - p.left), cfg.roundness);
        let r = round(flush_plate(p, rad, self.flush), rad);
        self.glass(
            &t,
            l.at,
            l.size,
            &r,
            cfg.opacity.clamp(18, 90) as f32 / 100.,
        )?;
        if cfg.christmas {
            snow(&t, p, rad, l.scale, &b);
        }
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
        // The dragged icon travels above its neighbors.
        for i in (0..items.len())
            .filter(|i| Some(*i) != l.dragging)
            .chain(l.dragging)
        {
            let (item, r) = (&items[i], &l.rects[i]);
            let cx = (r.left + r.right) * 0.5;
            if item.divider() {
                let alpha = if selected == Some(i) {
                    0.85
                } else {
                    design::DIVIDER
                };
                divider(&t, &b, cx, [p.top, p.bottom], s, alpha);
                continue;
            }
            let side = r.right - r.left;
            let tile = round(*r, radius(side, cfg.roundness));
            if cfg.icon_backgrounds {
                b.SetColor(&color(1., if selected == Some(i) { 0.22 } else { 0.12 }));
                t.FillRoundedRectangle(&tile, &b);
                b.SetColor(&color(1., 0.31));
                t.DrawRoundedRectangle(&tile, &b, 1., None);
            }
            if item.is_start() {
                let k = side * 0.34;
                let cy = (r.top + r.bottom) * 0.5;
                let gap = side * 0.022;
                b.SetColor(&D2D1_COLOR_F {
                    r: 0.11,
                    g: 0.67,
                    b: 1.,
                    a: if pressed == Some(i) { 0.6 } else { 1. },
                });
                for x in [cx - k, cx + gap] {
                    for y in [cy - k, cy + gap] {
                        t.FillRoundedRectangle(
                            &round(rect(x, y, k - gap, k - gap), side * 0.018),
                            &b,
                        );
                    }
                }
            } else if let Some(bitmap) = &self.icons[i] {
                let dims = bitmap.GetSize();
                let k = side * if cfg.icon_backgrounds { 0.79 } else { 1. }
                    / dims.width.max(dims.height).max(1.);
                let dst = rect(
                    cx - dims.width * k / 2.,
                    r.bottom
                        - dims.height * k
                        - if cfg.icon_backgrounds {
                            (side - dims.height * k) * 0.5
                        } else {
                            0.
                        },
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
                t.FillRoundedRectangle(&tile, &b);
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
                    [cx, (r.bottom + r.top) * 0.5],
                    s,
                    None,
                    &cfg.look.font,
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
                    [cx, p.top.min(r.top) - 22. * s],
                    s,
                    Some(design::inner_corner(design::CONTROL, cfg.roundness)),
                    &cfg.look.font,
                    l.size.cx as f32,
                );
            }
        }
        t.EndDraw(None, None)
    }
    /// One centred line. `bubble` puts it on a dark plate with that corner.
    #[allow(clippy::too_many_arguments)]
    unsafe fn label(
        &self,
        t: &ID2D1DCRenderTarget,
        txt: &str,
        [cx, cy]: [f32; 2],
        s: f32,
        bubble: Option<f32>,
        font: &str,
        extent: f32,
    ) {
        let size = if bubble.is_some() {
            design::BODY
        } else {
            design::TITLE
        };
        let Ok(fmt) = self
            .text
            .format(font, size * s, DWRITE_FONT_WEIGHT_SEMI_BOLD)
        else {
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
        if let Some(corner) = bubble {
            let r = round(
                rect(x - 10. * s, cy - h / 2. - 5. * s, w + 20. * s, h + 10. * s),
                corner * s,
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
pub(super) fn color(c: f32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c,
        g: c,
        b: c,
        a,
    }
}

/// A design colour at `strength` of its own alpha.
pub(super) fn ink([r, g, b, a]: Rgba, strength: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r,
        g,
        b,
        a: a * strength,
    }
}

/// The hairline between two groups on a Dock plate, inset from both edges.
pub(super) unsafe fn divider(
    t: &ID2D1DCRenderTarget,
    b: &ID2D1SolidColorBrush,
    x: f32,
    [top, bottom]: [f32; 2],
    s: f32,
    alpha: f32,
) {
    let pad = (bottom - top) * 0.19;
    b.SetColor(&color(1., alpha));
    t.FillRoundedRectangle(
        &round(
            rect(x - s * 0.7, top + pad, s * 1.4, bottom - top - 2. * pad),
            s,
        ),
        b,
    );
}

pub(super) fn radius(short_side: f32, roundness: u32) -> f32 {
    short_side.max(0.) * 0.5 * (roundness.min(100) as f32 / 100.)
}

// A bright lip and a faint lower reflection keep the edge readable on
// either a light wallpaper or a dark one.
pub(crate) unsafe fn sheen(
    t: &ID2D1DCRenderTarget,
    r: &D2D1_ROUNDED_RECT,
    alpha: f32,
) -> Result<()> {
    let p = r.rect;
    let gradient = |values: [f32; 4]| -> Result<ID2D1LinearGradientBrush> {
        let stops = [0., 0.19, 0.72, 1.]
            .into_iter()
            .zip(values)
            .map(|(position, a)| D2D1_GRADIENT_STOP {
                position,
                color: color(1., a * alpha),
            })
            .collect::<Vec<_>>();
        let stops =
            t.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        t.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: D2D_POINT_2F {
                    x: p.left,
                    y: p.top,
                },
                endPoint: D2D_POINT_2F {
                    x: p.left,
                    y: p.bottom,
                },
            },
            None,
            &stops,
        )
    };
    t.FillRoundedRectangle(r, &gradient([0.14, 0.045, 0.005, 0.075])?);
    t.DrawRoundedRectangle(r, &gradient([0.69, 0.29, 0.16, 0.38])?, 1.3, None);
    Ok(())
}

// Stable drifts follow the top edge without keeping the renderer awake.
unsafe fn snow(t: &ID2D1DCRenderTarget, p: D2D_RECT_F, rad: f32, s: f32, b: &ID2D1SolidColorBrush) {
    let left = p.left + rad.max(4. * s);
    let right = p.right - rad.max(4. * s);
    if right <= left {
        return;
    }
    for shadow in [true, false] {
        b.SetColor(&if shadow {
            D2D1_COLOR_F {
                r: 0.65,
                g: 0.81,
                b: 0.98,
                a: 0.69,
            }
        } else {
            color(1., 0.98)
        });
        let mut x = left;
        let mut i = 0.;
        while x < right {
            let wave = (i * 0.71_f32).sin() * 0.5 + (i * 0.23_f32).cos() * 0.5;
            let height = (2.9 + 1.7 * wave) * s;
            let rx = (8.8 + 2.0 * wave) * s;
            let drift = D2D1_ELLIPSE {
                point: D2D_POINT_2F {
                    x,
                    y: p.top + if shadow { 1.0 } else { -0.35 } * s,
                },
                radiusX: rx,
                radiusY: height,
            };
            t.FillEllipse(&drift, b);
            x += 8. * s;
            i += 1.;
        }
    }
    for i in 0..((right - left) / (18. * s)) as usize {
        let x = left + (8. + 18. * i as f32) * s;
        let y = p.top - (7. + (i * 37 % 11) as f32) * s;
        let radius = if i % 4 == 0 { 1.7 } else { 1. } * s;
        b.SetColor(&color(1., if i % 3 == 1 { 0.58 } else { 0.93 }));
        t.FillEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F { x, y },
                radiusX: radius,
                radiusY: radius,
            },
            b,
        );
        if i % 6 == 1 {
            for j in 0..3 {
                let (dy, dx) = (j as f32 * std::f32::consts::PI / 3.).sin_cos();
                let point = |k: f32| D2D_POINT_2F {
                    x: x + k * dx * s,
                    y: y + k * dy * s,
                };
                t.DrawLine(point(-3.6), point(3.6), b, s, None);
            }
        }
    }
}
