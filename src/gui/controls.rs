//! The settings window's component set.
//!
//! Every control in the window comes from here or from egui's stock widgets
//! styled by [`theme::apply_style`]. They share one height, one corner radius,
//! one type scale and one way of answering the pointer, which is what makes a
//! button on one page look like a button on every other.
//!
//! - [`Btn`]: buttons, in four kinds (secondary, primary, ghost, danger).
//! - [`check`]: a checkbox, for picking several things from a set.
//! - [`combo`] / [`choice`] / [`pick`]: dropdowns.
//! - [`field`] / [`area`]: single- and multi-line text inputs.
//! - [`Slider`]: a thin rail, a round knob and a value box.
//! - [`tabs`]: text tabs with a gliding underline.
//!
//! On/off settings use the switch in `ToggleExt` (in `gui/mod.rs`).

use std::ops::RangeInclusive;

use eframe::egui::{
    self, emath::Numeric, Align2, Color32, Margin, Rangef, Rect, RichText, Rounding, Sense, Stroke,
    Vec2, WidgetText,
};

use super::theme;

/// Height of every button, field and dropdown.
pub const CONTROL_HEIGHT: f32 = 30.0;
/// Corner radius of every control.
pub const CONTROL_RADIUS: f32 = 8.0;
/// Inner padding of a text input. With the label size this lands the field
/// on [`CONTROL_HEIGHT`].
pub const FIELD_MARGIN: Margin = Margin {
    left: 10.0,
    right: 10.0,
    top: 7.0,
    bottom: 7.0,
};
/// How far a pressed control shrinks. Small enough to read as give, not as
/// movement.
const PRESS_SCALE: f32 = 0.97;

// -- buttons -------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Secondary,
    Primary,
    Ghost,
    Danger,
}

/// A button. Secondary by default; `.primary()` for the one main action in a
/// group, `.ghost()` for quiet inline actions, `.danger()` for destructive ones.
/// Shrinks slightly while pressed.
pub struct Btn {
    text: WidgetText,
    kind: Kind,
    selected: bool,
    min_size: Vec2,
    small: bool,
}

impl Btn {
    pub fn new(text: impl Into<WidgetText>) -> Self {
        Btn {
            text: text.into(),
            kind: Kind::Secondary,
            selected: false,
            min_size: Vec2::ZERO,
            small: false,
        }
    }
    pub fn primary(mut self) -> Self {
        self.kind = Kind::Primary;
        self
    }
    pub fn ghost(mut self) -> Self {
        self.kind = Kind::Ghost;
        self
    }
    pub fn danger(mut self) -> Self {
        self.kind = Kind::Danger;
        self
    }
    /// Drawn as the picked one of a set: the accent wash and an accent edge.
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }
    pub fn min_size(mut self, size: Vec2) -> Self {
        self.min_size = size;
        self
    }
    /// A shorter button for actions inside a row (Copy, Clear, Reset).
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }
}

impl egui::Widget for Btn {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let (height, pad, size) = if self.small {
            (26.0, 10.0, theme::SIZE_HELP)
        } else {
            (CONTROL_HEIGHT, 14.0, theme::SIZE_LABEL)
        };
        let galley = self.text.into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            theme::medium(size),
        );
        let desired = Vec2::new(galley.size().x + 2.0 * pad, height).max(self.min_size);
        let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), galley.text())
        });
        if ui.is_rect_visible(rect) {
            let ctx = ui.ctx();
            let enabled = ui.is_enabled();
            let hover = ctx.animate_bool_with_time(
                response.id.with("hover"),
                enabled && response.hovered(),
                0.12,
            );
            let press = ctx.animate_bool_with_time(
                response.id.with("press"),
                enabled && response.is_pointer_button_down_on(),
                0.08,
            );
            let accent = theme::accent();
            let (rest, lit, stroke, text) = match (self.kind, self.selected) {
                (_, true) => (
                    theme::accent_wash(),
                    theme::accent_wash(),
                    accent.gamma_multiply(0.7),
                    theme::text_primary(),
                ),
                (Kind::Primary, _) => (
                    accent,
                    lerp(accent, Color32::WHITE, 0.12),
                    Color32::TRANSPARENT,
                    theme::on_accent(),
                ),
                (Kind::Secondary, _) => (
                    theme::surface(),
                    theme::surface_hover(),
                    theme::outline(),
                    theme::text_primary(),
                ),
                (Kind::Ghost, _) => (
                    Color32::TRANSPARENT,
                    theme::surface(),
                    Color32::TRANSPARENT,
                    theme::text_secondary(),
                ),
                (Kind::Danger, _) => (
                    theme::surface(),
                    Color32::from_rgba_unmultiplied(239, 68, 68, 40),
                    theme::outline(),
                    DANGER,
                ),
            };
            let shape = Rect::from_center_size(
                rect.center(),
                rect.size() * egui::lerp(1.0..=PRESS_SCALE, press),
            );
            ui.painter().rect(
                shape,
                Rounding::same(CONTROL_RADIUS),
                lerp(rest, lit, hover),
                Stroke::new(1.0, stroke),
            );
            let text = if self.kind == Kind::Ghost {
                lerp(text, theme::text_primary(), hover)
            } else {
                text
            };
            let pos = shape.center() - galley.size() * 0.5;
            ui.painter().galley(pos, galley, text);
        }
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}

