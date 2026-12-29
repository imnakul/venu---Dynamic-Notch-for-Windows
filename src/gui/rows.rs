//! Row and field helpers every page builds on.

use super::*;

impl SettingsApp {
    pub(super) fn section_title(ui: &mut egui::Ui, title: &str) {
        Self::group_title(ui, title, None);
    }

    /// A heading with an optional line of help, both above the group's rows.
    fn group_title(ui: &mut egui::Ui, title: &str, help: Option<&str>) {
        if HEADING.with(|h| h.get().eq_ignore_ascii_case(title)) {
            return;
        }
        // In a card, a title starts a new group: it ends the card above
        // and sits between the two. New View's flat groups take the bold
        // heading Appearance uses.
        let flat = Self::in_flat_card();
        let draw = |ui: &mut egui::Ui| {
            if flat {
                ui.label(
                    RichText::new(title)
                        .font(theme::semibold(theme::SIZE_HEADING))
                        .color(theme::text_primary()),
                );
                if let Some(help) = help {
                    ui.label(
                        RichText::new(help)
                            .font(theme::help_font())
                            .color(theme::text_secondary()),
                    );
                }
                return;
            }
            ui.add_space(4.0);
            ui.label(
                RichText::new(title)
                    .font(theme::semibold(theme::SIZE_HELP))
                    .color(theme::text_tertiary()),
            );
            ui.add_space(2.0);
        };
        Self::card_break(ui, draw);
    }

