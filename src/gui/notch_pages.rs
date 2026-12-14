//! Notch sections: basics, size, position, surface, type, timing, split layout and effects.

use super::*;

impl SettingsApp {
    pub(super) fn sec_notch_basics(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        if ui
            .toggle(&mut cfg.notch.always_on_top, "Keep above other windows")
            .changed()
        {
            *changed = true;
        }

        ui.add_space(8.0);
        Self::row_inline(ui, "Default collapsed face", |ui| {
            let current = cfg.notch.default_collapsed;
            controls::combo("default_collapsed_face")
                .selected_text(current.label())
                .show_ui(ui, |ui| {
                    for mode in crate::config::CollapsedMode::ALL {
                        if controls::pick(ui, &mut cfg.notch.default_collapsed, mode, mode.label())
                            .clicked()
                        {
                            *changed = true;
                        }
                    }
                });
        });
        ui.add_space(2.0);
        ui.label(
            RichText::new(
                "When you move your cursor away and the notch collapses, it returns to this face.",
            )
            .font(theme::help_font())
            .color(theme::text_secondary()),
        );
    }

    pub(super) fn sec_notch_size(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Size");

        let n = &mut cfg.notch;
        let collapsed = "The resting pill. Padding is the room round what it shows: V \
                         above and below, H to the sides. The pill grows taller if \
                         its content needs it.";
        Self::row_stacked(ui, "Collapsed", Some(collapsed), |ui| {
            *changed |= Self::slider_line(
                ui,
                "Width",
                controls::Slider::new(&mut n.collapsed_width, 60..=900).suffix(" px"),
            );
            *changed |= Self::slider_line(
                ui,
                "Height",
                controls::Slider::new(&mut n.collapsed_height, 18..=120).suffix(" px"),
            );
            *changed |= Self::slider_line(
                ui,
                "Padding (V)",
                controls::Slider::new(&mut n.pill_padding_y, 0..=NotchConfig::MAX_PILL_PADDING)
                    .suffix(" px"),
            );
            *changed |= Self::slider_line(
                ui,
                "Padding (H)",
                controls::Slider::new(&mut n.pill_padding_x, 0..=NotchConfig::MAX_PILL_PADDING_X)
                    .suffix(" px"),
            );
        });

        Self::row_stacked(ui, "Expanded", Some("The panel it opens into."), |ui| {
            *changed |= Self::slider_line(
                ui,
                "Width",
                controls::Slider::new(&mut n.expanded_width, 320..=2200).suffix(" px"),
            );
            *changed |= Self::slider_line(
                ui,
                "Height",
                controls::Slider::new(&mut n.expanded_height, 120..=900).suffix(" px"),
            );
        });
    }

    pub(super) fn sec_notch_place(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Placement");

        Self::row_inline(ui, "Monitor", |ui| {
            let monitors = crate::notch::window::monitor_rects();
            let current = cfg
                .notch
                .monitor_index
                .min(monitors.len().saturating_sub(1));
            let label = monitors
                .get(current)
                .map(|m| {
                    format!(
                        "Display {} — {}x{}",
                        current + 1,
                        m.right - m.left,
                        m.bottom - m.top
                    )
                })
                .unwrap_or_else(|| "Display 1".to_string());

            controls::combo("notch_monitor_combo")
                .selected_text(label)
                .show_ui(ui, |ui| {
                    for (i, m) in monitors.iter().enumerate() {
                        let text = format!(
                            "Display {} — {}x{}",
                            i + 1,
                            m.right - m.left,
                            m.bottom - m.top
                        );
                        if controls::pick(ui, &mut cfg.notch.monitor_index, i, text).clicked() {
                            *changed = true;
                        }
                    }
                });
        });

        Self::row_select(ui, "Align", None, |ui| {
            let options = [
                (NotchAlign::Left, "Left"),
                (NotchAlign::Center, "Centre"),
                (NotchAlign::Right, "Right"),
            ];
            if let Some(align) = controls::choice(ui, "notch_align", cfg.notch.align, &options) {
                cfg.notch.align = align;
                *changed = true;
            }
        });

        // New View keeps the float gap in Appearance › Shape, beside the
        // shoulder curve it switches off, so only Sideways stays here.
        if cfg.settings_window.view != SettingsView::Old {
            Self::row_stacked(
                ui,
                "Offset",
                Some(
                    "Moves the notch sideways from where Align puts it. To lower it, turn on \
                     Float below the top edge in Appearance › Shape.",
                ),
                |ui| {
                    *changed |= Self::slider_line(
                        ui,
                        "Sideways",
                        controls::Slider::new(&mut cfg.notch.offset_x, -2000..=2000).suffix(" px"),
                    );
                },
            );
            return;
        }
        Self::row_stacked(
            ui,
            "Offset",
            Some("Down at 0 fuses the notch to the top of the screen; anything higher lets it float."),
            |ui| {
                *changed |= Self::slider_line(
                    ui,
                    "Sideways",
                    controls::Slider::new(&mut cfg.notch.offset_x, -2000..=2000).suffix(" px"),
                );
                *changed |= Self::slider_line(
                    ui,
                    "Down",
                    controls::Slider::new(&mut cfg.notch.offset_y, 0..=1200).suffix(" px"),
                );
            },
        );
    }