/// A secondary button: the default for any action.
pub fn button(ui: &mut egui::Ui, text: impl Into<WidgetText>) -> egui::Response {
    ui.add(Btn::new(text))
}

/// A short secondary button, for actions inside a row.
pub fn small_button(ui: &mut egui::Ui, text: impl Into<WidgetText>) -> egui::Response {
    ui.add(Btn::new(text).small())
}

/// The red used for destructive actions and errors.
pub const DANGER: Color32 = Color32::from_rgb(248, 113, 113);

// -- checkbox ------------------------------------------------------------

/// A checkbox: for picking any number of things from a set (edges, styles,
/// items). A single on/off setting uses the switch instead.
pub fn check(ui: &mut egui::Ui, on: &mut bool, label: impl Into<WidgetText>) -> egui::Response {
    let label: WidgetText = label.into();
    let galley = (!label.is_empty()).then(|| {
        label.into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            theme::medium(theme::SIZE_LABEL),
        )
    });
    let box_size = 18.0;
    let text_width = galley.as_ref().map_or(0.0, |g| g.size().x + 8.0);
    let (rect, mut response) =
        ui.allocate_exact_size(Vec2::new(box_size + text_width, 24.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *on, "")
    });
    if ui.is_rect_visible(rect) {
        let ctx = ui.ctx();
        let t = ctx.animate_bool_with_time(response.id, *on, 0.12);
        let hover = ctx.animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.1);
        let press = ctx.animate_bool_with_time(
            response.id.with("press"),
            response.is_pointer_button_down_on(),
            0.08,
        );
        let square = Rect::from_center_size(
            egui::pos2(rect.left() + box_size * 0.5, rect.center().y),
            Vec2::splat(box_size * egui::lerp(1.0..=0.92, press)),
        );
        let off_fill = lerp(theme::field(), theme::surface_hover(), hover);
        let off_edge = lerp(theme::outline_strong(), theme::text_tertiary(), hover);
        ui.painter().rect(
            square,
            Rounding::same(5.0),
            lerp(off_fill, theme::accent(), t),
            Stroke::new(1.0, lerp(off_edge, theme::accent(), t)),
        );
        if t > 0.0 {
            // The tick draws itself in, short stroke first.
            let c = square.center();
            let s = square.width() / 18.0;
            let a = c + Vec2::new(-4.0, 0.2) * s;
            let b = c + Vec2::new(-1.2, 3.0) * s;
            let d = c + Vec2::new(4.2, -2.8) * s;
            let stroke = Stroke::new(1.8, theme::on_accent());
            let first = (t / 0.4).min(1.0);
            ui.painter().line_segment([a, a + (b - a) * first], stroke);
            if t > 0.4 {
                let second = (t - 0.4) / 0.6;
                ui.painter().line_segment([b, b + (d - b) * second], stroke);
            }
        }
        if let Some(galley) = galley {
            let pos = egui::pos2(
                square.right() + 8.0,
                rect.center().y - galley.size().y * 0.5,
            );
            ui.painter().galley(pos, galley, theme::text_primary());
        }
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

// -- text inputs ---------------------------------------------------------

/// A single-line text input at the shared control height.
pub fn field(text: &mut dyn egui::TextBuffer) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(text)
        .margin(FIELD_MARGIN)
        .font(theme::medium(theme::SIZE_LABEL))
}