    pub(super) fn divider(ui: &mut egui::Ui) {
        // In a card, a divider splits it into two cards instead.
        if Self::card_break(ui, |_| {}) {
            return;
        }
        ui.add_space(8.0);
        let width = ui.available_width();
        let (line, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), Sense::hover());
        ui.painter().hline(
            line.x_range(),
            line.center().y,
            Stroke::new(1.0, theme::divider()),
        );
        ui.add_space(16.0);
    }

    pub(super) fn row_stacked(
        ui: &mut egui::Ui,
        label: &str,
        help: Option<&str>,
        add_contents: impl FnOnce(&mut egui::Ui),
    ) {
        Self::row_begin(ui);
        ui.label(
            RichText::new(label)
                .font(theme::setting_label())
                .color(theme::text_primary()),
        );
        if let Some(h) = help {
            ui.add_space(2.0);
            ui.label(
                RichText::new(h)
                    .font(theme::help_font())
                    .color(theme::text_secondary()),
            );
        }
        ui.add_space(8.0);
        ui.scope(|ui| {
            // A slider under a heading runs the full width of the column, so
            // the sliders on a page share both their edges.
            ui.spacing_mut().interact_size.x = SLIDER_VALUE_BOX;
            let full = (ui.available_width() - SLIDER_VALUE_WIDTH).max(160.0);
            ui.spacing_mut().slider_width = full;
            add_contents(ui);
        });
        Self::row_end(ui, 18.0);
    }

    /// Several settings under one name. New View gives the group the heading
    /// every group has, then a full row to each setting; Old View keeps them
    /// together under one label.
    pub(super) fn row_group(
        ui: &mut egui::Ui,
        label: &str,
        help: Option<&str>,
        add_contents: impl FnOnce(&mut egui::Ui),
    ) {
        if !NEW_VIEW.with(|v| v.get()) {
            Self::row_stacked(ui, label, help, add_contents);
            return;
        }
        Self::group_title(ui, label, help);
        add_contents(ui);
    }

    /// A section's heading and its line of help. New View keeps them together
    /// above the rows; Old View puts the help first in the card.
    pub(super) fn section_help(ui: &mut egui::Ui, title: &str, help: &str) {
        if Self::in_flat_card() {
            Self::group_title(ui, title, Some(help));
            return;
        }
        Self::section_title(ui, title);
        ui.label(
            RichText::new(help)
                .font(theme::help_font())
                .color(theme::text_secondary()),
        );
        ui.add_space(12.0);
    }

    /// A button that acts on the rows above it, such as a reset: at the
    /// right like every control in New View, under the sliders in Old View.
    pub(super) fn row_action(ui: &mut egui::Ui, text: &str) -> bool {
        if NEW_VIEW.with(|v| v.get()) {
            Self::row_begin(ui);
            let clicked = ui
                .horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        controls::small_button(ui, text).clicked()
                    })
                    .inner
                })
                .inner;
            Self::row_end(ui, theme::GAP_M);
            return clicked;
        }
        ui.horizontal(|ui| {
            ui.add_space(SLIDER_LABEL_WIDTH);
            controls::small_button(ui, text).clicked()
        })
        .inner
    }

    /// One slider on its label's line in New View: the label and help at the
    /// left, the track and its value box at the right, like a dropdown row.
    /// Old View, or a column too narrow for both, gets [`Self::row_stacked`].
    pub(super) fn row_slider(
        ui: &mut egui::Ui,
        label: &str,
        help: Option<&str>,
        add_contents: impl FnOnce(&mut egui::Ui),
    ) {
        let control = INLINE_TRACK + SLIDER_VALUE_WIDTH;
        let roomy = ui.available_width() >= control + 24.0 + INLINE_TEXT_MIN;
        if !NEW_VIEW.with(|v| v.get()) || !roomy {
            Self::row_stacked(ui, label, help, add_contents);
            return;
        }
        Self::setting_row(ui, label, help, control, 16.0, |ui| {
            // The row runs right to left; a left-to-right box keeps the value
            // box after the track.
            ui.allocate_ui_with_layout(
                Vec2::new(control, ui.spacing().interact_size.y),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.spacing_mut().interact_size.x = SLIDER_VALUE_BOX;
                    ui.spacing_mut().slider_width = INLINE_TRACK;
                    add_contents(ui);
                },
            );
        });
    }

    /// A round swatch for the accent chooser, ringed when it is the one in use.
    pub(super) fn accent_dot(ui: &mut egui::Ui, rgba: [f32; 4], picked: bool) -> egui::Response {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(ACCENT_DOT), Sense::click());
        let color = Color32::from_rgb(
            (rgba[0] * 255.0).round() as u8,
            (rgba[1] * 255.0).round() as u8,
            (rgba[2] * 255.0).round() as u8,
        );
        let ring = ui
            .ctx()
            .animate_bool_with_time(response.id.with("ring"), picked, 0.16);
        let hover =
            ui.ctx()
                .animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.1);
        let center = rect.center();
        // The swatch shrinks inside its ring when picked, so the ring reads as
        // a setting rather than an outline.
        ui.painter()
            .circle_filled(center, 10.0 - 2.5 * ring + hover * 1.0, color);
        if ring > 0.01 {
            ui.painter().circle_stroke(
                center,
                12.0,
                Stroke::new(1.6, Color32::WHITE.gamma_multiply(ring)),
            );
        }
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    }

    /// One labelled slider on its own line: a short label in a fixed column,
    /// then the slider filling the rest. Returns whether the value changed.
    pub(super) fn slider_line(
        ui: &mut egui::Ui,
        label: &str,
        slider: controls::Slider<'_, impl egui::emath::Numeric>,
    ) -> bool {
        if NEW_VIEW.with(|v| v.get()) {
            let mut changed = false;
            Self::row_slider(ui, label, None, |ui| changed = ui.add(slider).changed());
            return changed;
        }
        Self::row_begin(ui);
        let changed = ui
            .horizontal(|ui| {
                // The label column lines sliders up; a label too long for it
                // widens its own line rather than running under the slider.
                let galley = ui.painter().layout_no_wrap(
                    label.to_owned(),
                    egui::FontId::proportional(12.0),
                    theme::text_secondary(),
                );
                let width = SLIDER_LABEL_WIDTH.max(galley.size().x + 12.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::hover());
                ui.painter().galley(
                    rect.left_center() - Vec2::new(0.0, galley.size().y / 2.0),
                    galley,
                    theme::text_secondary(),
                );
                ui.spacing_mut().interact_size.x = SLIDER_VALUE_BOX;
                let full = (ui.available_width() - SLIDER_VALUE_WIDTH).max(120.0);
                ui.spacing_mut().slider_width = full;
                ui.add(slider).changed()
            })
            .inner;
        Self::row_end(ui, 0.0);
        changed
    }

    /// A label, with optional help under it, and its control on the same
    /// line at the right: for dropdowns, which are too narrow to deserve a
    /// line of their own.
    pub(super) fn row_select(
        ui: &mut egui::Ui,
        label: &str,
        help: Option<&str>,
        add_contents: impl FnOnce(&mut egui::Ui),
    ) {
        Self::setting_row(ui, label, help, controls::DROPDOWN_WIDTH, 16., add_contents);
    }

    /// Measure the entire label block before placing the control so even
    /// wrapped descriptions share a vertical center with their control.
    pub(super) fn setting_row(
        ui: &mut egui::Ui,
        label: &str,
        help: Option<&str>,
        control_width: f32,
        loose_gap: f32,
        add_contents: impl FnOnce(&mut egui::Ui),
    ) {
        Self::row_begin(ui);
        ui.horizontal(|ui| {
            let title = RichText::new(label)
                .font(theme::setting_label())
                .color(theme::text_primary());
            if let Some(help) = help {
                let text_width = (ui.available_width() - control_width - 24.).max(140.);
                ui.vertical(|ui| {
                    ui.set_width(text_width);
                    ui.spacing_mut().item_spacing.y = 4.;
                    ui.label(title);
                    ui.label(
                        RichText::new(help)
                            .font(theme::help_font())
                            .color(theme::text_secondary()),
                    );
                });
            } else {
                ui.label(title);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), add_contents);
        });
        Self::row_end(ui, loose_gap);
    }

    /// The accent swatches and the picker after them, beside the label, or
    /// on a line of their own under it when the column is too narrow for
    /// both. `add_contents` lays out right to left, as in [`Self::row_inline`].
    pub(super) fn swatch_row(
        ui: &mut egui::Ui,
        label: &str,
        add_contents: impl FnOnce(&mut egui::Ui),
    ) {
        // Dots and the picker, each followed by the row's 8 px gap, plus the
        // 4 px the callers leave before the picker.
        let run =
            ACCENT_PRESETS.len() as f32 * (ACCENT_DOT + 8.0) + 4.0 + color_picker::BUTTON_WIDTH;
        let label_width = ui.fonts(|f| {
            f.layout_no_wrap(label.to_owned(), theme::setting_label(), Color32::WHITE)
                .size()
                .x
        });
        if label_width + 24.0 + run <= ui.available_width() {
            Self::row_inline(ui, label, add_contents);
            return;
        }
        Self::row_begin(ui);
        ui.label(
            RichText::new(label)
                .font(theme::setting_label())
                .color(theme::text_primary()),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), add_contents);
        });
        Self::row_end(ui, 12.);
    }

    pub(super) fn row_inline(
        ui: &mut egui::Ui,
        label: &str,
        add_contents: impl FnOnce(&mut egui::Ui),
    ) {
        Self::setting_row(ui, label, None, 0., 12., add_contents);
    }

    /// A width/height pair of override fields, with the "auto" formatting and
    /// the inherit button they always come with.
    pub(super) fn size_pair(
        ui: &mut egui::Ui,
        width: &mut u32,
        height: &mut u32,
        max_w: u32,
        max_h: u32,
        changed: &mut bool,
    ) {
        *changed |= Self::slider_line(
            ui,
            "Width",
            controls::Slider::new(width, 0..=max_w).custom_formatter(|v, _| Self::size_text(v)),
        );
        *changed |= Self::slider_line(
            ui,
            "Height",
            controls::Slider::new(height, 0..=max_h).custom_formatter(|v, _| Self::size_text(v)),
        );
        if Self::row_action(ui, "Match notch") {
            *width = 0;
            *height = 0;
            *changed = true;
        }
    }

    pub(super) fn color_row(
        ui: &mut egui::Ui,
        label: &str,
        value: &mut [f32; 4],
        changed: &mut bool,
    ) {
        Self::row_inline(ui, label, |ui| {
            if color_picker::color_picker_button(ui, label, value).changed() {
                *changed = true;
            }
        });
    }

    pub(super) fn size_text(value: f64) -> String {
        if value <= 0.0 {
            "auto".to_string()
        } else {
            format!("{}", value.round() as i64)
        }
    }
}
