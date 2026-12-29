//! A Direct2D render target backed by a top-down 32-bit DIB.
//!
//! Layered windows are updated with `UpdateLayeredWindow`, which wants an HDC
//! holding premultiplied BGRA. So we render through an `ID2D1DCRenderTarget`
//! bound to a memory DC that owns a DIB section, then hand that DC to the
//! window. The overlay marquee has its own copy of this dance; the notch keeps
//! a separate one so the two can evolve independently.

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, SelectObject,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC,
};

use std::sync::{Arc, Weak};

thread_local! {
    // A single Direct2D factory shares device resources between the notch and Dock.
    // Never destroy DirectX objects during Windows thread teardown.
    static FACTORY:std::cell::RefCell<Weak<ID2D1Factory>>=const{std::cell::RefCell::new(Weak::new())};
}

pub struct D2DSurface {
    pub factory: Arc<ID2D1Factory>,
    target: Option<ID2D1DCRenderTarget>,
    mem_dc: HDC,
    hbitmap: HBITMAP,
    old_hbitmap: HBITMAP,
    /// The DIB's pixels: top-down rows of premultiplied BGRA, `width * 4`
    /// bytes each. Owned by `hbitmap`.
    bits: *mut u8,
    width: u32,
    height: u32,
    /// Pixels per DIP. Drawing code works in DIPs, so a scale draws the same
    /// picture larger or smaller with sharp edges and text.
    scale: f32,
    /// Bumped every time the render target is rebuilt. Device-dependent
    /// resources cached elsewhere (bitmaps, brushes) compare against this to
    /// know when they have gone stale.
    generation: u64,
    software: bool,
}

unsafe impl Send for D2DSurface {}
unsafe impl Sync for D2DSurface {}

impl D2DSurface {
    pub fn new() -> windows::core::Result<Self> {
        let factory = FACTORY.with(|slot| -> windows::core::Result<Arc<ID2D1Factory>> {
            if let Some(f) = slot.borrow().upgrade() {
                return Ok(f);
            }
            let factory: ID2D1Factory =
                unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
            let factory = Arc::new(factory);
            *slot.borrow_mut() = Arc::downgrade(&factory);
            Ok(factory)
        })?;

        Ok(Self {
            factory,
            target: None,
            mem_dc: HDC::default(),
            hbitmap: HBITMAP::default(),
            old_hbitmap: HBITMAP::default(),
            bits: std::ptr::null_mut(),
            width: 0,
            height: 0,
            scale: 1.0,
            generation: 0,
            software: false,
        })
    }

    /// Small surfaces can avoid allocating a per-window graphics device.
    pub(crate) fn lightweight() -> windows::core::Result<Self> {
        let mut surface = Self::new()?;
        surface.software = true;
        Ok(surface)
    }

    pub fn target(&self) -> Option<&ID2D1DCRenderTarget> {
        self.target.as_ref()
    }

