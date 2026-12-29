//! The settings window's palette.
//!
//! The window is glass: Windows blurs whatever is behind it (see
//! [`super::glass`]) and every surface here is a translucent tint laid over
//! that blur. One number — the user's glass strength — decides how much of
//! the desktop shows through, and the whole palette is derived from it.
//!
//! Every colour in the settings UI comes from here rather than from a constant
//! at the call site. The accessors are free functions reading a thread-local,
//! so a call site stays as short as a constant was.

use std::cell::Cell;

use eframe::egui::{self, Color32, Rounding, Shadow, Stroke};

/// Every tone the settings window is allowed to use.
///
/// Kept flat and `Copy` on purpose: it is read dozens of times per frame, so
/// an allocation anywhere in here would be a mistake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// The content area behind the pages.
    pub bg: Color32,
    /// The navigation rail. A shade deeper than `bg` so the two read as
    /// separate panes of the same glass.
    pub sidebar: Color32,
    /// Controls: fields, buttons, cards. A white film rather than a colour,
    /// so it stays glass whatever is behind it.
    pub surface: Color32,
    /// The same, under the cursor.
    pub surface_hover: Color32,
    /// The same, pressed.
    pub surface_active: Color32,
    /// The panel a group of settings sits on: fainter than a control, so
    /// the controls on it still read as controls.
    pub card: Color32,
    /// Hairlines between rows and round cards.
    pub divider: Color32,
    /// The edge of a control at rest.
    pub outline: Color32,
    /// A firmer edge, for controls that are only an outline (a checkbox).
    pub outline_strong: Color32,
    /// The recessed fill of a text input or value box.
    pub field: Color32,
    /// A slider's empty rail.
    pub rail: Color32,
    /// Popups and menus. Nearly opaque: a list floating over glass over a
    /// busy desktop is unreadable otherwise.
    pub popup: Color32,
    /// Body copy and control labels.
    pub text_primary: Color32,
    /// Supporting copy.
    pub text_secondary: Color32,
    /// Section headings and hints — the quietest legible tone.
    pub text_tertiary: Color32,
    /// The one saturated colour in the window.
    pub accent: Color32,
    /// A wash of the accent, for the selected navigation row and tab.
    pub accent_wash: Color32,
    /// Type that sits on top of a filled accent.
    pub on_accent: Color32,
}

