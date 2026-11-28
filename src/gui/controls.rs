//! The two pick-one controls the settings window uses.
//!
//! Tabs switch what is shown (a group of a long page, a preview mode); a
//! dropdown sets a value. Keeping to these two, drawn from the same type
//! scale, is what makes every choice in the window look like every other.

use eframe::egui::{self, Align2, Rangef, Rect, RichText, Rounding, Sense, Stroke, Vec2};

use super::theme;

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
        ui.spacing_mut().item_spacing.x = 22.0;
        for (index, label) in labels.iter().enumerate() {
            let width = ui
                .painter()
                .layout_no_wrap((*label).to_owned(), font.clone(), theme::text_primary())
                .size()
                .x;
            let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::click());
            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
            let ctx = ui.ctx();
            let lit = ctx.animate_bool_with_time(id.with(("lit", index)), index == picked, 0.14);
            let hover =
                ctx.animate_bool_with_time(id.with(("hover", index)), response.hovered(), 0.1);
            let tone = super::lerp_color(
                theme::text_secondary(),
                theme::text_primary(),
                lit.max(hover),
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
        let left = ctx.animate_value_with_time(id.with("bar_left"), target.left(), 0.2);
        let width = ctx.animate_value_with_time(id.with("bar_width"), target.width(), 0.2);
        ui.painter().rect_filled(
            Rect::from_min_max(egui::pos2(left, base - 2.0), egui::pos2(left + width, base)),
            Rounding::same(1.0),
            theme::accent(),
        );
    }
    ui.add_space(4.0);
    clicked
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
        egui::ComboBox::from_id_salt(id)
            .selected_text(RichText::new(shown).size(theme::SIZE_LABEL))
            .width(DROPDOWN_WIDTH)
            .show_ui(ui, |ui| {
                for (value, label) in options {
                    let on = *value == current;
                    // The picked row sits on the accent, so its type follows
                    // the accent's own contrast colour.
                    let text = RichText::new(*label).size(theme::SIZE_LABEL).color(if on {
                        theme::on_accent()
                    } else {
                        theme::text_primary()
                    });
                    if ui.selectable_label(on, text).clicked() && !on {
                        picked = Some(*value);
                    }
                }
            });
    });
    picked
}

/// Wide enough for the longest option name in the window.
pub const DROPDOWN_WIDTH: f32 = 220.0;

/// One option inside a dropdown, drawn the same way in every dropdown: the
/// picked one sits on the accent with the accent's own contrast colour.
/// Sets `value` to `option` when clicked, like egui's `selectable_value`.
pub fn pick<T: PartialEq>(
    ui: &mut egui::Ui,
    value: &mut T,
    option: T,
    label: impl Into<String>,
) -> egui::Response {
    let on = *value == option;
    let text = RichText::new(label.into())
        .size(theme::SIZE_LABEL)
        .color(if on {
            theme::on_accent()
        } else {
            theme::text_primary()
        });
    let mut response = ui.selectable_label(on, text);
    if response.clicked() && !on {
        *value = option;
        response.mark_changed();
    }
    response
}