/// A multi-line text input, padded like [`field`].
pub fn area(text: &mut dyn egui::TextBuffer) -> egui::TextEdit<'_> {
    egui::TextEdit::multiline(text)
        .margin(FIELD_MARGIN)
        .font(theme::medium(theme::SIZE_LABEL))
}

// -- dropdowns -----------------------------------------------------------

/// egui's dropdown with the window's chevron in place of its triangle.
pub fn combo(id: impl std::hash::Hash) -> egui::ComboBox {
    egui::ComboBox::from_id_salt(id).icon(paint_combo_chevron)
}

fn paint_combo_chevron(
    ui: &egui::Ui,
    rect: Rect,
    _visuals: &egui::style::WidgetVisuals,
    open: bool,
    _above_or_below: egui::AboveOrBelow,
) {
    let c = rect.center();
    let (w, h) = (4.0, 2.2);
    let flip = if open { -1.0 } else { 1.0 };
    let points = [
        c + Vec2::new(-w, -h * flip),
        c + Vec2::new(0.0, h * flip),
        c + Vec2::new(w, -h * flip),
    ];
    let stroke = Stroke::new(1.5, theme::text_secondary());
    ui.painter().line_segment([points[0], points[1]], stroke);
    ui.painter().line_segment([points[1], points[2]], stroke);
}

/// A pick-one setting as a dropdown. Each option is a value and its name; a
/// current value missing from the list shows as "Custom". Returns the value
/// picked this frame, if it is a different one.
pub fn choice<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash,
    current: T,
    options: &[(T, &str)],
) -> Option<T> {
    let shown = options
        .iter()
        .find(|(value, _)| *value == current)
        .map_or("Custom", |(_, label)| *label);
    let mut picked = None;
    ui.scope(|ui| {
        combo(id)
            .selected_text(RichText::new(shown).font(theme::medium(theme::SIZE_LABEL)))
            .width(DROPDOWN_WIDTH)
            .show_ui(ui, |ui| {
                let mut value = current;
                for (option, label) in options {
                    if pick(ui, &mut value, *option, *label).changed() {
                        picked = Some(*option);
                    }
                }
            });
    });
    picked
}

/// Wide enough for the longest option name in the window.
pub const DROPDOWN_WIDTH: f32 = 220.0;

/// One option inside a dropdown, drawn the same way in every dropdown: the
/// picked one on the accent wash with a tick at its right. Sets `value` to
/// `option` when clicked, like egui's `selectable_value`.
pub fn pick<T: PartialEq>(
    ui: &mut egui::Ui,
    value: &mut T,
    option: T,
    label: impl Into<String>,
) -> egui::Response {
    let on = *value == option;
    let text = RichText::new(label.into())
        .font(theme::medium(theme::SIZE_LABEL))
        .color(theme::text_primary());
    let mut response = ui.selectable_label(on, text);
    if on {
        let r = response.rect;
        let c = egui::pos2(r.right() - 12.0, r.center().y);
        let stroke = Stroke::new(1.6, theme::accent());
        ui.painter()
            .line_segment([c + Vec2::new(-4.0, 0.0), c + Vec2::new(-1.3, 2.8)], stroke);
        ui.painter()
            .line_segment([c + Vec2::new(-1.3, 2.8), c + Vec2::new(4.0, -3.0)], stroke);
    }
    if response.clicked() && !on {
        *value = option;
        response.mark_changed();
    }
    response
}

// -- slider --------------------------------------------------------------

type Formatter<'a> = Box<dyn 'a + Fn(f64, RangeInclusive<usize>) -> String>;
type Parser<'a> = Box<dyn 'a + Fn(&str) -> Option<f64>>;

/// A slider: a thin rail that fills with the accent up to a round white knob,
/// and an editable value box after it. Built like egui's `Slider`, with the
/// builder methods the window uses.
pub struct Slider<'a, Num: Numeric> {
    value: &'a mut Num,
    range: RangeInclusive<Num>,
    suffix: String,
    step: f64,
    decimals: Option<usize>,
    logarithmic: bool,
    formatter: Option<Formatter<'a>>,
    parser: Option<Parser<'a>>,
}

