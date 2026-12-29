//! A banner strip that Windows scrolls by itself.
//!
//! The text is drawn once into a graphics surface and handed to the desktop
//! compositor (DirectComposition) with a looping movement. From then on Venu
//! does nothing per frame: no drawing, no upload, no wake-up. The strip is
//! drawn again only when its text, look or size changes.
//!
//! A frame rate below the screen's own (Custom or Save battery) cannot be
//! given to the compositor, so then Venu moves the finished picture itself,
//! at that rate. That is still far cheaper than drawing it again.

use std::time::Instant;

use windows::core::{Interface, Result};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{E_BOUNDS, E_FAIL, HWND, POINT};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_POINT_2F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateDevice, ID2D1DeviceContext, D2D1_ANTIALIAS_MODE_ALIASED,
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::Direct3D11::ID3D11Device;
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice2, IDCompositionAnimation, IDCompositionDesktopDevice,
    IDCompositionSurface, IDCompositionTarget, IDCompositionVisual, IDCompositionVisual2,
    DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM,
};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;

use super::d2d_renderer::{premultiplied, text_origin, D2DRenderer, Edge};
use super::Look;
use crate::config::AppConfig;

/// The largest texture graphics hardware has to support. A phrase too long to
/// fit is scrolled by the drawing path in `d2d_renderer` instead.
const MAX_SURFACE: f32 = 16384.0;

/// The graphics device behind every strip.
#[derive(Clone)]
pub struct Compositor {
    d3d: ID3D11Device,
    pub(crate) device: IDCompositionDesktopDevice,
}

impl Compositor {
    pub fn new() -> Result<Self> {
        let (d3d, _) = crate::dock::new_d3d().ok_or(E_FAIL)?;
        unsafe {
            let d2d = D2D1CreateDevice(&d3d.cast::<IDXGIDevice>()?, None)?;
            let device = DCompositionCreateDevice2(&d2d)?;
            Ok(Self { d3d, device })
        }
    }

    /// False once the driver was reset or updated: everything made with this
    /// device is gone and has to be made again with a new one.
    pub fn alive(&self) -> bool {
        unsafe { self.d3d.GetDeviceRemovedReason() }.is_ok()
    }

    pub(crate) fn surface(
        &self,
        width: u32,
        height: u32,
        draw: impl FnOnce(&ID2D1DeviceContext) -> Result<()>,
    ) -> Result<IDCompositionSurface> {
        unsafe {
            let surface = self.device.CreateSurface(
                width,
                height,
                DXGI_FORMAT_B8G8R8A8_UNORM,
                DXGI_ALPHA_MODE_PREMULTIPLIED,
            )?;
            // The surface may sit anywhere inside a larger shared texture, so
            // drawing is moved to it and kept within it.
            let mut at = POINT::default();
            let target: ID2D1DeviceContext = surface.BeginDraw(None, &mut at)?;
            target.SetDpi(96.0, 96.0);
            target.SetTransform(&Matrix3x2::translation(at.x as f32, at.y as f32));
            let bounds = D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: width as f32,
                bottom: height as f32,
            };
            target.PushAxisAlignedClip(&bounds, D2D1_ANTIALIAS_MODE_ALIASED);
            let drawn = draw(&target);
            target.PopAxisAlignedClip();
            surface.EndDraw()?;
            drawn.map(|_| surface)
        }
    }
}

/// How far the text has moved, in pixels, as a function of time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Scroll {
    /// Position at `since`, always within one phrase.
    pub from: f32,
    pub since: Instant,
    /// Pixels a second; negative when reversed.
    pub speed: f32,
    /// Width of one phrase, after which the picture repeats.
    pub period: f32,
}

impl Scroll {
    fn at(&self, seconds: f64) -> f32 {
        (self.from as f64 + self.speed as f64 * seconds).rem_euclid(self.period as f64) as f32
    }

    pub fn now(&self) -> f32 {
        self.at(self.since.elapsed().as_secs_f64())
    }