impl Palette {
    /// The palette for a glass strength from 0 (clearest) to 1 (solid).
    ///
    /// `blurred` is false when Windows refused the blur. The desktop would
    /// then show through sharp, so the glass is made solid instead. `accent`
    /// is the user's colour, as straight RGBA.
    pub fn glass(strength: f32, blurred: bool, accent: [f32; 4]) -> Palette {
        let byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
        let rgb = [byte(accent[0]), byte(accent[1]), byte(accent[2])];
        // Dark type on a light accent, light type on a dark one.
        let luma = 0.2126 * accent[0] + 0.7152 * accent[1] + 0.0722 * accent[2];
        let s = if blurred {
            strength.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let tint = |rgb: [u8; 3], alpha: f32| {
            Color32::from_rgba_unmultiplied(rgb[0], rgb[1], rgb[2], (alpha * 255.0).round() as u8)
        };

        // Never thinner than this: below it a bright desktop behind the glass
        // washes out small type, whatever its colour.
        let bg = 0.48 + 0.50 * s;
        // A breath of the accent in the backgrounds: enough to make the
        // window feel like the user's, little enough that it never competes
        // with what is on it. A touch more on the rail than the page.
        let mix = |base: [u8; 3], amount: f32| -> [u8; 3] {
            let blend =
                |b: u8, a: u8| -> u8 { (b as f32 + (a as f32 - b as f32) * amount).round() as u8 };
            [
                blend(base[0], rgb[0]),
                blend(base[1], rgb[1]),
                blend(base[2], rgb[2]),
            ]
        };
        // Controls are nearly opaque: Windows composites this window's
        // translucent pixels so that a light, thin film is brightened many
        // times over, which made every see-through control look milky.
        let solid = |rgb: [u8; 3]| tint(mix(rgb, 0.06), 0.97);
        Palette {
            bg: tint(mix([16, 16, 22], 0.09), bg),
            sidebar: tint(mix([9, 9, 13], 0.12), (bg + 0.14).min(1.0)),
            surface: solid([36, 36, 43]),
            surface_hover: solid([44, 44, 52]),
            surface_active: solid([54, 54, 63]),
            // Cards stay glass, but a dark glass: dark tints are not brightened
            // the way light ones are, so the desktop and the accent still come
            // through without the milky cast.
            card: tint(mix([22, 22, 29], 0.10), 0.55),
            // A hairline is too thin to turn milky, and a solid one vanishes
            // against the glass card.
            divider: tint(mix([88, 88, 102], 0.08), 0.45),
            outline: solid([50, 50, 59]),
            outline_strong: solid([86, 86, 98]),
            field: solid([17, 17, 22]),
            rail: solid([58, 58, 68]),
            popup: tint([26, 26, 32], 0.98),
            text_primary: Color32::from_rgb(242, 242, 246),
            text_secondary: Color32::from_rgb(188, 188, 199),
            text_tertiary: Color32::from_rgb(140, 140, 154),
            accent: Color32::from_rgb(rgb[0], rgb[1], rgb[2]),
            accent_wash: solid(mix([25, 25, 31], 0.26)),
            on_accent: if luma > 0.55 {
                Color32::from_rgb(10, 10, 14)
            } else {
                Color32::WHITE
            },
        }
    }
}

impl Palette {
    /// An opaque Settings palette: `light` picks Light, otherwise Dark.
    /// Only the Settings window uses it; the notch keeps its own colours.
    pub fn opaque(light: bool, accent: [f32; 4]) -> Palette {
        let byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
        let hex = |v: u32| Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
        let rgb = [byte(accent[0]), byte(accent[1]), byte(accent[2])];
        let luma = 0.2126 * accent[0] + 0.7152 * accent[1] + 0.0722 * accent[2];
        let accent_color = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
        let (base, panel, raised, ink, secondary) = if light {
            (0xf7f8fb, 0xffffff, 0xe6e8ef, 0x1a1c26, 0x565967)
        } else {
            (0x18191f, 0x24252d, 0x303139, 0xf4f4f7, 0xacadb9)
        };
        let (base, panel, raised, ink, secondary) =
            (hex(base), hex(panel), hex(raised), hex(ink), hex(secondary));
        let blend = |a: Color32, b: Color32, t: f32| {
            let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
            Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
        };
        // A step further from the base than `raised`, in the same direction.
        let deeper = |t: f32| blend(raised, ink, t);
        Palette {
            bg: base,
            sidebar: blend(base, panel, if light { 0.0 } else { 0.5 }),
            surface: raised,
            surface_hover: deeper(0.06),
            surface_active: deeper(0.12),
            card: panel,
            divider: blend(raised, base, 0.2),
            outline: blend(raised, ink, 0.08),
            outline_strong: blend(raised, ink, 0.3),
            field: if light { panel } else { base },
            rail: deeper(0.12),
            popup: panel,
            text_primary: ink,
            text_secondary: secondary,
            text_tertiary: blend(secondary, base, 0.25),
            accent: accent_color,
            accent_wash: blend(panel, accent_color, 0.14),
            on_accent: if luma > 0.55 {
                Color32::from_rgb(10, 10, 14)
            } else {
                Color32::WHITE
            },
        }
    }
}

thread_local! {
    /// The palette the accessors below report. Set once per frame, before any
    /// of the UI is built. Thread-local because eframe only ever builds the UI
    /// on one thread, and this avoids a lock on something read this often.
    static CURRENT: Cell<Palette> = Cell::new(Palette::glass(0.6, true, [0.463, 0.580, 0.980, 1.0]));
}

/// Install the palette for this frame.
pub fn set(pal: Palette) {
    CURRENT.with(|c| c.set(pal));
}

/// Push the palette into egui's own style, so stock widgets — checkboxes,
/// sliders, combo boxes, scroll bars — are painted from it too.
///
/// Only called when the palette actually changes, which is while the glass
/// slider is being dragged and never otherwise.
pub fn apply_style(ctx: &egui::Context, pal: Palette) {
    let mut style = (*ctx.style()).clone();
    let v = &mut style.visuals;

    *v = egui::Visuals::dark();
    // Light Settings theme: egui picks its own fallbacks from this.
    v.dark_mode = pal.bg.r() < 128;
    // Dark ink means a light page: bake glyph edges with the linear curve,
    // or dark text gets heavy, smudged edges. The atlas rebuilds next frame.
    egui::epaint::image::set_light_text(pal.text_primary.r() < 128);
    v.window_fill = pal.popup;
    v.panel_fill = pal.bg;
    v.window_stroke = Stroke::new(1.0, pal.outline);
    v.window_rounding = Rounding::same(10.0);
    v.menu_rounding = Rounding::same(10.0);
    v.window_shadow = Shadow {
        offset: egui::vec2(0.0, 10.0),
        blur: 28.0,
        spread: 0.0,
        color: Color32::from_black_alpha(120),
    };
    v.popup_shadow = v.window_shadow;
    // Text inputs and value boxes sit sunk into the card.
    v.extreme_bg_color = pal.field;
    v.faint_bg_color = pal.surface;
    v.code_bg_color = pal.field;
    v.override_text_color = Some(pal.text_primary);
    v.hyperlink_color = pal.accent;
    // A wash, not the solid accent: it marks the picked row of a dropdown
    // and selected text, and solid would shout.
    v.selection.bg_fill = pal.accent_wash;
    // Also the focus ring of a text input.
    v.selection.stroke = Stroke::new(1.0, pal.accent);
    v.text_cursor.stroke = Stroke::new(2.0, pal.text_primary);
    v.slider_trailing_fill = true;
    v.striped = false;

    v.widgets.noninteractive.bg_fill = pal.surface;
    v.widgets.noninteractive.weak_bg_fill = pal.surface;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, pal.divider);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, pal.text_secondary);
    // Rest, hover, press and open share one fill ladder and one edge, so a
    // dropdown, a value box and a button answer the pointer alike.
    v.widgets.inactive.bg_fill = pal.rail;
    v.widgets.inactive.weak_bg_fill = pal.surface;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, pal.outline);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, pal.text_primary);
    v.widgets.hovered.bg_fill = pal.surface_active;
    v.widgets.hovered.weak_bg_fill = pal.surface_hover;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, pal.outline_strong);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, pal.text_primary);
    v.widgets.active.bg_fill = pal.accent;
    v.widgets.active.weak_bg_fill = pal.surface_active;
    v.widgets.active.bg_stroke = Stroke::new(1.0, pal.outline_strong);
    v.widgets.active.fg_stroke = Stroke::new(1.0, pal.text_primary);
    v.widgets.open.bg_fill = pal.surface_hover;
    v.widgets.open.weak_bg_fill = pal.surface_hover;
    v.widgets.open.bg_stroke = Stroke::new(1.0, pal.accent.gamma_multiply(0.7));
    v.widgets.open.fg_stroke = Stroke::new(1.0, pal.text_primary);

    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.rounding = Rounding::same(super::controls::CONTROL_RADIUS);
        w.expansion = 0.0;
    }

    // Unstyled labels and buttons use the same face and size as every
    // hand-set control label, so nothing drawn by egui itself stands out.
    use egui::TextStyle;
    style.text_styles.insert(TextStyle::Body, body_font());
    style.text_styles.insert(TextStyle::Button, medium(13.));
    style.text_styles.insert(TextStyle::Small, help_font());
    // Values in value boxes read as numbers in the window's face, not code.
    style.drag_value_text_style = TextStyle::Button;
    style.text_styles.insert(TextStyle::Monospace, medium(13.));
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    // With the label size these land buttons and dropdowns on the shared
    // control height.
    style.spacing.button_padding = egui::vec2(12.0, 7.0);
    style.spacing.interact_size.y = super::controls::CONTROL_HEIGHT;
    style.spacing.combo_width = super::controls::DROPDOWN_WIDTH;
    style.spacing.icon_width = 14.0;
    style.spacing.icon_spacing = 8.0;
    style.spacing.menu_margin = egui::Margin::same(6.0);

    ctx.set_style(style);
}

