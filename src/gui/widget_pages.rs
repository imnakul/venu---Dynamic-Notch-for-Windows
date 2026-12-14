//! Widget sections: Timer, Calendar, Status, the deck and Wallpaper.

use super::*;

impl SettingsApp {
    pub(super) fn sec_timer(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Right now");
        let view = crate::notch::timer::view(&cfg.notch.timer);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(view.clock())
                    .font(egui::FontId::monospace(26.0))
                    .color(theme::text_primary()),
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new(format!(
                    "{}{}",
                    view.phase.label(),
                    if view.running {
                        ""
                    } else {
                        "  \u{00B7}  PAUSED"
                    }
                ))
                .font(egui::FontId::monospace(12.0))
                .color(theme::text_tertiary()),
            );
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let start = controls::Btn::new(if view.running { "Pause" } else { "Start" }).primary();
            if ui.add(start).clicked() {
                crate::notch::timer::toggle(&cfg.notch.timer);
            }
            if controls::button(ui, "Skip").clicked() {
                crate::notch::timer::skip(&cfg.notch.timer);
            }
            if controls::button(ui, "Reset").clicked() {
                crate::notch::timer::reset();
            }
        });
        // The readout counts down while this tab is open.
        if view.running {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(500));
        }

        Self::divider(ui);
        Self::section_title(ui, "Lengths");
        let t = &mut cfg.notch.timer;
        Self::row_stacked(
            ui,
            "Rounds",
            Some("Each round is focus then a break. After the last round comes a long break."),
            |ui| {
                *changed |= Self::slider_line(
                    ui,
                    "Focus",
                    controls::Slider::new(&mut t.focus_mins, 1..=120).suffix(" min"),
                );
                *changed |= Self::slider_line(
                    ui,
                    "Break",
                    controls::Slider::new(&mut t.short_break_mins, 1..=30).suffix(" min"),
                );
                *changed |= Self::slider_line(
                    ui,
                    "Long break",
                    controls::Slider::new(&mut t.long_break_mins, 1..=60).suffix(" min"),
                );
                *changed |=
                    Self::slider_line(ui, "Rounds", controls::Slider::new(&mut t.rounds, 1..=8));
            },
        );
        if ui
            .toggle(&mut t.auto_start_breaks, "Start breaks on their own")
            .changed()
        {
            *changed = true;
        }
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "The notch says when each round ends. Start, pause and skip from the Timer \
                 slide itself, or from here.",
            )
            .font(theme::help_font())
            .color(theme::text_secondary()),
        );
    }

    pub(super) fn sec_calendar(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        use crate::notch::calendar::{self, Status};

        Self::section_title(ui, "Your calendar");
        let cal = &mut cfg.notch.calendar;
        Self::row_stacked(
            ui,
            "iCal link",
            Some(
                "Google Calendar: Settings \u{2192} your calendar \u{2192} \u{201C}Secret address \
                 in iCal format\u{201D}. Outlook: Settings \u{2192} Calendar \u{2192} Shared \
                 calendars \u{2192} Publish, then copy the ICS link. A path to an .ics file \
                 works too.",
            ),
            |ui| {
                if ui
                    .add(
                        controls::field(&mut cal.source)
                            .hint_text(
                                RichText::new(
                                    "https://calendar.google.com/calendar/ical/.../basic.ics",
                                )
                                .color(theme::text_tertiary()),
                            )
                            .desired_width(f32::INFINITY),
                    )
                    .changed()
                {
                    *changed = true;
                }
            },
        );

        let status = calendar::status();
        ui.horizontal(|ui| {
            let (text, tone) = match &status {
                Status::Unset => ("Not connected".to_owned(), theme::text_tertiary()),
                Status::Loading => ("Loading\u{2026}".to_owned(), theme::text_secondary()),
                Status::Ready => ("Connected".to_owned(), Color32::from_rgb(77, 219, 140)),
                Status::Failed(e) => (e.clone(), Color32::from_rgb(244, 114, 114)),
            };
            let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
            ui.painter().circle_filled(dot.center(), 3.5, tone);
            ui.label(RichText::new(text).font(theme::help_font()).color(tone));
            if !cal.source.trim().is_empty() && controls::small_button(ui, "Refresh now").clicked()
            {
                calendar::refresh_now();
            }
        });
        if matches!(status, Status::Loading) {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(500));
        }
        ui.add_space(14.0);

        Self::row_stacked(ui, "Check for changes every", None, |ui| {
            *changed |= ui
                .add(controls::Slider::new(&mut cal.refresh_mins, 5..=120).suffix(" min"))
                .changed();
        });

        let events = calendar::upcoming(calendar::now_local(), 3);
        if !events.is_empty() {
            Self::divider(ui);
            Self::section_title(ui, "Coming up");
            for ev in events {
                let (y, m, d) = calendar::civil_from_days(ev.start.div_euclid(1440));
                let when = if ev.all_day {
                    format!("{y}-{m:02}-{d:02}  all day")
                } else {
                    let mins = ev.start.rem_euclid(1440);
                    format!("{y}-{m:02}-{d:02}  {:02}:{:02}", mins / 60, mins % 60)
                };
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(when)
                            .font(egui::FontId::monospace(12.0))
                            .color(theme::text_tertiary()),
                    );
                    ui.label(
                        RichText::new(&ev.title)
                            .size(theme::SIZE_LABEL)
                            .color(theme::text_primary()),
                    );
                });
            }
        }
    }

    pub(super) fn sec_status_now(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "The one line");
        ui.label(
            RichText::new(
                "One line for what you are actually doing. Not a notes app, not a backlog — \
                 click the line inside the open notch to change it without coming here.",
            )
            .font(theme::help_font())
            .color(theme::text_secondary()),
        );
        ui.add_space(14.0);

        Self::row_stacked(ui, "Heading", Some("Small label above the line."), |ui| {
            if ui
                .add(
                    controls::field(&mut cfg.status.heading)
                        .desired_width(f32::INFINITY)
                        .hint_text(RichText::new("TODAY").color(theme::text_tertiary())),
                )
                .changed()
            {
                *changed = true;
            }
        });

        Self::row_stacked(ui, "Focus", None, |ui| {
            if ui
                .add(
                    controls::area(&mut cfg.status.focus)
                        .desired_width(f32::INFINITY)
                        .desired_rows(2)
                        .hint_text(
                            RichText::new("What are you working on?").color(theme::text_tertiary()),
                        ),
                )
                .changed()
            {
                *changed = true;
            }
        });
    }

    pub(super) fn sec_status_deck(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "On deck");
        ui.label(
            RichText::new("The short list beside it. Keep it to today.")
                .font(theme::help_font())
                .color(theme::text_secondary()),
        );
        ui.add_space(10.0);

        let mut remove: Option<usize> = None;
        for (i, item) in cfg.status.items.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                if controls::check(ui, &mut item.done, "").changed() {
                    *changed = true;
                }
                // Right-to-left so the button claims its own width first and
                // the field takes exactly what is left. Subtracting a guessed
                // button width instead is what pushed it off the panel.
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(controls::Btn::new("Remove").small().danger())
                        .clicked()
                    {
                        remove = Some(i);
                    }
                    if ui
                        .add(
                            controls::field(&mut item.text)
                                .desired_width(ui.available_width())
                                .hint_text(
                                    RichText::new("Something else today")
                                        .color(theme::text_tertiary()),
                                ),
                        )
                        .changed()
                    {
                        *changed = true;
                    }
                });
            });
            ui.add_space(4.0);
        }

        if let Some(i) = remove {
            cfg.status.items.remove(i);
            *changed = true;
        }

        ui.add_space(6.0);
        // Past about six the list stops fitting the panel and starts spilling
        // into a "+N more" line, which is a worse read than a shorter list.
        if ui
            .add_enabled(cfg.status.items.len() < 8, controls::Btn::new("Add item"))
            .clicked()
        {
            cfg.status.items.push(StatusItem::new(""));
            *changed = true;
        }
    }

    pub(super) fn sec_wallpaper(
        ui: &mut egui::Ui,
        cache: &mut wallpaper::PreviewCache,
        cfg: &mut AppConfig,
        changed: &mut bool,
    ) {
        let panel_w = if cfg.wallpaper.panel_width > 0 {
            cfg.wallpaper.panel_width
        } else {
            cfg.notch.expanded_width
        } as f32;
        let panel_h = if cfg.wallpaper.panel_height > 0 {
            cfg.wallpaper.panel_height
        } else {
            cfg.notch.expanded_height
        } as f32;

        Self::row_stacked(
            ui,
            "Image",
            Some(
                "PNG, JPG, BMP, GIF or WebP. Drag the preview to choose which part the open \
                 notch shows.",
            ),
            |ui| {
                let wp = &mut cfg.wallpaper;
                let has_image = wp.has_image();
                ui.horizontal(|ui| {
                    let label = if has_image {
                        "Change image..."
                    } else {
                        "Browse for an image..."
                    };
                    let browse = controls::Btn::new(label).primary();
                    let failed_id = egui::Id::new("wallpaper_pick_failed");
                    if ui.add(browse).clicked() {
                        let picked = filedlg::pick_image(&wp.path, "Choose a wallpaper");
                        match wallpaper::replacement(picked, wallpaper::opens) {
                            wallpaper::Pick::Kept => {}
                            wallpaper::Pick::Replaced(path) => {
                                wp.path = path;
                                // A new picture invalidates the old framing.
                                wp.focus_x = 0.5;
                                wp.focus_y = 0.5;
                                wp.zoom = 1.0;
                                *changed = true;
                                ui.ctx().data_mut(|d| d.remove::<bool>(failed_id));
                            }
                            wallpaper::Pick::Failed => {
                                ui.ctx().data_mut(|d| d.insert_temp(failed_id, true));
                            }
                        }
                    }
                    if ui.ctx().data(|d| d.get_temp::<bool>(failed_id)).is_some() {
                        ui.label(
                            RichText::new(
                                "Couldn’t open that image. Your current picture is kept.",
                            )
                            .font(theme::help_font())
                            .color(Color32::from_rgb(244, 160, 92)),
                        );
                    }
                    if has_image {
                        if ui
                            .add(controls::Btn::new("Remove").small().danger())
                            .clicked()
                        {
                            wp.path.clear();
                            *changed = true;
                        }
                        let name = std::path::Path::new(&wp.path)
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| wp.path.clone());
                        ui.add_space(4.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(name)
                                    .font(egui::FontId::monospace(12.0))
                                    .color(theme::text_tertiary()),
                            )
                            .truncate(),
                        )
                        .on_hover_text(wp.path.as_str());
                    }
                });

                ui.add_space(12.0);
                if wallpaper::preview(
                    ui,
                    cache,
                    wp,
                    panel_w / panel_h.max(1.0),
                    "No image yet. Browse for one to see it framed here.",
                ) {
                    *changed = true;
                }

                if has_image {
                    ui.add_space(10.0);
                    *changed |= Self::slider_line(
                        ui,
                        "Zoom",
                        controls::Slider::new(&mut wp.zoom, 1.0..=4.0)
                            .fixed_decimals(2)
                            .suffix("x"),
                    );
                    ui.horizontal(|ui| {
                        ui.add_space(SLIDER_LABEL_WIDTH);
                        if controls::small_button(ui, "Reset framing").clicked() {
                            wp.focus_x = 0.5;
                            wp.focus_y = 0.5;
                            wp.zoom = 1.0;
                            *changed = true;
                        }
                    });
                }
            },
        );

        Self::row_stacked(
            ui,
            "Panel size",
            Some("How big the notch opens on this slide. \"auto\" follows the panel default."),
            |ui| {
                Self::size_pair(
                    ui,
                    &mut cfg.wallpaper.panel_width,
                    &mut cfg.wallpaper.panel_height,
                    2200,
                    900,
                    changed,
                );
            },
        );

        Self::row_stacked(
            ui,
            "Caption",
            Some("Drawn over the photo, in the open panel and in the collapsed pill."),
            |ui| {
                if ui
                    .add(
                        controls::field(&mut cfg.wallpaper.caption)
                            .desired_width(f32::INFINITY)
                            .hint_text(
                                RichText::new("Why this is on your screen")
                                    .color(theme::text_tertiary()),
                            ),
                    )
                    .changed()
                {
                    *changed = true;
                }
            },
        );
    }
}
