//! One set of sizes, colours and parts for every Venu surface drawn on glass.
//!
//! Sizes are in design pixels, before display scaling. The user's own
//! roundness, opacity, accent and font always win over the defaults here.
//! See docs/DESIGN.md.

use crate::config::NotchConfig;

pub type Rgba = [f32; 4];

/// Corners.
pub const CHIP: f32 = 6.;
pub const CONTROL: f32 = 10.;
pub const CARD: f32 = 16.;
pub const PANEL: f32 = 24.;

/// Text sizes.
pub const SMALL: f32 = 11.;
pub const BODY: f32 = 13.;
pub const HEADING: f32 = 15.;
pub const TITLE: f32 = 20.;
/// Readings: a percentage or a count that is the point of the page.
pub const NUMBER: f32 = 30.;

/// Icon sizes: standard, and the quiet one for "dismiss" and list chevrons.
pub const ICON: f32 = 16.;
pub const ICON_SMALL: f32 = 12.;

/// White text on glass, by importance.
pub const HIGH: f32 = 0.97;
pub const MID: f32 = 0.74;
pub const LOW: f32 = 0.60;

/// White fills on glass.
pub const CARD_FILL: f32 = 0.08;
pub const HOVER_FILL: f32 = 0.11;
pub const TRACK_FILL: f32 = 0.19;
pub const SEPARATOR: f32 = 0.16;
/// Between groups that sit straight on the Dock, with no card around them.
pub const DIVIDER: f32 = 0.30;

/// The glass every panel is tinted with, and how much of the blur shows.
pub const GLASS: [f32; 3] = [0.08, 0.09, 0.12];
pub const BACKDROP: f32 = 0.72;

/// Close, End task, Clear: anything that ends or removes something.
pub const DANGER: Rgba = [1., 0.62, 0.60, 1.];
/// Running low, or close to a limit.
pub const WARNING: Rgba = [1., 0.80, 0.30, 1.];

/// One menu row, in the Dock's and the notch's menus.
pub mod menu {
    pub const ROW: f32 = 32.;
    /// From the edge of the glass to the row's highlight.
    pub const INSET: f32 = 8.;
    /// From the highlight's left edge.
    pub const GLYPH: f32 = 18.;
    pub const LABEL: f32 = 36.;
}

pub mod switch {
    pub const WIDTH: f32 = 34.;
    pub const HEIGHT: f32 = 20.;
    pub const KNOB: f32 = 16.;
}

pub mod slider {
    pub const RAIL: f32 = 4.;
    /// Radius.
    pub const KNOB: f32 = 7.;
    /// Shown around the knob under the pointer.
    pub const HALO: f32 = 4.;
}

/// How solid a menu or panel is, from the user's 0–100 opacity.
pub fn panel_tint(opacity: u32) -> f32 {
    0.63 + opacity.min(90) as f32 * 0.002
}

/// The user's roundness, applied to a panel's outer corners.
pub fn panel_corner(roundness: u32) -> f32 {
    PANEL * roundness.min(100) as f32 / 100.
}

/// Parts inside a panel are never rounder than the panel.
pub fn inner_corner(corner: f32, roundness: u32) -> f32 {
    corner.min(panel_corner(roundness))
}

fn luminance(c: Rgba) -> f32 {
    let lin = |v: f32| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
}

/// WCAG contrast between two opaque colours, 1 to 21.
pub fn contrast(a: Rgba, b: Rgba) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The accent, lightened just enough to be seen on dark glass.
pub fn on_glass(accent: Rgba) -> Rgba {
    readable(accent, [GLASS[0], GLASS[1], GLASS[2], 1.])
}

/// `color`, moved toward white or black only as far as small text on `ground`
/// needs (4.5 to 1). A colour that already reads is returned unchanged.
pub fn readable(color: Rgba, ground: Rgba) -> Rgba {
    let toward = if contrast(ground, [1.; 4]) >= contrast(ground, [0., 0., 0., 1.]) {
        1.
    } else {
        0.
    };
    let mut c = [color[0], color[1], color[2], 1.];
    for _ in 0..40 {
        if contrast(c, ground) >= 4.5 {
            break;
        }
        for v in &mut c[..3] {
            *v += (toward - *v) * 0.1;
        }
    }
    c
}

/// Dark or white, whichever reads better on a filled accent.
pub fn ink_on(fill: Rgba) -> Rgba {
    let dark = [0.07, 0.07, 0.08, 1.];
    let white = [1.; 4];
    if contrast(fill, dark) >= contrast(fill, white) {
        dark
    } else {
        white
    }
}

/// White, unless the switch is on in a colour white would vanish into.
pub fn knob_on(fill: Rgba) -> Rgba {
    if contrast(fill, [1.; 4]) < 1.6 {
        ink_on(fill)
    } else {
        [1.; 4]
    }
}

/// The colour and font chosen for the notch, which every other surface follows.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub accent: Rgba,
    pub font: String,
}

