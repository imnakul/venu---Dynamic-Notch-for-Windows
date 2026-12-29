//! Design tokens for the notch.
//!
//! The notch is a single instrument panel: one surface colour, one warm accent,
//! and a three-step type ramp. Keeping every value here means the painting code
//! never invents a colour inline — and it is what makes the three themes a
//! table lookup rather than a set of branches scattered through the painter.

use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;

use crate::config::{NotchConfig, NotchTheme};
use crate::design;

/// sRGB + alpha, straight (not premultiplied).
pub type Rgba = [f32; 4];

// -- Palette -----------------------------------------------------------------

/// Every colour that changes with the theme.
///
/// The painter takes one of these and never reaches for a constant, so adding
/// a theme is a matter of adding a row here rather than hunting through the
/// drawing code for hardcoded greys.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    /// Hairline separating the slab from whatever is behind it.
    pub edge: Rgba,
    /// Specular band along the top lip; sells the "glass" read.
    pub sheen: Rgba,
    /// Divider rules inside the panel.
    pub rule: Rgba,
    /// Fill behind inset content (list rows, thumbnails).
    pub well: Rgba,

    pub text_hi: Rgba,
    pub text_mid: Rgba,
    pub text_lo: Rgba,

    /// Colour the caption scrim and marquee edge-fades tend toward. Dark on
    /// dark themes, light on light ones.
    pub scrim: Rgba,

    /// How hard the drop shadow falls. The same shadow looks heavier under a
    /// light panel than under a black slab, so Light uses less.
    pub shadow_strength: f32,

    /// How strong the soft dark backing behind each line of text is. Only for
    /// themes where a bright wallpaper can show through.
    pub halo: f32,

    /// Whether this theme wants a blurred capture of the screen behind it.
    pub blur_backdrop: bool,

    /// Downscale factor for the blur capture (e.g. 8 for frosted, 18 for heavy blur).
    pub blur_downscale: i32,
}

impl Palette {
    pub fn for_theme(theme: NotchTheme) -> Self {
        match theme {
            NotchTheme::Dark => Self {
                edge: [1.0, 1.0, 1.0, 0.085],
                sheen: [1.0, 1.0, 1.0, 0.055],
                rule: [1.0, 1.0, 1.0, 0.07],
                well: [1.0, 1.0, 1.0, 0.035],
                text_hi: [0.957, 0.957, 0.969, 1.0],
                text_mid: [0.690, 0.690, 0.735, 1.0],
                text_lo: [0.530, 0.530, 0.580, 1.0],
                scrim: [0.0, 0.0, 0.0, 1.0],
                shadow_strength: 1.0,
                halo: 0.0,
                blur_backdrop: false,
                blur_downscale: 0,
            },

            // Not merely the dark ramp inverted: dark-on-light needs more
            // contrast at the bottom of the ramp to stay legible, and far less
            // sheen, because a bright panel has no headroom for a highlight.
            NotchTheme::Light => Self {
                edge: [0.0, 0.0, 0.0, 0.12],
                sheen: [1.0, 1.0, 1.0, 0.5],
                rule: [0.0, 0.0, 0.0, 0.10],
                well: [0.0, 0.0, 0.0, 0.05],
                text_hi: [0.07, 0.07, 0.10, 1.0],
                text_mid: [0.29, 0.29, 0.34, 1.0],
                text_lo: [0.40, 0.40, 0.45, 1.0],
                scrim: [1.0, 1.0, 1.0, 1.0],
                shadow_strength: 0.7,
                halo: 0.0,
                blur_backdrop: false,
                blur_downscale: 0,
            },

            // Frosted sits on a live blur of the screen, so its type has to
            // survive an unknown background: the ramp is pushed brighter and
            // the edge harder than Dark's.
            NotchTheme::Frosted => Self {
                edge: [1.0, 1.0, 1.0, 0.20],
                sheen: [1.0, 1.0, 1.0, 0.16],
                rule: [1.0, 1.0, 1.0, 0.14],
                well: [1.0, 1.0, 1.0, 0.10],
                text_hi: [1.0, 1.0, 1.0, 1.0],
                text_mid: [0.86, 0.87, 0.91, 1.0],
                text_lo: [0.80, 0.81, 0.85, 1.0],
                scrim: [0.0, 0.0, 0.0, 1.0],
                shadow_strength: 0.8,
                halo: 0.16,
                blur_backdrop: true,
                blur_downscale: 8,
            },

            // Transparent offers pure clear see-through glass without blur.
            // Crisp edge definition and high-contrast type keep it easily readable over any desktop.
            NotchTheme::Transparent => Self {
                edge: [1.0, 1.0, 1.0, 0.28],
                sheen: [1.0, 1.0, 1.0, 0.22],
                rule: [1.0, 1.0, 1.0, 0.18],
                well: [0.0, 0.0, 0.0, 0.20],
                text_hi: [1.0, 1.0, 1.0, 1.0],
                text_mid: [0.95, 0.95, 0.98, 1.0],
                text_lo: [0.88, 0.88, 0.92, 1.0],
                scrim: [0.0, 0.0, 0.0, 0.85],
                shadow_strength: 1.1,
                halo: 0.34,
                blur_backdrop: false,
                blur_downscale: 0,
            },

            // Blurred uses deep, heavy diffusion blur (downscale factor 18)
            // for an ultra-smooth, creamy ambient glass look.
            NotchTheme::Blurred => Self {
                edge: [1.0, 1.0, 1.0, 0.16],
                sheen: [1.0, 1.0, 1.0, 0.12],
                rule: [1.0, 1.0, 1.0, 0.12],
                well: [1.0, 1.0, 1.0, 0.08],
                text_hi: [1.0, 1.0, 1.0, 1.0],
                text_mid: [0.84, 0.85, 0.89, 1.0],
                text_lo: [0.79, 0.80, 0.84, 1.0],
                scrim: [0.0, 0.0, 0.0, 1.0],
                shadow_strength: 0.85,
                halo: 0.16,
                blur_backdrop: true,
                blur_downscale: 18,
            },

            // Acrylic offers Windows Fluent Acrylic styling with balanced diffusion and rich ambient tint.
            NotchTheme::Acrylic => Self {
                edge: [1.0, 1.0, 1.0, 0.18],
                sheen: [1.0, 1.0, 1.0, 0.14],
                rule: [1.0, 1.0, 1.0, 0.12],
                well: [1.0, 1.0, 1.0, 0.06],
                text_hi: [0.98, 0.98, 1.0, 1.0],
                text_mid: [0.82, 0.83, 0.88, 1.0],
                text_lo: [0.76, 0.77, 0.81, 1.0],
                scrim: [0.0, 0.0, 0.0, 1.0],
                shadow_strength: 0.9,
                halo: 0.12,
                blur_backdrop: true,
                blur_downscale: 12,
            },
        }
    }
}