// -- accessors -----------------------------------------------------------
//
// One per token. They exist so a call site reads `theme::accent()` and not
// `theme::current().accent`, which at a hundred call sites is the difference
// between the colour layer being invisible and being in the way.

macro_rules! token {
    ($($name:ident),* $(,)?) => {
        $(
            #[inline]
            pub fn $name() -> Color32 {
                CURRENT.with(|c| c.get().$name)
            }
        )*
    };
}

token!(
    bg,
    sidebar,
    surface,
    surface_hover,
    surface_active,
    card,
    divider,
    outline,
    outline_strong,
    field,
    rail,
    popup,
    text_primary,
    text_secondary,
    text_tertiary,
    accent,
    accent_wash,
    on_accent,
);

/// True while the window is in a light theme (its background is light).
pub fn is_light() -> bool {
    bg().r() >= 128
}

// -- type ----------------------------------------------------------------
//
// One scale for the whole window. Weight comes from separate static font
// files: egui draws only a variable font's default instance, so the bundled
// variable Geist can only ever be Regular.

/// Small dark text on white reads heavier. Keep headings distinct, and
/// use the regular face for descriptions instead of shrinking medium text.
pub fn body_font() -> egui::FontId {
    if is_light() {
        egui::FontId::proportional(14.)
    } else {
        medium(SIZE_LABEL)
    }
}
pub fn help_font() -> egui::FontId {
    if is_light() {
        egui::FontId::proportional(13.)
    } else {
        medium(SIZE_HELP)
    }
}
pub fn setting_label() -> egui::FontId {
    if is_light() {
        egui::FontId::proportional(crate::design::HEADING)
    } else {
        medium(SIZE_LABEL)
    }
}