impl Look {
    /// Compares without copying, so it can run on every tick.
    pub fn matches(&self, notch: &NotchConfig) -> bool {
        self.font == notch.font_family && self.accent == on_glass(notch.accent)
    }
}

impl From<&NotchConfig> for Look {
    fn from(notch: &NotchConfig) -> Self {
        Self {
            accent: on_glass(notch.accent),
            font: notch.font_family.clone(),
        }
    }
}

impl Default for Look {
    fn default() -> Self {
        Self::from(&NotchConfig::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_accent_is_visible_on_glass() {
        let glass = [GLASS[0], GLASS[1], GLASS[2], 1.];
        for accent in [
            [0., 0., 0., 1.],
            [0.05, 0.05, 0.4, 1.],
            [0.6, 0., 0., 1.],
            [1., 0.604, 0.235, 0.2],
            [1.; 4],
        ] {
            let c = on_glass(accent);
            assert!(contrast(c, glass) >= 4.5, "{accent:?} became {c:?}");
            assert_eq!(c[3], 1.);
            assert!(contrast(c, ink_on(c)) >= 4.5, "text on {c:?}");
            assert!(contrast(c, knob_on(c)) >= 1.6, "knob on {c:?}");
        }
    }

    #[test]
    fn coloured_text_reads_on_light_and_dark() {
        for ground in [[0.965, 0.965, 0.976, 1.], [0.031, 0.031, 0.043, 1.]] {
            for color in [
                [1., 0.604, 0.235, 1.],
                [0.88, 0.12, 0.35, 1.],
                [1., 0.9, 0.2, 1.],
                [0., 0., 0., 1.],
                [1.; 4],
            ] {
                assert!(contrast(readable(color, ground), ground) >= 4.5);
            }
        }
    }

    #[test]
    fn a_readable_accent_is_left_alone() {
        let ember = NotchConfig::default().accent;
        assert_eq!(on_glass(ember), ember);
        assert_eq!(knob_on(ember), [1.; 4]);
    }

    #[test]
    fn roundness_always_wins() {
        assert_eq!(panel_corner(100), PANEL);
        assert_eq!(inner_corner(CARD, 100), CARD);
        assert_eq!(inner_corner(CARD, 0), 0.);
        assert!(inner_corner(CONTROL, 20) < CONTROL);
    }

    #[test]
    fn look_follows_the_notch() {
        let mut notch = NotchConfig::default();
        let look = Look::from(&notch);
        assert!(look.matches(&notch));
        notch.accent = [0.2, 0.9, 0.4, 1.];
        assert!(!look.matches(&notch));
        notch = NotchConfig::default();
        notch.font_family = "Segoe UI".into();
        assert!(!look.matches(&notch));
    }

    /// The number written straight into each `name(…)` call in `line`.
    fn literals<'a>(line: &'a str, name: &'a str) -> impl Iterator<Item = f32> + 'a {
        line.match_indices(name).filter_map(move |(at, _)| {
            let rest = &line[at + name.len()..];
            rest[..rest.find(')')?].parse().ok()
        })
    }

    /// Every size in Settings is one of the shared steps. If this fails, use
    /// the nearest step, or add a new one to docs/DESIGN.md first.
    #[test]
    fn settings_has_no_one_off_sizes() {
        // These draw a picture of another surface at a reduced size, or are
        // tests themselves.
        const PICTURES: [&str; 5] = [
            "notch_preview.rs",
            "effect_preview.rs",
            "feature_preview.rs",
            "font_setup.rs",
            "settings_tests.rs",
        ];
        const GAPS: &[f32] = &[2., 4., 8., 12., 16., 24.];
        // Up to 4 is a bar or a swatch, whose ends are simply round.
        const CORNERS: &[f32] = &[1., 2., 2.5, 4., CHIP, CONTROL, CARD, PANEL];
        const TEXT: &[f32] = &[SMALL, 12., BODY, 14., 16., TITLE, NUMBER];
        const CALLS: [(&str, &[f32]); 7] = [
            ("add_space(", GAPS),
            ("Rounding::same(", CORNERS),
            (".rounding(", CORNERS),
            ("medium(", TEXT),
            ("semibold(", TEXT),
            ("proportional(", TEXT),
            ("monospace(", TEXT),
        ];
        let mut odd = Vec::new();
        let mut seen = 0;
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/src/gui");
        for file in std::fs::read_dir(dir).unwrap() {
            let path = file.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if !name.ends_with(".rs") || PICTURES.contains(&name.as_str()) {
                continue;
            }
            for (i, line) in std::fs::read_to_string(&path).unwrap().lines().enumerate() {
                for (call, steps) in CALLS {
                    for value in literals(line, call) {
                        seen += 1;
                        if !steps.contains(&value) {
                            odd.push(format!("{name}:{} {call}{value})", i + 1));
                        }
                    }
                }
            }
        }
        assert!(seen > 100, "the check found almost nothing to look at");
        assert!(odd.is_empty(), "sizes outside the shared steps: {odd:#?}");
    }
}