    /// The same movement as offsets for the compositor: straight runs of
    /// (start time, start offset, pixels a second), and how long the last one
    /// lasts. The last run is the one that repeats.
    fn runs(&self) -> (Vec<(f64, f32, f32)>, f64) {
        let speed = self.speed.abs() as f64;
        // Distance left before the first jump back to the other end.
        let (left, restart) = if self.speed > 0.0 {
            (self.period - self.from, 0.0)
        } else {
            (self.from, -self.period)
        };
        let first = left as f64 / speed;
        let mut runs = Vec::with_capacity(2);
        if first > 0.0 {
            runs.push((0.0, -self.from, -self.speed));
        }
        runs.push((first, restart, -self.speed));
        (runs, self.period as f64 / speed)
    }

    /// The movement for the compositor to play, from the moment it is
    /// committed. It follows the clock, so `now` stays right for hours.
    pub fn animation(&self, device: &IDCompositionDesktopDevice) -> Result<IDCompositionAnimation> {
        unsafe {
            let animation = device.CreateAnimation()?;
            let (runs, lap) = self.runs();
            for &(start, offset, speed) in &runs {
                animation.AddCubic(start, offset, speed, 0.0, 0.0)?;
            }
            let last = runs.last().map_or(0.0, |run| run.0);
            animation.AddRepeat(last + lap, lap)?;
            Ok(animation)
        }
    }
}

/// What the picture on the strip was drawn from.
struct Drawn {
    look: Look,
    width: u32,
    height: u32,
}

pub struct GpuStrip {
    compositor: Compositor,
    _target: IDCompositionTarget,
    back: IDCompositionVisual2,
    text: IDCompositionVisual2,
    drawn: Option<Drawn>,
    scroll: Scroll,
    /// Whether the compositor moves the text, rather than Venu.
    looping: bool,
}

impl GpuStrip {
    pub fn new(hwnd: HWND, compositor: &Compositor) -> Result<Self> {
        unsafe {
            let device = &compositor.device;
            let target = device.CreateTargetForHwnd(hwnd, true)?;
            let back = device.CreateVisual()?;
            let text = device.CreateVisual()?;
            // Slow text moves by less than a pixel a frame.
            text.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
            back.AddVisual(&text, true, None::<&IDCompositionVisual>)?;
            target.SetRoot(&back)?;
            Ok(Self {
                compositor: compositor.clone(),
                _target: target,
                back,
                text,
                drawn: None,
                scroll: Scroll {
                    from: 0.0,
                    since: Instant::now(),
                    speed: 0.0,
                    period: 1.0,
                },
                looping: false,
            })
        }
    }

    /// Bring the strip up to date. `smooth` lets the compositor move the text
    /// at the screen's own rate. Returns whether Venu has to keep calling
    /// this to keep the text moving.
    pub fn update(
        &mut self,
        renderer: &mut D2DRenderer,
        width: u32,
        height: u32,
        config: &AppConfig,
        edge: Edge,
        smooth: bool,
    ) -> Result<bool> {
        let speed = config.animation.velocity();
        let current = self
            .drawn
            .as_ref()
            .is_some_and(|d| d.width == width && d.height == height && d.look.same_picture(config));
        let mut position = None;
        if !current {
            let period = self.draw(renderer, width, height, config, edge)?;
            position = Some(self.scroll.now().rem_euclid(period));
            self.scroll.period = period;
            self.drawn = Some(Drawn {
                look: Look::of(config),
                width,
                height,
            });
        }
        let looping = smooth && speed != 0.0;
        if speed != self.scroll.speed || looping != self.looping {
            position = position.or(Some(self.scroll.now()));
        }
        let steps = speed != 0.0 && !looping;
        if let Some(from) = position {
            // Carries on from where the text is, so a change never jumps.
            self.scroll = Scroll {
                from,
                since: Instant::now(),
                speed,
                period: self.scroll.period,
            };
            self.looping = looping;
        }
        if position.is_some() || steps {
            self.place(edge)?;
        }
        Ok(steps)
    }