/// Geist Medium: control labels.
pub fn medium(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name(MEDIUM.into()))
}

/// Geist SemiBold: page, section and group headings.
pub fn semibold(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name(SEMIBOLD.into()))
}

pub const MEDIUM: &str = "GeistMedium";
pub const SEMIBOLD: &str = "GeistSemiBold";

/// The page title in the title bar.
pub const SIZE_TITLE: f32 = 23.0;
/// A section heading inside a page.
pub const SIZE_HEADING: f32 = 16.0;
/// Group subheads, control labels and control text.
pub const SIZE_LABEL: f32 = 14.0;
/// Help text under a label.
pub const SIZE_HELP: f32 = 12.0;

/// Gaps. Settings uses the same steps as the rest of Venu: see `design`.
pub const GAP_S: f32 = 8.0;
pub const GAP_M: f32 = 12.0;

/// Use the chosen accent only when the label remains legible on the selection.
pub fn accent_text() -> Color32 {
    let luminance = |color: Color32| {
        let [r, g, b, _] = color.to_array().map(|v| {
            let c = v as f32 / 255.;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        });
        r * 0.2126 + g * 0.7152 + b * 0.0722
    };
    let a = luminance(accent()) + 0.05;
    let b = luminance(accent_wash()) + 0.05;
    if a.max(b) / a.min(b) >= 4.5 {
        accent()
    } else {
        text_primary()
    }
}