// -- Type scale --------------------------------------------------------------

/// Tracked, uppercase micro-label ("TODAY", "RIGHT NOW").
pub const SIZE_LABEL: f32 = design::SMALL;
pub const TRACK_LABEL: f32 = 1.2;
pub const SIZE_BODY: f32 = design::BODY;
pub const SIZE_HEADING: f32 = design::HEADING;
pub const SIZE_LEAD: f32 = design::TITLE;
/// The clock and the timer: the only text on the page that matters.
pub const SIZE_CLOCK: f32 = 56.0;
pub const SIZE_PILL: f32 = design::BODY;

// -- Metrics -----------------------------------------------------------------

/// Breathing room around the slab inside the window, reserved for the shadow.
pub const SHADOW_PAD: i32 = 44;

/// How far the shadow reaches past the silhouette at a given expansion.
///
/// Shared by the painter and the window, which trims itself to the silhouette
/// plus this. If the two disagreed the shadow would be sliced off by the
/// window edge, so they read it from here rather than each holding a copy.
pub fn shadow_spread(expand: f32) -> f32 {
    crate::notch::anim::lerp(10.0, 34.0, expand.clamp(0.0, 1.0))
}
/// Panel padding when expanded.
pub const GUTTER: f32 = 26.0;
/// Fraction of the panel width given to the left half of a split slide.
pub const SPLIT_RATIO: f32 = 0.44;
// Corner radii and shoulder reach are user settings now — see
// `config::ShapeConfig`, whose defaults are the values that used to live here.

/// The colour Direct2D takes for brushes and gradient stops. It wants straight
/// colour and does the multiplying itself, even when the surface it draws on is
/// premultiplied. Every solid brush in the notch goes through here.
pub fn d2d(c: Rgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c[0],
        g: c[1],
        b: c[2],
        a: c[3],
    }
}

/// The solid colour text is read against: the panel over its theme's own dark
/// or light. The user's surface colour counts, whatever theme it is set on.
pub fn ground(notch: &NotchConfig) -> Rgba {
    let under = Palette::for_theme(notch.theme).scrim;
    let top = notch.surface;
    let mix = |i: usize| top[i] * top[3] + under[i] * (1.0 - top[3]);
    [mix(0), mix(1), mix(2), 1.0]
}

/// Scale a colour's alpha, e.g. to fade content in behind the opening shape.
pub fn fade(c: Rgba, alpha: f32) -> Rgba {
    [c[0], c[1], c[2], c[3] * alpha.clamp(0.0, 1.0)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::contrast;

    /// `top` laid over an opaque `under`.
    fn over(top: Rgba, under: Rgba) -> Rgba {
        let mix = |i: usize| top[i] * top[3] + under[i] * (1.0 - top[3]);
        [mix(0), mix(1), mix(2), 1.0]
    }

    #[test]
    fn brush_colour_stays_straight() {
        let c = d2d([1.0, 0.5, 0.25, 0.1]);
        assert_eq!([c.r, c.g, c.b, c.a], [1.0, 0.5, 0.25, 0.1]);
    }

    /// WCAG AA for small text, on the panel and on the rows inside it.
    #[test]
    fn text_is_readable_on_solid_themes() {
        for theme in [NotchTheme::Dark, NotchTheme::Light] {
            let pal = Palette::for_theme(theme);
            let panel = over(theme.default_surface(), pal.scrim);
            let row = over(pal.well, panel);
            for (name, text) in [
                ("hi", pal.text_hi),
                ("mid", pal.text_mid),
                ("lo", pal.text_lo),
            ] {
                for (place, under) in [("panel", panel), ("row", row)] {
                    let ratio = contrast(text, under);
                    assert!(ratio >= 4.5, "{theme:?} {name} on {place}: {ratio:.2}");
                }
            }
            let tile = over(fade(pal.text_hi, 0.10), panel);
            let ratio = contrast(pal.text_mid, tile);
            assert!(ratio >= 4.5, "{theme:?} Off tile: {ratio:.2}");
        }
    }
}