    fn draw(
        &mut self,
        renderer: &mut D2DRenderer,
        width: u32,
        height: u32,
        config: &AppConfig,
        edge: Edge,
    ) -> Result<f32> {
        let (layout, period) = renderer.text_layout(width, height, config, edge)?;
        // Along the edge: a full strip, plus the phrase it scrolls through.
        let length = if edge.is_vertical() {
            height as f32
        } else {
            (width as f32 + period).ceil() + 1.0
        };
        if length > MAX_SURFACE {
            return Err(E_BOUNDS.into());
        }
        let (text_width, text_height) = if edge.is_vertical() {
            (width, height)
        } else {
            (length as u32, height)
        };
        let back = self.compositor.surface(width, height, |target| unsafe {
            target.Clear(Some(&premultiplied(config.colors.bg_color)));
            Ok(())
        })?;
        let text = self
            .compositor
            .surface(text_width, text_height, |target| unsafe {
                target.Clear(Some(&D2D1_COLOR_F::default()));
                target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                let brush =
                    target.CreateSolidColorBrush(&premultiplied(config.colors.text_color), None)?;
                let (x, y) = text_origin(width, height, config.font.size, edge);
                target.DrawTextLayout(
                    D2D_POINT_2F { x, y },
                    &layout,
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                );
                Ok(())
            })?;
        unsafe {
            self.back.SetContent(&back)?;
            self.text.SetContent(&text)?;
        }
        Ok(period)
    }

    /// Hand the current movement, or the current position, to the compositor.
    fn place(&self, edge: Edge) -> Result<()> {
        let device = &self.compositor.device;
        unsafe {
            if self.looping {
                let animation = self.scroll.animation(device)?;
                if edge.is_vertical() {
                    self.text.SetOffsetY(&animation)?;
                } else {
                    self.text.SetOffsetX(&animation)?;
                }
            } else {
                let offset = -self.scroll.now();
                if edge.is_vertical() {
                    self.text.SetOffsetY2(offset)?;
                } else {
                    self.text.SetOffsetX2(offset)?;
                }
            }
            device.Commit()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where the compositor puts the text after `t` seconds, by its rules:
    /// each run is a straight line, and the last `lap` seconds repeat.
    fn played(scroll: &Scroll, t: f64) -> f32 {
        let (runs, lap) = scroll.runs();
        let last = runs.last().unwrap().0;
        let t = if t >= last + lap {
            last + (t - last) % lap
        } else {
            t
        };
        let run = runs.iter().rev().find(|run| run.0 <= t).unwrap();
        run.1 + run.2 * (t - run.0) as f32
    }

    #[test]
    fn compositor_movement_matches_the_scroll_position() {
        for speed in [120.0, -75.0, 5.0] {
            for from in [0.0, 40.0, 299.0] {
                let scroll = Scroll {
                    from,
                    since: Instant::now(),
                    speed,
                    period: 300.0,
                };
                for step in 0..400 {
                    let t = step as f64 * 0.37;
                    // Offsets 0 and -300 show the same picture.
                    let gap = (played(&scroll, t) + scroll.at(t)).rem_euclid(300.0);
                    assert!(
                        !(0.05..=299.95).contains(&gap),
                        "speed {speed} from {from} at {t}: {gap}"
                    );
                }
            }
        }
    }

    #[test]
    fn compositor_runs_start_in_order_and_stay_on_the_strip() {
        for (from, speed) in [(0.0, 60.0), (0.0, -60.0), (120.0, 60.0), (120.0, -60.0)] {
            let scroll = Scroll {
                from,
                since: Instant::now(),
                speed,
                period: 300.0,
            };
            let (runs, _) = scroll.runs();
            assert_eq!(runs[0].0, 0.0);
            assert!(runs.windows(2).all(|w| w[0].0 < w[1].0));
            for step in 0..200 {
                let offset = played(&scroll, step as f64 * 0.1);
                assert!((-300.01..=0.01).contains(&offset), "{offset}");
            }
        }
    }
}