    /// Old View's Style section: finish, colours and type, in that order.
    /// New View shows them on separate tabs. The collapse delay lives once,
    /// in both views, under Controls › Close.
    pub(super) fn sec_notch_look(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::sec_notch_surface(ui, cfg, changed);
        Self::sec_notch_type(ui, cfg, changed);
    }

    pub(super) fn sec_notch_surface(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        if cfg.settings_window.view != SettingsView::Old {
            ui.label(RichText::new("Material").font(theme::semibold(16.)));
            ui.add_space(5.);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.;
                let width = (ui.available_width() - 50.) / 6.;
                for finish in NotchTheme::ALL {
                    let (r, response) =
                        ui.allocate_exact_size(Vec2::new(width, 87.), Sense::click());
                    let selected = cfg.notch.theme == finish;
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::RadioButton,
                            true,
                            selected,
                            finish.label(),
                        )
                    });
                    let focus = selected || response.hovered() || response.has_focus();
                    ui.painter().rect(
                        r,
                        9.,
                        if selected {
                            theme::accent_wash()
                        } else {
                            theme::card()
                        },
                        Stroke::new(
                            1.,
                            if focus {
                                theme::accent()
                            } else {
                                theme::outline()
                            },
                        ),
                    );
                    notch_preview::material(
                        ui.painter(),
                        Rect::from_min_size(r.min + Vec2::splat(9.), Vec2::new(width - 18., 42.)),
                        finish,
                    );
                    ui.painter().text(
                        egui::pos2(r.center().x, r.bottom() - 19.),
                        Align2::CENTER_CENTER,
                        finish.label(),
                        theme::medium(13.),
                        theme::text_primary(),
                    );
                    if selected {
                        // The same check badge the shape tiles wear.
                        let c = r.right_top() + Vec2::new(-13., 13.);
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
                    if response.clicked() && !selected {
                        cfg.notch.theme = finish;
                        cfg.notch.surface = finish.default_surface();
                        *changed = true;
                        sound::offer(ui.ctx(), sound::Cue::Click);
                    }
                }
            });
            ui.add_space(14.);
            ui.label(RichText::new("Fine-tune").font(theme::semibold(16.)));
        } else {
            Self::row_select(
                ui,
                "Finish",
                Some("A solid panel, or glass that lets the desktop through."),
                |ui| {
                    if let Some(theme) = controls::choice(
                        ui,
                        "notch_theme",
                        cfg.notch.theme,
                        &NotchTheme::ALL.map(|t| (t, t.label())),
                    ) {
                        cfg.notch.theme = theme;
                        // The panel colour is the one theme value the user can
                        // also set by hand, so switching theme resets it to that
                        // theme's own surface rather than leaving a dark slab
                        // wearing light type.
                        cfg.notch.surface = theme.default_surface();
                        *changed = true;
                    }
                },
            );
        }
        if cfg.settings_window.view != SettingsView::Old {
            // Swatches first, as in the prototype; the full picker sits at the
            // end for any other colour. The row lays out right to left.
            let accent = &mut cfg.notch.accent;
            Self::swatch_row(ui, "Notch accent colour", |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if color_picker::color_picker_button(ui, "Accent", accent).changed() {
                    *changed = true;
                }
                ui.add_space(4.0);
                for preset in ACCENT_PRESETS.iter().rev() {
                    let picked = preset[..3]
                        .iter()
                        .zip(&accent[..3])
                        .all(|(a, b)| (a - b).abs() < 0.004);
                    if Self::accent_dot(ui, *preset, picked).clicked() && !picked {
                        accent[..3].copy_from_slice(&preset[..3]);
                        *changed = true;
                    }
                }
            });
        } else {
            Self::color_row(ui, "Accent", &mut cfg.notch.accent, changed);
        }
        Self::color_row(ui, "Panel", &mut cfg.notch.surface, changed);
    }

    pub(super) fn sec_notch_type(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::row_inline(ui, "Font", |ui| {
            let fonts = [
                "Geist",
                "Geist Mono",
                "Plus Jakarta Sans",
                "Segoe UI",
                "Consolas",
                "Arial",
                "Microsoft YaHei",
            ];
            controls::combo("notch_font_combo")
                .selected_text(cfg.notch.font_family.as_str())
                .show_ui(ui, |ui| {
                    for f in fonts {
                        if controls::pick(ui, &mut cfg.notch.font_family, f.to_string(), f)
                            .clicked()
                        {
                            *changed = true;
                        }
                    }
                });
        });

        Self::row_inline(ui, "24-hour clock", |ui| {
            if ui.toggle(&mut cfg.notch.clock_24h, "").changed() {
                *changed = true;
            }
        });
    }

    /// Pill / Open panel switch for a live preview, remembered per tab.
    pub(super) fn preview_mode(ui: &mut egui::Ui, key: &str) -> notch_preview::Mode {
        let id = egui::Id::new(key);
        let mut open = ui.data(|d| d.get_temp::<bool>(id).unwrap_or(false));
        if let Some(index) = controls::tabs(ui, id, &["Pill", "Open panel"], open as usize) {
            open = index == 1;
        }
        ui.data_mut(|d| d.insert_temp(id, open));
        ui.add_space(8.0);
        if open {
            notch_preview::Mode::Panel
        } else {
            notch_preview::Mode::Pill
        }
    }

    /// A 0–200% strength slider over a 0.0–2.0 multiplier.
    pub(super) fn strength_slider(value: &mut f32) -> controls::Slider<'_, f32> {
        controls::Slider::new(value, 0.0..=ShapeConfig::MAX_STRENGTH)
            .step_by(0.05)
            .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
            .custom_parser(|s| {
                s.trim()
                    .trim_end_matches('%')
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .map(|v| v / 100.0)
            })
    }

    /// A "None or a slide" picker for one side of the split pill.
    pub(super) fn side_picker(
        ui: &mut egui::Ui,
        id: &str,
        value: &mut Option<SlideKind>,
        changed: &mut bool,
    ) {
        let text = value.map(|k| k.label()).unwrap_or("Nothing");
        controls::combo(id).selected_text(text).show_ui(ui, |ui| {
            *changed |= controls::pick(ui, value, None, "Nothing").clicked();
            for kind in SlideKind::ALL {
                *changed |= controls::pick(ui, value, Some(kind), kind.label()).clicked();
            }
        });
    }

    pub(super) fn sec_notch_layout(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        if cfg.settings_window.view == SettingsView::Old {
            Self::section_title(ui, "Live preview");
            notch_preview::show(
                ui,
                cfg,
                notch_preview::Mode::Pill,
                notch_preview::Content::Layout,
            );
            ui.add_space(18.0);
        }
        Self::section_title(ui, "Split pill");
        let split = &mut cfg.notch.split;
        *changed |= ui
            .toggle(&mut split.enabled, "Show more than one thing on the pill")
            .changed();
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "The face the notch is resting on stays in the middle; pick a face for either \
                 side. A side that matches the middle hides itself.",
            )
            .font(theme::help_font())
            .color(theme::text_secondary()),
        );
        ui.add_space(12.0);

        if split.enabled {
            Self::row_inline(ui, "Left", |ui| {
                Self::side_picker(ui, "split_left", &mut split.left, changed);
            });
            Self::row_inline(ui, "Right", |ui| {
                Self::side_picker(ui, "split_right", &mut split.right, changed);
            });
            *changed |= ui
                .toggle(
                    &mut split.open_hovered,
                    "Hovering a side opens onto that slide",
                )
                .changed();
            ui.add_space(6.0);

            // Opening onto a side needs its slide in the carousel; say so.
            let missing: Vec<SlideKind> = [split.left, split.right]
                .into_iter()
                .flatten()
                .filter(|k| !cfg.notch.slides.contains(k))
                .collect();
            for kind in missing {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} is not in the carousel, so hovering it opens the main face.",
                            kind.label()
                        ))
                        .font(theme::help_font())
                        .color(theme::text_secondary()),
                    );
                    if controls::small_button(ui, "Add it").clicked() {
                        cfg.notch.slides.push(kind);
                        *changed = true;
                    }
                });
            }
            ui.add_space(12.0);
        }

        Self::divider(ui);
        Self::section_title(ui, "Satellite pods");
        let pods = &mut cfg.notch.pods;
        *changed |= ui
            .toggle(&mut pods.enabled, "Show live activities beside the notch")
            .changed();
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "Small pills bud out of the notch while something is happening and merge back \
                 into it when you open the panel. They redraw at most once a second.",
            )
            .font(theme::help_font())
            .color(theme::text_secondary()),
        );
        ui.add_space(12.0);

        if pods.enabled {
            Self::row_inline(ui, "At most", |ui| {
                if let Some(n) =
                    controls::choice(ui, "pods_max", pods.max, &[(2u32, "Two"), (1u32, "One")])
                {
                    pods.max = n;
                    *changed = true;
                }
            });

            Self::row_stacked(
                ui,
                "Show a pod for",
                Some("In priority order: when more is live than fits, the first ones win. A pod never repeats a face already on the pill."),
                |ui| {
                    *changed |= controls::check(ui, &mut pods.agents, "Coding agents at work").changed();
                    *changed |= controls::check(ui, &mut pods.timer, "A running focus timer").changed();
                    *changed |= controls::check(ui, &mut pods.calendar, "A meeting now or coming up").changed();
                    *changed |= controls::check(ui, &mut pods.media, "Music that is playing").changed();
                },
            );

            if pods.calendar {
                Self::row_stacked(
                    ui,
                    "Meeting lead time",
                    Some("How early an upcoming event gets its pod."),
                    |ui| {
                        *changed |= ui
                            .add(
                                controls::Slider::new(&mut pods.calendar_lead_mins, 1..=60)
                                    .suffix(" min"),
                            )
                            .changed();
                    },
                );
            }

            if pods.agents {
                Self::row_stacked(
                    ui,
                    "Agents",
                    Some("Anything can report work in progress to the local webhook. Claude Code: add scripts/notch-hooks/claude-activity.ps1 as a UserPromptSubmit hook — its Stop hook already ends the pod."),
                    |ui| {
                        let port = cfg.notch.notifications.webhook_port;
                        let example = format!(
                            "curl -X POST http://127.0.0.1:{port}/activity \
                             -H \"Content-Type: application/json\" \
                             -d '{{\"app\":\"Claude\",\"state\":\"start\"}}'"
                        );
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(&example)
                                    .font(egui::FontId::monospace(12.0))
                                    .color(theme::text_secondary()),
                            );
                            if ui.add(controls::Btn::new("Copy").small().ghost()).clicked() {
                                ui.ctx().copy_text(example.clone());
                            }
                        });
                    },
                );
            }
        }
    }

    pub(super) fn sec_notch_effects(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        if cfg.settings_window.view == SettingsView::Old {
            Self::section_title(ui, "Live preview");
            let open_id = egui::Id::new("effect_preview_open");
            let mut open = ui.data(|d| d.get_temp::<bool>(open_id).unwrap_or(false));
            if let Some(index) = controls::tabs(ui, open_id, &["Pill", "Open panel"], open as usize)
            {
                open = index == 1;
            }
            ui.data_mut(|d| d.insert_temp(open_id, open));
            ui.add_space(8.0);
            effect_preview::show(
                ui,
                &cfg.notch.border_effect,
                open,
                cfg.notch.accent,
                &cfg.notch.shape,
            );
            ui.add_space(18.0);
        }
        // No caption: Old View's section is already called "Border effects",
        // and in the newer views a small caption clashed with the bold
        // headings on the other Appearance tabs.

        let fx = &mut cfg.notch.border_effect;
        Self::row_inline(ui, "Effect", |ui| {
            controls::combo("notch_border_effect")
                .selected_text(fx.effect.label())
                .show_ui(ui, |ui| {
                    for effect in BorderEffect::ALL {
                        if controls::pick(ui, &mut fx.effect, effect, effect.label()).clicked() {
                            *changed = true;
                        }
                    }
                });
            if fx.effect != BorderEffect::Off && controls::button(ui, "Preview").clicked() {
                fx.preview = fx.preview.wrapping_add(1);
                *changed = true;
            }
        });

        if fx.effect != BorderEffect::Off {
            Self::row_select(
                ui,
                "Plays on",
                Some("Keep the open panel calm, or let the resting pill do the showing off."),
                |ui| {
                    if let Some(scope) = controls::choice(
                        ui,
                        "effect_scope",
                        fx.scope,
                        &EffectScope::ALL.map(|s| (s, s.label())),
                    ) {
                        fx.scope = scope;
                        *changed = true;
                    }
                },
            );
        }

        if fx.effect != BorderEffect::Off {
            Self::row_select(
                ui,
                "Plays",
                Some(if fx.continuous {
                    "Loops without a break, drawn at 30 frames a second to keep it light."
                } else {
                    "Once per interval. The notch does no drawing at all in between."
                }),
                |ui| {
                    if let Some(continuous) = controls::choice(
                        ui,
                        "effect_continuous",
                        fx.continuous,
                        &[(false, "On an interval"), (true, "Continuously")],
                    ) {
                        fx.continuous = continuous;
                        *changed = true;
                    }
                },
            );
        }

        if fx.effect != BorderEffect::Off && !fx.continuous {
            Self::row_stacked(
                ui,
                "Play every",
                Some("Seconds from the end of one run to the start of the next."),
                |ui| {
                    if ui
                        .add(
                            controls::Slider::new(
                                &mut fx.interval_secs,
                                BorderEffectConfig::MIN_INTERVAL_SECS
                                    ..=BorderEffectConfig::MAX_INTERVAL_SECS,
                            )
                            .logarithmic(true)
                            .suffix(" s"),
                        )
                        .changed()
                    {
                        *changed = true;
                    }
                },
            );
        }

        if fx.effect != BorderEffect::Off {
            let (label, help) = if fx.continuous {
                ("Loop length", "Seconds per lap. Longer is calmer.")
            } else {
                ("Duration", "How long one run lasts.")
            };
            Self::row_stacked(ui, label, Some(help), |ui| {
                if ui
                    .add(
                        controls::Slider::new(&mut fx.duration_secs, 0.8..=8.0)
                            .step_by(0.1)
                            .suffix(" s"),
                    )
                    .changed()
                {
                    *changed = true;
                }
            });
            if fx.effect.uses_color() {
                Self::color_row(ui, "Effect colour", &mut fx.color, changed);
            }
        }
    }
}