impl<'a, Num: Numeric> Slider<'a, Num> {
    pub fn new(value: &'a mut Num, range: RangeInclusive<Num>) -> Self {
        Slider {
            value,
            range,
            suffix: String::new(),
            step: 0.0,
            decimals: None,
            logarithmic: false,
            formatter: None,
            parser: None,
        }
    }
    pub fn suffix(mut self, suffix: impl ToString) -> Self {
        self.suffix = suffix.to_string();
        self
    }
    pub fn step_by(mut self, step: f64) -> Self {
        self.step = step;
        self
    }
    pub fn fixed_decimals(mut self, decimals: usize) -> Self {
        self.decimals = Some(decimals);
        self
    }
    pub fn logarithmic(mut self, logarithmic: bool) -> Self {
        self.logarithmic = logarithmic;
        self
    }
    pub fn custom_formatter(
        mut self,
        formatter: impl 'a + Fn(f64, RangeInclusive<usize>) -> String,
    ) -> Self {
        self.formatter = Some(Box::new(formatter));
        self
    }
    pub fn custom_parser(mut self, parser: impl 'a + Fn(&str) -> Option<f64>) -> Self {
        self.parser = Some(Box::new(parser));
        self
    }

    fn log_scale(&self, min: f64) -> bool {
        self.logarithmic && min > 0.0
    }

    fn normalize(&self, v: f64, min: f64, max: f64) -> f32 {
        if max <= min {
            return 0.0;
        }
        let t = if self.log_scale(min) {
            (v.max(min).ln() - min.ln()) / (max.ln() - min.ln())
        } else {
            (v - min) / (max - min)
        };
        t.clamp(0.0, 1.0) as f32
    }

    fn denormalize(&self, t: f32, min: f64, max: f64) -> f64 {
        let t = t.clamp(0.0, 1.0) as f64;
        if self.log_scale(min) {
            (min.ln() + t * (max.ln() - min.ln())).exp()
        } else {
            min + t * (max - min)
        }
    }

    fn settle(&self, v: f64, min: f64, max: f64) -> f64 {
        let mut v = v;
        if self.step > 0.0 {
            v = (v / self.step).round() * self.step;
        }
        if Num::INTEGRAL {
            v = v.round();
        }
        v.clamp(min, max)
    }
}

impl<Num: Numeric> egui::Widget for Slider<'_, Num> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let min = self.range.start().to_f64();
        let max = self.range.end().to_f64();
        let before = self.value.to_f64();
        let mut v = before;

        let inner = ui.horizontal(|ui| {
            let width = ui.spacing().slider_width.max(60.0);
            let (rect, track) =
                ui.allocate_exact_size(Vec2::new(width, 22.0), Sense::click_and_drag());
            let knob = 7.0;
            let span = rect.x_range().shrink(knob);

            if let Some(p) = track.interact_pointer_pos() {
                let t = (p.x - span.min) / span.span().max(1.0);
                v = self.settle(self.denormalize(t, min, max), min, max);
            }
            if track.has_focus() {
                let nudge = if self.step > 0.0 {
                    self.step
                } else if Num::INTEGRAL {
                    1.0
                } else {
                    (max - min) / 100.0
                };
                let (left, right) = ui.input(|i| {
                    (
                        i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::ArrowDown),
                        i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::ArrowUp),
                    )
                });
                if left {
                    v = self.settle(v - nudge, min, max);
                }
                if right {
                    v = self.settle(v + nudge, min, max);
                }
            }

            if ui.is_rect_visible(rect) {
                let ctx = ui.ctx();
                let enabled = ui.is_enabled();
                let hot = ctx.animate_bool_with_time(
                    track.id.with("hot"),
                    enabled && (track.hovered() || track.dragged()),
                    0.12,
                );
                let x = egui::lerp(span, self.normalize(v, min, max));
                let y = rect.center().y;
                let rail = Rect::from_min_max(
                    egui::pos2(rect.left(), y - 2.0),
                    egui::pos2(rect.right(), y + 2.0),
                );
                let painter = ui.painter();
                painter.rect_filled(rail, Rounding::same(2.0), theme::rail());
                painter.rect_filled(
                    Rect::from_min_max(rail.min, egui::pos2(x, rail.max.y)),
                    Rounding::same(2.0),
                    theme::accent(),
                );
                let center = egui::pos2(x, y);
                // A soft shadow lifts the knob off the rail.
                painter.circle_filled(
                    center + Vec2::new(0.0, 1.0),
                    knob + 1.5,
                    Color32::from_black_alpha(70),
                );
                painter.circle_filled(center, knob + hot * 1.0, Color32::WHITE);
                if track.has_focus() {
                    painter.circle_stroke(
                        center,
                        knob + 4.0,
                        Stroke::new(2.0, theme::accent().gamma_multiply(0.5)),
                    );
                }
            }
            let track = track.on_hover_cursor(egui::CursorIcon::PointingHand);

            // The value box: type a value, or drag it.
            let speed = if self.log_scale(min) {
                (v.abs() * 0.01).max(0.01)
            } else {
                (max - min) / width as f64
            };
            let mut drag = egui::DragValue::new(&mut v)
                .range(min..=max)
                .speed(speed)
                .suffix(self.suffix.as_str());
            if let Some(d) = self.decimals {
                drag = drag.fixed_decimals(d);
            } else if Num::INTEGRAL {
                drag = drag.max_decimals(0);
            }
            if let Some(f) = &self.formatter {
                drag = drag.custom_formatter(f);
            }
            if let Some(p) = &self.parser {
                drag = drag.custom_parser(|s| p(s));
            }
            let size = Vec2::new(ui.spacing().interact_size.x, 26.0);
            let boxed = ui.add_sized(size, drag);
            track | boxed
        });

        let mut response = inner.inner;
        if v != before {
            let v = self.settle(v, min, max);
            *self.value = Num::from_f64(v);
            response.mark_changed();
        } else {
            response.changed = false;
        }
        response
    }
}