    pub fn dc(&self) -> HDC {
        self.mem_dc
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// The target's size in DIPs, the units everything is drawn in.
    pub fn dip_size(&self) -> (f32, f32) {
        (
            self.width as f32 / self.scale,
            self.height as f32 / self.scale,
        )
    }

    /// Draw everything `scale` times larger, in device pixels. Kept across
    /// rebuilds of the target.
    pub fn set_scale(&mut self, scale: f32) {
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        if scale == self.scale {
            return;
        }
        self.scale = scale;
        if let Some(target) = &self.target {
            unsafe { target.SetDpi(96.0 * scale, 96.0 * scale) };
        }
    }

    /// The last frame as rows of premultiplied BGRA, `width * 4` bytes each.
    pub fn pixels(&self) -> &[u8] {
        if self.bits.is_null() {
            return &[];
        }
        // GDI may still be holding drawing back in a batch.
        unsafe {
            let _ = GdiFlush();
        }
        // SAFETY: as in `read_rgba`.
        unsafe {
            std::slice::from_raw_parts(self.bits, self.width as usize * self.height as usize * 4)
        }
    }

    /// Copy the top-left `width` x `height` pixels of the last frame out as
    /// rows of premultiplied RGBA, the order egui's textures take. Clipped to
    /// the target.
    pub fn read_rgba(&self, width: u32, height: u32, out: &mut Vec<u8>) {
        out.clear();
        if self.bits.is_null() {
            return;
        }
        let (width, height) = (
            width.min(self.width) as usize,
            height.min(self.height) as usize,
        );
        let stride = self.width as usize * 4;
        // GDI may still be holding drawing back in a batch.
        unsafe {
            let _ = GdiFlush();
        }
        // SAFETY: `bits` points at the DIB section owned by `hbitmap`: exactly
        // `self.width * self.height` 32-bit pixels, top-down with no row
        // padding, alive until `release`.
        let bgra = unsafe { std::slice::from_raw_parts(self.bits, stride * self.height as usize) };
        out.reserve(width * height * 4);
        for row in bgra.chunks_exact(stride).take(height) {
            out.extend_from_slice(&row[..width * 4]);
        }
        bgra_to_rgba(out);
    }

    /// Guarantee a target of exactly `width` x `height`. Cheap no-op when the
    /// size is unchanged, which is the common case: the notch window is fixed
    /// at its expanded footprint and only the painted shape animates.
    pub fn ensure(&mut self, width: u32, height: u32) -> windows::core::Result<()> {
        if self.width == width
            && self.height == height
            && !self.mem_dc.is_invalid()
            && self.target.is_some()
        {
            return Ok(());
        }

        self.release();

        if width == 0 || height == 0 {
            return Ok(());
        }

        unsafe {
            let mem_dc = CreateCompatibleDC(None);
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width as i32,
                    biHeight: -(height as i32), // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let hbitmap = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let old_hbitmap = SelectObject(mem_dc, hbitmap);

            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: if self.software {
                    windows::Win32::Graphics::Direct2D::D2D1_RENDER_TARGET_TYPE_SOFTWARE
                } else {
                    D2D1_RENDER_TARGET_TYPE_DEFAULT
                },
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0 * self.scale,
                dpiY: 96.0 * self.scale,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };

            let target: ID2D1DCRenderTarget = self.factory.CreateDCRenderTarget(&props)?;
            let rect = RECT {
                left: 0,
                top: 0,
                right: width as i32,
                bottom: height as i32,
            };
            target.BindDC(mem_dc, &rect)?;

            // ClearType cannot work on a surface with real transparency; it
            // would fringe every glyph against whatever is behind the window.
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            target.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);

            self.mem_dc = mem_dc;
            self.hbitmap = hbitmap;
            self.old_hbitmap = HBITMAP(old_hbitmap.0);
            self.bits = bits.cast();
            self.width = width;
            self.height = height;
            self.target = Some(target);
            self.generation = self.generation.wrapping_add(1);
        }

        Ok(())
    }

    fn release(&mut self) {
        unsafe {
            self.target = None;
            if !self.mem_dc.is_invalid() {
                if !self.old_hbitmap.is_invalid() {
                    SelectObject(self.mem_dc, self.old_hbitmap);
                }
                if !self.hbitmap.is_invalid() {
                    let _ = DeleteObject(self.hbitmap);
                }
                let _ = DeleteDC(self.mem_dc);
            }
            self.mem_dc = HDC::default();
            self.hbitmap = HBITMAP::default();
            self.old_hbitmap = HBITMAP::default();
            self.bits = std::ptr::null_mut();
            self.width = 0;
            self.height = 0;
        }
    }
}

impl Drop for D2DSurface {
    fn drop(&mut self) {
        self.release();
    }
}

/// Swap blue and red in place. Both orders are premultiplied, so nothing
/// else changes.
fn bgra_to_rgba(pixels: &mut [u8]) {
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_come_out_in_egui_order() {
        let mut pixels = vec![10, 20, 30, 40, 1, 2, 3, 255];
        bgra_to_rgba(&mut pixels);
        assert_eq!(pixels, vec![30, 20, 10, 40, 3, 2, 1, 255]);
    }
}
