//! Moving text in the notch that Windows scrolls by itself.
//!
//! Drawing the notch again for every step of its text is by far the most
//! expensive thing an otherwise resting notch can do. So once the text has
//! settled, it is drawn a single time into a small click-through window on top
//! of the notch and the desktop compositor is given a looping movement for it.
//! From then on Venu does nothing per frame.
//!
//! The notch owns the window, so Windows always keeps it directly above.
//! [`crate::notch::window`] decides when to hand the text over and takes it
//! back, at the same position, as soon as anything about it changes.

use std::time::{Duration, Instant};

use windows::core::{w, Interface, Result};
use windows::Win32::Foundation::{E_BOUNDS, HWND};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_PROPERTIES1, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
};
use windows::Win32::Graphics::DirectComposition::{
    IDCompositionDevice2, IDCompositionTarget, IDCompositionVisual,
    DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::overlay::gpu_strip::{Compositor, Scroll};

use super::paint::{MovingText, Painter, Picture};

/// The largest texture graphics hardware has to support.
const MAX_SURFACE: f32 = 16384.0;

/// How much the text may fade from one slice of the strip to the next.
const FADE_STEP: u8 = 10;

/// Everything the strip shows. The text moves on its own; nothing else may
/// change without it being made again.
#[derive(Debug, Clone, PartialEq)]
pub struct StripLook {
    pub text: MovingText,
    /// Top-left corner of the notch's window on the screen.
    pub window: (i32, i32),
    /// Pixels a second; negative when reversed.
    pub velocity: f32,
}

struct Shown {
    look: StripLook,
    scroll: Scroll,
}

pub struct TextStrip {
    hwnd: HWND,
    compositor: Compositor,
    target: IDCompositionTarget,
    shown: Option<Shown>,
    hidden_at: Instant,
}

impl Drop for TextStrip {
    fn drop(&mut self) {
        unsafe {
            let _ = self.target.SetRoot(None);
            let _ = self.compositor.device.Commit();
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

impl TextStrip {
    /// `None` where Windows cannot do it; the notch then draws every step.
    pub fn new(notch: HWND) -> Option<Self> {
        unsafe { Self::with(notch, Compositor::new().ok()?) }
            .map_err(|e| eprintln!("[notch] could not create a text strip: {e:?}"))
            .ok()
    }

    unsafe fn with(notch: HWND, compositor: Compositor) -> Result<Self> {
        let instance = GetModuleHandleW(None)?;
        let name = w!("VenuNotchText");
        let _ = RegisterClassW(&WNDCLASSW {
            hInstance: instance.into(),
            lpszClassName: name,
            lpfnWndProc: Some(crate::underlay::proc),
            ..Default::default()
        });
        let band = WINDOW_EX_STYLE(GetWindowLongW(notch, GWL_EXSTYLE) as u32) & WS_EX_TOPMOST;
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE
                | WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | band,
            name,
            w!("Venu notch text"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            notch,
            None,
            instance,
            None,
        )?;
        let target = match compositor.device.CreateTargetForHwnd(hwnd, true) {
            Ok(target) => target,
            Err(e) => {
                let _ = DestroyWindow(hwnd);
                return Err(e);
            }
        };
        Ok(Self {
            hwnd,
            compositor,
            target,
            shown: None,
            hidden_at: Instant::now(),
        })
    }

    /// False once the graphics driver was reset or updated: the pictures are
    /// gone and the strip has to be made again.
    pub fn alive(&self) -> bool {
        self.compositor.alive()
    }

    pub fn look(&self) -> Option<&StripLook> {
        self.shown.as_ref().map(|shown| &shown.look)
    }

    /// How long the strip has been on screen.
    pub fn shown_for(&self) -> Duration {
        self.shown
            .as_ref()
            .map_or(Duration::ZERO, |shown| shown.scroll.since.elapsed())
    }

    /// How long it has not been.
    pub fn unused_for(&self) -> Duration {
        match self.shown {
            Some(_) => Duration::ZERO,
            None => self.hidden_at.elapsed(),
        }
    }

    /// How far the text has moved by now, as `NotchState::marquee_offset`.
    pub fn offset(&self) -> f32 {
        self.shown.as_ref().map_or(0.0, |shown| shown.scroll.now())
    }

    /// Draw the text and set it moving from `offset`.
    pub fn show(&mut self, painter: &mut Painter, look: &StripLook, offset: f32) -> Result<()> {
        let [left, top, right, bottom] = look.text.band;
        let (x, y) = (left.floor(), top.floor());
        let size = ((right.ceil() - x) as u32, (bottom.ceil() - y) as u32);
        if size.0 as f32 + look.text.period + 2.0 > MAX_SURFACE {
            return Err(E_BOUNDS.into());
        }
        let (text, mask) = painter.moving_pictures(&look.text, (x, y), size)?;
        let mut scroll = Scroll {
            from: offset.rem_euclid(look.text.period),
            since: Instant::now(),
            speed: look.velocity,
            period: look.text.period,
        };
        self.place(&text, &mask, &mut scroll)?;
        unsafe {
            SetWindowPos(
                self.hwnd,
                None,
                look.window.0 + x as i32,
                look.window.1 + y as i32,
                size.0 as i32,
                size.1 as i32,
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW,
            )?;
        }
        self.shown = Some(Shown {
            look: look.clone(),
            scroll,
        });
        Ok(())
    }

    pub fn hide(&mut self) {
        if self.shown.take().is_some() {
            self.hidden_at = Instant::now();
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }

    /// Give the compositor the text and its movement. The fade at the ends is
    /// made of thin upright slices, each showing the same text a little
    /// fainter, because the compositor can fade a slice but not a gradient.
    fn place(&self, text: &Picture, mask: &Picture, scroll: &mut Scroll) -> Result<()> {
        let device = &self.compositor.device;
        let surface = self
            .compositor
            .surface(text.width, text.height, |target| unsafe {
                target.Clear(Some(&D2D1_COLOR_F::default()));
                let bitmap = target.CreateBitmap(
                    D2D_SIZE_U {
                        width: text.width,
                        height: text.height,
                    },
                    Some(text.pixels.as_ptr().cast()),
                    text.width * 4,
                    &D2D1_BITMAP_PROPERTIES1 {
                        pixelFormat: D2D1_PIXEL_FORMAT {
                            format: DXGI_FORMAT_B8G8R8A8_UNORM,
                            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                        },
                        dpiX: 96.0,
                        dpiY: 96.0,
                        ..Default::default()
                    },
                )?;
                target.DrawBitmap(
                    &bitmap,
                    None,
                    1.0,
                    D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                    None,
                    None,
                );
                Ok(())
            })?;
        // The fade is the same on every row.
        let row = (mask.height / 2 * mask.width) as usize * 4;
        let alphas: Vec<u8> = (0..mask.width as usize)
            .map(|x| mask.pixels[row + x * 4 + 3])
            .collect();
        unsafe {
            let movement = scroll.animation(device)?;
            let root = device.CreateVisual()?;
            for (from, to, alpha) in slices(&alphas) {
                let slice = device.CreateVisual()?;
                slice.SetClip2(&D2D_RECT_F {
                    left: from as f32,
                    top: 0.0,
                    right: to as f32,
                    bottom: mask.height as f32,
                })?;
                let part = device.CreateVisual()?;
                part.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
                part.SetContent(&surface)?;
                part.SetOffsetX(&movement)?;
                if alpha < 1.0 {
                    let fade = device.cast::<IDCompositionDevice2>()?.CreateEffectGroup()?;
                    fade.SetOpacity2(alpha)?;
                    part.SetEffect(&fade)?;
                }
                slice.AddVisual(&part, true, None::<&IDCompositionVisual>)?;
                root.AddVisual(&slice, true, None::<&IDCompositionVisual>)?;
            }
            self.target.SetRoot(&root)?;
            // The movement starts here, not before the upload above, which can
            // take long enough on a busy computer to put the clock out of step.
            scroll.since = Instant::now();
            device.Commit()
        }
    }
}

/// Neighbouring columns of about the same opacity as (from, to, opacity).
/// Columns that show nothing are left out.
fn slices(alphas: &[u8]) -> Vec<(usize, usize, f32)> {
    let mut slices = Vec::new();
    let mut from = 0;
    for to in 1..=alphas.len() {
        let same = alphas.get(to).is_some_and(|a| {
            a.abs_diff(alphas[from]) < FADE_STEP && (*a == 255) == (alphas[from] == 255)
        });
        if same {
            continue;
        }
        let sum: f32 = alphas[from..to].iter().map(|a| *a as f32).sum();
        let alpha = sum / (to - from) as f32 / 255.0;
        if alpha > 0.0 {
            slices.push((from, to, alpha));
        }
        from = to;
    }
    slices
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slices_follow_the_fade_and_cover_the_text_once() {
        let fade = 40;
        let alphas: Vec<u8> = (0..300)
            .map(|x: usize| (x.min(299 - x).min(fade) * 255 / fade) as u8)
            .collect();
        let slices = slices(&alphas);
        assert!(slices.len() < 2 * fade + 2);
        assert!(slices.windows(2).all(|s| s[0].1 == s[1].0));
        assert_eq!((slices[0].0, slices.last().unwrap().1), (0, 300));
        for (from, to, alpha) in slices {
            for a in &alphas[from..to] {
                assert!((*a as f32 / 255.0 - alpha).abs() * 255.0 < FADE_STEP as f32);
            }
        }
    }
}