// -- tabs ----------------------------------------------------------------

/// A row of text tabs over a hairline, with an accent underline that glides
/// to the picked tab. Returns the index clicked this frame, if it is a
/// different one.
pub fn tabs(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash,
    labels: &[&str],
    picked: usize,
) -> Option<usize> {
    let id = egui::Id::new(id);
    let font = theme::medium(theme::SIZE_LABEL);
    let mut clicked = None;
    let mut cells: Vec<Rect> = Vec::with_capacity(labels.len());

    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (index, label) in labels.iter().enumerate() {
            let width = ui
                .painter()
                .layout_no_wrap((*label).to_owned(), font.clone(), theme::text_primary())
                .size()
                .x
                + 20.0;
            let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 36.0), Sense::click());
            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
            let ctx = ui.ctx();
            let lit = ctx.animate_bool_with_time(id.with(("lit", index)), index == picked, 0.14);
            let hover =
                ctx.animate_bool_with_time(id.with(("hover", index)), response.hovered(), 0.1);
            // A faint pill under the pointer, inside the tab's own cell.
            if hover > 0.0 {
                ui.painter().rect_filled(
                    Rect::from_center_size(
                        rect.center() - Vec2::new(0.0, 2.0),
                        Vec2::new(width, 28.0),
                    ),
                    Rounding::same(6.0),
                    theme::surface().gamma_multiply(hover * (1.0 - lit)),
                );
            }
            let tone = lerp(
                theme::text_tertiary(),
                theme::text_primary(),
                lit.max(hover * 0.7),
            );
            ui.painter().text(
                rect.center() - Vec2::new(0.0, 2.0),
                Align2::CENTER_CENTER,
                *label,
                font.clone(),
                tone,
            );
            if response.clicked() && index != picked {
                clicked = Some(index);
            }
            cells.push(rect);
        }
    });

    let base = row.response.rect.bottom();
    ui.painter().hline(
        Rangef::new(row.response.rect.left(), ui.max_rect().right()),
        base - 0.5,
        Stroke::new(1.0, theme::divider()),
    );
    if let Some(target) = cells.get(clicked.unwrap_or(picked)) {
        let ctx = ui.ctx();
        let inset = 10.0;
        let left = ctx.animate_value_with_time(id.with("bar_left"), target.left() + inset, 0.2);
        let width =
            ctx.animate_value_with_time(id.with("bar_width"), target.width() - 2.0 * inset, 0.2);
        ui.painter().rect_filled(
            Rect::from_min_max(egui::pos2(left, base - 2.0), egui::pos2(left + width, base)),
            Rounding::same(1.0),
            theme::accent(),
        );
    }
    ui.add_space(4.0);
    clicked
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    super::lerp_color(a, b, t)
}
