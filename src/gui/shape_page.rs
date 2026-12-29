//! The notch Shape section: preset tiles, fine sliders and the per-preset look.

use super::*;

/// One Fine-tune row: the height every one-line setting has.
const FINE_ROW: f32 = 44.;
const RESET_BUTTON: f32 = 28.;

impl SettingsApp {
    /// New View's shape tiles: the first six presets, and the rest behind
    /// "All shapes". The chosen one is always shown, even with the rest
    /// folded away. Returns the tile clicked and the tile under the pointer.
    pub(super) fn shape_tiles(
        ui: &mut egui::Ui,
        cfg: &AppConfig,
    ) -> (Option<ShapePreset>, Option<ShapePreset>) {
        let all_id = egui::Id::new("shape_tiles_all");
        let mut all: bool = ui.ctx().data(|d| d.get_temp(all_id)).unwrap_or(false);
        let current = cfg.notch.shape.preset;
        let extended = ShapePreset::PICKS.iter().skip(6).any(|p| *p == current);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Notch shape").font(theme::semibold(16.)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !extended
                    && ui
                        .add(
                            controls::Btn::new(if all { "Show fewer" } else { "All shapes" })
                                .small()
                                .ghost(),
                        )
                        .clicked()
                {
                    all = !all;
                    ui.ctx().data_mut(|d| d.insert_temp(all_id, all));
                }
            });
        });
        ui.add_space(4.);
        let tiles = shape_tile_list(all || extended, current);
        let mut picked = None;
        let mut hover = None;
        let gap = 10.0;
        let columns = if cfg.settings_window.view == SettingsView::Experimental
            && ui.available_width() < 700.
        {
            3.
        } else {
            6.
        };
        let width = (ui.available_width() - gap * (columns - 1.0)) / columns;
        for row in tiles.chunks(columns as usize) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for &preset in row {
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::new(width, 87.0), Sense::click());
                    // No tooltip: the card already shows its name.
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::RadioButton,
                            true,
                            preset == current,
                            preset.label(),
                        )
                    });
                    let selected = preset == current;
                    ui.painter().rect_filled(
                        rect,
                        10.,
                        if selected {
                            theme::accent_wash()
                        } else {
                            theme::card()
                        },
                    );
                    let art = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 64.0));
                    let mut look = cfg.notch.shape;
                    look.apply_preset(preset);
                    notch_preview::thumbnail(ui.painter(), art, selected, &look);
                    let highlighted = selected || response.hovered() || response.has_focus();
                    ui.painter().rect_stroke(
                        rect,
                        10.,
                        Stroke::new(
                            1.,
                            if highlighted {
                                theme::accent()
                            } else {
                                theme::outline()
                            },
                        ),
                    );
                    ui.painter().text(
                        egui::pos2(rect.center().x, rect.bottom() - 20.),
                        Align2::CENTER_CENTER,
                        preset.label(),
                        theme::medium(13.),
                        theme::text_primary(),
                    );
                    if selected {
                        let c = rect.right_top() + Vec2::new(-13., 13.);
                        ui.painter().circle_filled(c, 7., theme::accent());
                        ui.painter().add(egui::Shape::line(
                            vec![
                                c + Vec2::new(-3.5, 0.),
                                c + Vec2::new(-1., 2.5),
                                c + Vec2::new(3.5, -2.5),
                            ],
                            Stroke::new(1.6, theme::on_accent()),
                        ));
                    }
                    if response.hovered() {
                        hover = Some(preset);
                    }
                    if response.clicked() && !selected {
                        picked = Some(preset);
                    }
                }
            });
        }
        (picked, hover)
    }

    pub(super) fn fine_rule(ui: &egui::Ui) {
        let span = ui.max_rect().x_range();
        ui.painter().hline(
            span,
            ui.cursor().top() - ui.spacing().item_spacing.y * 0.5,
            Stroke::new(1., theme::divider()),
        );
    }
    pub(super) fn fine_row(
        ui: &mut egui::Ui,
        label: &str,
        help: &str,
        control: impl FnOnce(&mut egui::Ui) -> bool,
    ) -> bool {
        let result = ui
            .horizontal(|ui| {
                ui.set_height(FINE_ROW);
                let text = ui.label(RichText::new(label).font(theme::setting_label()));
                if !help.is_empty() {
                    text.on_hover_text(help);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), control)
                    .inner
            })
            .inner;
        Self::fine_rule(ui);
        result
    }

    pub(super) fn shape_slider(
        ui: &mut egui::Ui,
        label: &str,
        value: &mut f32,
        max_px: Option<f32>,
        reset: f32,
    ) -> bool {
        let mut changed = false;
        Self::fine_track(ui, label, |ui| {
            let slider = match max_px {
                Some(max) => controls::Slider::new(value, 0.0..=max)
                    .step_by(1.)
                    .fixed_decimals(0)
                    .suffix(" px"),
                None => Self::strength_slider(value),
            };
            changed = ui.add(slider).changed();
            let (r, resp) = ui.allocate_exact_size(Vec2::splat(RESET_BUTTON), Sense::click());
            let tip = format!("Reset {}", label.to_lowercase());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &tip));
            paint_icon(
                ui.painter(),
                Icon::Reset,
                r.center(),
                if resp.hovered() {
                    theme::text_primary()
                } else {
                    theme::text_secondary()
                },
            );
            if resp.on_hover_text(tip).clicked() && *value != reset {
                *value = reset;
                changed = true;
                sound::offer(ui.ctx(), sound::Cue::Click);
            }
        });
        changed
    }

    /// A Fine-tune slider row: the label in a column at the left, then
    /// `add` lays out a short track, its value and a 28 px button cell.
    fn fine_track(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
        ui.horizontal(|ui| {
            ui.set_height(FINE_ROW);
            let w = ui.available_width();
            let gap = ui.spacing().item_spacing.x;
            // The value box and its reset button together are as wide as a
            // value box alone, so tracks line up with every other page's.
            let control = (INLINE_TRACK + SLIDER_VALUE_WIDTH).min(w * 0.6);
            let (label_rect, _) =
                ui.allocate_exact_size(Vec2::new(w - control - gap, 32.), Sense::hover());
            ui.painter().text(
                label_rect.left_center(),
                Align2::LEFT_CENTER,
                label,
                theme::setting_label(),
                theme::text_primary(),
            );
            ui.spacing_mut().interact_size.x = SLIDER_VALUE_BOX - gap - RESET_BUTTON;
            ui.spacing_mut().slider_width = ui.available_width() - SLIDER_VALUE_WIDTH;
            add(ui);
        });
        Self::fine_rule(ui);
    }
    pub(super) fn sec_notch_shape(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        // A tile under the pointer previews on a copy; nothing is written
        // until it is clicked, and leaving puts the saved shape back. New
        // View shows it on the stage above the page.
        if cfg.settings_window.view == SettingsView::Old {
            Self::section_title(ui, "Live preview");
            let mode = Self::preview_mode(ui, "shape_preview_open");
            notch_preview::show(ui, cfg, mode, notch_preview::Content::Plain);
            ui.add_space(16.0);
        }

        if cfg.settings_window.view != SettingsView::Old {
            let (picked, hover) = Self::shape_tiles(ui, cfg);
            if let Some(preset) = hover {
                slots::SHAPE_HOVER.set(ui.ctx(), preset);
            }
            if let Some(preset) = picked {
                cfg.notch.shape.apply_preset(preset);
                *changed = true;
                sound::offer(ui.ctx(), sound::Cue::Shape);
            }
            // Hovering only previews; say so, or a tile looks already applied.
            ui.add_space(8.0);
            ui.label(
                RichText::new("Hover a shape to preview it above · click to use it")
                    .font(theme::help_font())
                    .color(theme::text_tertiary()),
            );
            ui.add_space(12.0);
        } else {
            Self::section_title(ui, "Style");
        }
        let new_view = cfg.settings_window.view != SettingsView::Old;
        let look = &mut cfg.notch.shape;
        if !new_view {
            Self::row_select(
                ui,
                "Starting point",
                Some(if look.preset == ShapePreset::Custom {
                    "Custom — your own numbers. Pick a style to start again from one."
                } else {
                    "Pick a style, then fine-tune it below."
                }),
                |ui| {
                    if let Some(preset) = controls::choice(
                        ui,
                        "shape_preset",
                        look.preset,
                        &ShapePreset::PICKS.map(|p| (p, p.label())),
                    ) {
                        look.apply_preset(preset);
                        *changed = true;
                        sound::offer(ui.ctx(), sound::Cue::Shape);
                    }
                },
            );
        }

        let mut tuned = false;
        if new_view {
            // Only an explicit selection changes the editing target. Hovering
            // the preview or receiving an alert must never redirect an edit.
            let expanded = notch_preview::stage_state(ui.ctx()).expanded;
            let heading = if expanded {
                "Fine-tune expanded panel"
            } else {
                "Fine-tune resting notch"
            };
            ui.label(RichText::new(heading).font(theme::semibold(16.)));
            let mut defaults = ShapeConfig::default();
            defaults.apply_preset(look.preset);
            let (radius, shoulder, default_radius, default_shoulder) = if expanded {
                (
                    &mut look.corner_radius_open,
                    &mut look.shoulder_open,
                    defaults.corner_radius_open,
                    defaults.shoulder_open,
                )
            } else {
                (
                    &mut look.corner_radius,
                    &mut look.shoulder,
                    defaults.corner_radius,
                    defaults.shoulder,
                )
            };
            ui.push_id(("shape_dimensions", expanded), |ui| {
                tuned |= Self::shape_slider(
                    ui,
                    "Corner radius",
                    radius,
                    Some(ShapeConfig::MAX_RADIUS),
                    default_radius,
                );
                ui.add_enabled_ui(cfg.notch.offset_y == 0, |ui| {
                    tuned |= Self::shape_slider(
                        ui,
                        "Shoulder curve",
                        shoulder,
                        Some(ShapeConfig::MAX_SHOULDER),
                        default_shoulder,
                    );
                });
            });
            // The one place New View sets how far the notch floats: Layout
            // keeps only the sideways offset.
            let mut floating = cfg.notch.offset_y > 0;
            *changed |= Self::fine_row(
                ui,
                "Float below the top edge",
                "Leaves a gap above the notch. A floating notch has no shoulder curve.",
                |ui| ui.toggle(&mut floating, "").changed(),
            );
            if floating != (cfg.notch.offset_y > 0) {
                let id = egui::Id::new("last_floating_offset");
                cfg.notch.offset_y = if floating {
                    ui.data(|d| d.get_temp(id)).unwrap_or(10)
                } else {
                    ui.data_mut(|d| d.insert_temp(id, cfg.notch.offset_y));
                    0
                };
            }
            if cfg.notch.offset_y > 0 {
                Self::fine_track(ui, "Gap from top", |ui| {
                    // Logarithmic, so the usual few pixels get most of the
                    // track and a notch placed far down still fits.
                    *changed |= ui
                        .add(
                            controls::Slider::new(&mut cfg.notch.offset_y, 1..=1200)
                                .suffix(" px")
                                .logarithmic(true),
                        )
                        .changed();
                    // The cell the reset button takes on the rows above.
                    ui.allocate_exact_size(Vec2::splat(28.), Sense::hover());
                });
            }
            let mut outline = look.outline > 0.;
            *changed |= Self::fine_row(ui, "Show outline", "", |ui| {
                ui.toggle(&mut outline, "").changed()
            });
            if outline != (look.outline > 0.) {
                let id = egui::Id::new("last_outline");
                look.outline = if outline {
                    ui.data(|d| d.get_temp(id)).unwrap_or(1.)
                } else {
                    ui.data_mut(|d| d.insert_temp(id, look.outline));
                    0.
                };
            }
        }
        let corner_help = match look.corners {
            CornerStyle::Round => "Smooth rounded corners.",
            CornerStyle::Squircle => "Longer, more gradual curves that ease into the edges.",
            CornerStyle::Cut => "Straight cuts across the corners. Attached to the top edge, the shoulders stay curved.",
            CornerStyle::Slant => "The sides lean in toward the bottom, at the same angle open or closed.",
        };
        let mut choose_style = |ui: &mut egui::Ui| {
            if let Some(style) = controls::choice(
                ui,
                "corner_style",
                look.corners,
                &CornerStyle::ALL.map(|s| (s, s.label())),
            ) {
                look.corners = style;
                return true;
            }
            false
        };
        let mut tick_changed = false;
        if new_view {
            tuned |= Self::fine_row(ui, "Corner style", corner_help, &mut choose_style);
            if look.corners == CornerStyle::Cut {
                tick_changed = Self::fine_row(ui, "Tick marks", "", |ui| {
                    ui.toggle(&mut look.ticks, "").changed()
                });
            }
        } else {
            Self::row_select(ui, "Corners", Some(corner_help), |ui| {
                tuned |= choose_style(ui);
            });
            if look.corners == CornerStyle::Cut {
                tick_changed = ui.toggle(&mut look.ticks, "Tick marks").changed();
            }
        }
        if tick_changed {
            if matches!(look.preset, ShapePreset::Tech | ShapePreset::TechClean) {
                look.preset = if look.ticks {
                    ShapePreset::Tech
                } else {
                    ShapePreset::TechClean
                };
                *changed = true;
            } else {
                tuned = true;
            }
        }
        if new_view {
            for (label, help, value) in [
                (
                    "Brackets",
                    "Draw the outline only around the corners.",
                    &mut look.brackets,
                ),
                (
                    "Bevel",
                    "Add a second line inside the outline.",
                    &mut look.bevel,
                ),
                (
                    "Tab",
                    "Add a small handle below the resting notch.",
                    &mut look.tab,
                ),
            ] {
                tuned |= Self::fine_row(ui, label, help, |ui| ui.toggle(value, "").changed());
            }
        } else {
            Self::row_stacked(
                ui,
                "Details",
                Some("Brackets draw the outline only round the corners. Bevel adds a second line just inside it. Tab hangs a small handle under the middle of the resting pill."),
                |ui| {
                    ui.horizontal_wrapped(|ui| {
                        tuned |= controls::check(ui, &mut look.brackets, "Brackets").changed();
                        tuned |= controls::check(ui, &mut look.bevel, "Bevel").changed();
                        tuned |= controls::check(ui, &mut look.tab, "Tab").changed();
                    });
                },
            );
            let floating_now = cfg.notch.offset_y > 0;
            Self::row_stacked(
                    ui,
                    "Corner size",
                    Some("Bottom corners (all four when floating). The pill never rounds past half its height, so the top of the scale is fully round."),
                    |ui| {
                        tuned |= Self::slider_line(
                            ui,
                            "Pill",
                            controls::Slider::new(&mut look.corner_radius, 0.0..=ShapeConfig::MAX_RADIUS)
                                .step_by(1.0)
                                .suffix(" px"),
                        );
                        tuned |= Self::slider_line(
                            ui,
                            "Panel",
                            controls::Slider::new(&mut look.corner_radius_open, 0.0..=ShapeConfig::MAX_RADIUS)
                                .step_by(1.0)
                                .suffix(" px"),
                        );
                    },
                );
            Self::row_stacked(
                ui,
                "Shoulders",
                Some(if floating_now {
                    "The curves that melt the notch into the top edge. Yours floats (General > Position), so it has none right now."
                } else {
                    "The curves that melt the notch into the top edge. 0 gives square shoulders."
                }),
                |ui| {
                    tuned |= Self::slider_line(
                        ui,
                        "Pill",
                        controls::Slider::new(&mut look.shoulder, 0.0..=ShapeConfig::MAX_SHOULDER)
                            .step_by(1.0)
                            .suffix(" px"),
                    );
                    tuned |= Self::slider_line(
                        ui,
                        "Panel",
                        controls::Slider::new(
                            &mut look.shoulder_open,
                            0.0..=ShapeConfig::MAX_SHOULDER,
                        )
                        .step_by(1.0)
                        .suffix(" px"),
                    );
                },
            );
        }
        if tuned {
            look.preset = ShapePreset::Custom;
            *changed = true;
        }

        if new_view {
            ui.add_space(12.0);
            ui.label(RichText::new("Finish").font(theme::semibold(16.)));
            let defaults = ShapeConfig::default();
            for (label, value, default) in [
                ("Outline strength", &mut look.outline, defaults.outline),
                ("Sheen", &mut look.sheen, defaults.sheen),
                ("Shadow", &mut look.shadow, defaults.shadow),
            ] {
                *changed |= Self::shape_slider(ui, label, value, None, default);
            }
        } else {
            Self::section_title(ui, "Finish");
            Self::row_stacked(
                ui,
                "Glass details",
                Some("Relative to the theme: 100% is the theme exactly as designed."),
                |ui| {
                    *changed |=
                        Self::slider_line(ui, "Outline", Self::strength_slider(&mut look.outline));
                    *changed |=
                        Self::slider_line(ui, "Sheen", Self::strength_slider(&mut look.sheen));
                    *changed |=
                        Self::slider_line(ui, "Shadow", Self::strength_slider(&mut look.shadow));
                },
            );
        }
        if *look != ShapeConfig::default() {
            if new_view {
                ui.add_space(ROW_PAD_Y - ui.spacing().item_spacing.y * 0.5);
            }
            if controls::button(ui, "Reset to Classic").clicked() {
                *look = ShapeConfig::default();
                *changed = true;
            }
        }
    }
}
