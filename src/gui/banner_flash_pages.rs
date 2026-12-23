//! Banner (marquee and edge) and Flash sections.

use super::*;

impl SettingsApp {
    pub(super) fn sec_marquee_message(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Marquee text");

        Self::row_stacked(
            ui,
            "Message",
            Some("Unicode, Devanagari/Hindi, CJK and emoji are supported."),
            |ui| {
                if ui
                    .add(
                        controls::area(&mut cfg.text)
                            .desired_rows(4)
                            .desired_width(f32::INFINITY),
                    )
                    .changed()
                {
                    *changed = true;
                }
            },
        );

        ui.label(
            RichText::new("Presets")
                .size(12.0)
                .color(theme::text_secondary()),
        );
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if controls::button(ui, "Hydration Reminder").clicked() {
                cfg.text =
                    "💧 REMINDER: Drink water & stay hydrated! • Take a 5-min break 🌿".to_string();
                *changed = true;
            }
            if controls::button(ui, "Focus Mode").clicked() {
                cfg.text = "🚀 STAY FOCUSED • Deep Work Active • Finish Tasks 🏆".to_string();
                *changed = true;
            }
            if controls::button(ui, "Hindi / CJK Sample").clicked() {
                cfg.text = "हरि प\u{941}र\u{941}ष जगद\u{94d}बन\u{94d}ध\u{941} महाउद\u{94d}धरण • 欢迎光临 • 双手合十 🌸"
                    .to_string();
                *changed = true;
            }
        });

        ui.add_space(18.0);
        Self::divider(ui);

        Self::section_title(ui, "Spacing");
        Self::row_stacked(
            ui,
            "Repetition spacing",
            Some("Space between repeated copies of the phrase."),
            |ui| {
                // Padding *between* repeated copies, so it does nothing at
                // all while the line is held still.
                if ui
                    .add_enabled(
                        cfg.marquee.scroll,
                        controls::Slider::new(&mut cfg.phrase_spacing, 1..=50).suffix(" spaces"),
                    )
                    .changed()
                {
                    *changed = true;
                }
            },
        );

        ui.add_space(18.0);
    }

    pub(super) fn sec_notch_marquee(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        ui.label(RichText::new("Message").font(theme::setting_label()));
        let message = ui.add(
            controls::area(&mut cfg.text)
                .id(egui::Id::new("moving_text_message"))
                .desired_rows(2)
                .desired_width(f32::INFINITY)
                .hint_text("Enter the text to show in the notch"),
        );
        if message.changed() {
            *changed = true;
            if cfg.notch.effective_slides().contains(&SlideKind::Marquee) {
                slots::DECK_PREVIEW.set(ui.ctx(), SlideKind::Marquee);
            }
            ui.ctx().request_repaint();
        }
        ui.label(
            RichText::new("Banner uses this same message when enabled.")
                .font(theme::help_font())
                .color(theme::text_secondary()),
        );
        ui.add_space(8.);
        Self::row_select(
            ui,
            "Motion",
            Some("Off, the message is held still and centred instead of scrolling."),
            |ui| {
                if let Some(scroll) = controls::choice(
                    ui,
                    "marquee_motion",
                    cfg.marquee.scroll,
                    &[(true, "Scrolling"), (false, "Hold still")],
                ) {
                    cfg.marquee.scroll = scroll;
                    *changed = true;
                }
            },
        );

        Self::row_stacked(
            ui,
            "Collapsed pill",
            Some("The resting notch, when this is the slide it came to rest on."),
            |ui| {
                Self::size_pair(
                    ui,
                    &mut cfg.marquee.collapsed_width,
                    &mut cfg.marquee.collapsed_height,
                    900,
                    300,
                    changed,
                );
            },
        );

        Self::row_stacked(
            ui,
            "Open panel",
            Some("A long line usually wants more width and less height than a clock does."),
            |ui| {
                Self::size_pair(
                    ui,
                    &mut cfg.marquee.panel_width,
                    &mut cfg.marquee.panel_height,
                    2200,
                    900,
                    changed,
                );
            },
        );

        Self::row_stacked(
            ui,
            "Type size",
            Some("Zero follows the built-in size for each state."),
            |ui| {
                *changed |= Self::slider_line(
                    ui,
                    "Panel",
                    controls::Slider::new(&mut cfg.marquee.font_size, 0.0..=120.0)
                        .step_by(0.5)
                        .custom_formatter(|v, _| Self::size_text(v)),
                );
                *changed |= Self::slider_line(
                    ui,
                    "Pill",
                    controls::Slider::new(&mut cfg.marquee.pill_font_size, 0.0..=64.0)
                        .step_by(0.5)
                        .custom_formatter(|v, _| Self::size_text(v)),
                );
                ui.horizontal(|ui| {
                    ui.add_space(SLIDER_LABEL_WIDTH);
                    if controls::small_button(ui, "Reset all").clicked() {
                        cfg.marquee = Default::default();
                        *changed = true;
                    }
                });
            },
        );
    }

    pub(super) fn sec_edge_edges(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Active edges");
        // Greyed out rather than left looking live but inert: it should be
        // obvious which control is in charge.
        ui.add_enabled_ui(cfg.overlay_enabled, |ui| {
            egui::Grid::new("edge_grid")
                .num_columns(2)
                .spacing([24.0, 10.0])
                .show(ui, |ui| {
                    if controls::check(ui, &mut cfg.edges.top, "Top").changed() {
                        *changed = true;
                    }
                    if controls::check(ui, &mut cfg.edges.right, "Right").changed() {
                        *changed = true;
                    }
                    ui.end_row();

                    if controls::check(ui, &mut cfg.edges.bottom, "Bottom").changed() {
                        *changed = true;
                    }
                    if controls::check(ui, &mut cfg.edges.left, "Left").changed() {
                        *changed = true;
                    }
                    ui.end_row();
                });
        });

        ui.add_space(16.0);
        Self::row_stacked(ui, "Strip thickness", None, |ui| {
            if ui
                .add(controls::Slider::new(&mut cfg.thickness, 16..=100).suffix(" px"))
                .changed()
            {
                *changed = true;
            }
        });
    }

    pub(super) fn sec_edge_margins(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Clearance margins");
        ui.label(
            RichText::new("Padding to avoid overlapping window controls or the taskbar.")
                .font(theme::help_font())
                .color(theme::text_secondary()),
        );
        ui.add_space(10.0);

        let pad = &mut cfg.padding;
        for (label, value) in [
            ("Top", &mut pad.top),
            ("Right", &mut pad.right),
            ("Bottom", &mut pad.bottom),
            ("Left", &mut pad.left),
        ] {
            *changed |= Self::slider_line(
                ui,
                label,
                controls::Slider::new(value, 0..=800).suffix(" px"),
            );
        }
    }

    pub(super) fn sec_edge_type(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Typography");

        Self::row_inline(ui, "Font family", |ui| {
            let fonts = [
                "Geist",
                "Geist Mono",
                "Segoe UI",
                "Plus Jakarta Sans",
                "Arial",
                "Consolas",
                "Impact",
                "Microsoft YaHei",
                "Yu Gothic",
            ];
            controls::combo("font_family_combo")
                .selected_text(cfg.font.family.as_str())
                .show_ui(ui, |ui| {
                    for f in fonts {
                        if controls::pick(ui, &mut cfg.font.family, f.to_string(), f).clicked() {
                            *changed = true;
                        }
                    }
                });
        });

        Self::row_stacked(ui, "Font size", None, |ui| {
            if ui
                .add(controls::Slider::new(&mut cfg.font.size, 10.0..=70.0).suffix(" pt"))
                .changed()
            {
                *changed = true;
            }
        });

        ui.horizontal(|ui| {
            if controls::check(ui, &mut cfg.font.bold, "Bold").changed() {
                *changed = true;
            }
            ui.add_space(16.0);
            if controls::check(ui, &mut cfg.font.italic, "Italic").changed() {
                *changed = true;
            }
        });

        ui.add_space(6.0);
    }

    pub(super) fn sec_edge_color(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Colour");

        Self::row_inline(ui, "Text colour", |ui| {
            if color_picker::color_picker_button(ui, "edge_text_color", &mut cfg.colors.text_color)
                .changed()
            {
                *changed = true;
            }
        });

        Self::row_inline(ui, "Background colour", |ui| {
            if color_picker::color_picker_button(ui, "edge_bg_color", &mut cfg.colors.bg_color)
                .changed()
            {
                *changed = true;
            }
        });
    }

    pub(super) fn sec_edge_motion(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Motion");

        Self::row_stacked(ui, "Scroll speed", None, |ui| {
            if ui
                .add(controls::Slider::new(&mut cfg.animation.speed, 5.0..=500.0).suffix(" px/s"))
                .changed()
            {
                *changed = true;
            }
        });

        Self::row_inline(ui, "Reverse direction", |ui| {
            if ui.toggle(&mut cfg.animation.reverse, "").changed() {
                *changed = true;
            }
        });
    }

    pub(super) fn sec_edge_window(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Overlay behaviour");

        Self::row_inline(ui, "Always on top", |ui| {
            if ui
                .toggle(&mut cfg.always_on_top, "")
                .on_hover_text("Keep the text border above all open windows")
                .changed()
            {
                *changed = true;
            }
        });

        Self::row_inline(ui, "Click-Through Mode", |ui| {
            if ui
                .toggle(&mut cfg.click_through, "")
                .on_hover_text("Allow mouse clicks to pass through the text border")
                .changed()
            {
                *changed = true;
            }
        });
    }

    /// The "Preview a flash now" button; true on the frame it is pressed.
    pub(super) fn sec_flash_preview(ui: &mut egui::Ui) -> bool {
        let pressed = ui
            .button(RichText::new("Preview a flash now").strong())
            .on_hover_text("Plays one flash straight away")
            .clicked();
        ui.add_space(16.0);
        pressed
    }

    pub(super) fn sec_flash_schedule(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Schedule");

        Self::row_select(
            ui,
            "Repeat every",
            Some("How long the screen stays quiet between flashes."),
            |ui| {
                let presets = [
                    (30.0, "30 s"),
                    (60.0, "1 min"),
                    (120.0, "2 min"),
                    (300.0, "5 min"),
                    (900.0, "15 min"),
                    (3600.0, "1 hour"),
                ];
                // A preset when the value is one, so the dropdown names it; otherwise
                // the value itself, which the dropdown shows as Custom.
                let current = presets
                    .iter()
                    .map(|(secs, _)| *secs)
                    .find(|secs| (cfg.flash.interval_secs - secs).abs() < 1.0)
                    .unwrap_or(cfg.flash.interval_secs);
                if let Some(secs) = controls::choice(ui, "flash_interval", current, &presets) {
                    cfg.flash.interval_secs = secs;
                    *changed = true;
                }
            },
        );
        // Any interval at all, on a slider under the presets: the
        // presets are for the common cases, not a cage. Logarithmic
        // because the range runs from seconds to hours, and a linear
        // slider would spend its whole travel on the hours.
        let mut secs = cfg.flash.interval_secs.clamp(5.0, 14400.0);
        if Self::slider_line(
            ui,
            "Exactly",
            controls::Slider::new(&mut secs, 5.0..=14400.0)
                .logarithmic(true)
                .custom_formatter(|v, _| flash_interval_text(v)),
        ) {
            cfg.flash.interval_secs = secs;
            *changed = true;
        }
        ui.add_space(18.0);

        Self::row_stacked(
            ui,
            "Flash for",
            Some("How long each flash stays at full presence before it starts to leave."),
            |ui| {
                if ui
                    .add(
                        controls::Slider::new(&mut cfg.flash.duration_secs, 1.0..=60.0)
                            .suffix(" s")
                            .step_by(0.5),
                    )
                    .changed()
                {
                    *changed = true;
                }
            },
        );
    }

    pub(super) fn sec_flash_content(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Content");

        Self::row_select(ui, "What appears", None, |ui| {
            if let Some(option) = controls::choice(
                ui,
                "cfg_flash_content",
                cfg.flash.content,
                &FlashContent::ALL.map(|o| (o, o.label())),
            ) {
                cfg.flash.content = option;
                *changed = true;
            }
        });

        if cfg.flash.content == FlashContent::Both {
            Self::row_select(
                ui,
                "Layout",
                Some("How the text sits against the image."),
                |ui| {
                    if let Some(option) = controls::choice(
                        ui,
                        "cfg_flash_layout",
                        cfg.flash.layout,
                        &FlashLayout::ALL.map(|o| (o, o.label())),
                    ) {
                        cfg.flash.layout = option;
                        *changed = true;
                    }
                },
            );
        }

        let wants_text = cfg.flash.content != FlashContent::Image;
        let wants_image = cfg.flash.content != FlashContent::Text;

        if wants_text {
            Self::row_stacked(
                ui,
                "Messages",
                Some(
                    "With more than one, each flash shows the next in turn. Write or paste \
                      anything — Unicode, Devanagari/Hindi, CJK and emoji are supported.",
                ),
                |ui| {
                    let mut remove: Option<usize> = None;
                    for (i, text) in cfg.flash.texts.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("{}.", i + 1))
                                    .size(12.0)
                                    .color(theme::text_tertiary()),
                            );
                            // Right-to-left so the button claims its width
                            // first and the field takes exactly what is left.
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .add(controls::Btn::new("Remove").small().danger())
                                    .clicked()
                                {
                                    remove = Some(i);
                                }
                                if ui
                                    .add(
                                        controls::field(text)
                                            .desired_width(ui.available_width())
                                            .hint_text(
                                                RichText::new(
                                                    "What should flash across your screen?",
                                                )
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
                        cfg.flash.texts.remove(i);
                        *changed = true;
                    }
                    if ui
                        .add_enabled(cfg.flash.texts.len() < 8, controls::Btn::new("Add message"))
                        .clicked()
                    {
                        cfg.flash.texts.push(String::new());
                        *changed = true;
                    }
                },
            );
        }

        if wants_image {
            Self::row_stacked(
                ui,
                "Images",
                Some(
                    "Choose pictures from your PC. With more than one, each flash shows the \
                      next in turn. PNG, JPG, BMP, GIF or WebP.",
                ),
                |ui| {
                    let mut remove: Option<usize> = None;
                    for (i, path) in cfg.flash.images.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("{}.", i + 1))
                                    .size(12.0)
                                    .color(theme::text_tertiary()),
                            );
                            // Buttons first, in right-to-left, so the path
                            // field gets exactly the width actually left.
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .add(controls::Btn::new("Remove").small().danger())
                                    .clicked()
                                {
                                    remove = Some(i);
                                }
                                if controls::button(ui, "Browse...").clicked() {
                                    if let Some(picked) =
                                        filedlg::pick_image(path, "Choose a flash image")
                                    {
                                        *path = picked;
                                        *changed = true;
                                    }
                                }
                                if ui
                                    .add(
                                        controls::field(path)
                                            .desired_width(ui.available_width())
                                            .hint_text(
                                                RichText::new("C:\\Users\\...\\flash.jpg")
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
                        cfg.flash.images.remove(i);
                        *changed = true;
                    }
                    if ui
                        .add_enabled(cfg.flash.images.len() < 8, controls::Btn::new("Add image"))
                        .clicked()
                    {
                        cfg.flash.images.push(String::new());
                        *changed = true;
                    }
                },
            );

            Self::row_stacked(
                ui,
                "Image size",
                Some("How much of the screen height the image takes up."),
                |ui| {
                    if ui
                        .add(
                            controls::Slider::new(&mut cfg.flash.image_scale, 0.1..=1.0)
                                .fixed_decimals(2)
                                .suffix("×"),
                        )
                        .changed()
                    {
                        *changed = true;
                    }
                },
            );
        }
    }

    pub(super) fn sec_flash_type(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Type");

        Self::row_inline(ui, "Font family", |ui| {
            let fonts = [
                "Geist",
                "Geist Mono",
                "Segoe UI",
                "Plus Jakarta Sans",
                "Arial",
                "Consolas",
                "Impact",
                "Microsoft YaHei",
                "Yu Gothic",
            ];
            controls::combo("flash_font_combo")
                .selected_text(cfg.flash.font.family.as_str())
                .show_ui(ui, |ui| {
                    for f in fonts {
                        if controls::pick(ui, &mut cfg.flash.font.family, f.to_string(), f)
                            .clicked()
                        {
                            *changed = true;
                        }
                    }
                });
        });

        Self::row_stacked(
            ui,
            "Font size",
            Some(
                "Flash type runs far larger than the marquees — it is meant to be read from \
                  across the room for a few seconds, not sat next to all day.",
            ),
            |ui| {
                if ui
                    .add(
                        controls::Slider::new(&mut cfg.flash.font.size, 12.0..=400.0).suffix(" pt"),
                    )
                    .changed()
                {
                    *changed = true;
                }
            },
        );

        ui.horizontal(|ui| {
            if controls::check(ui, &mut cfg.flash.font.bold, "Bold").changed() {
                *changed = true;
            }
            ui.add_space(16.0);
            if controls::check(ui, &mut cfg.flash.font.italic, "Italic").changed() {
                *changed = true;
            }
        });
        ui.add_space(10.0);

        Self::row_stacked(
            ui,
            "Text colors",
            Some(
                "One color is used as-is. With several, each flash takes the next in turn — \
                  or turn Gradient on to sweep all of them across the text at once.",
            ),
            |ui| {
                let mut remove: Option<usize> = None;
                // Read once, outside the loop: the rows borrow the list
                // mutably, and the Remove enablement only needs the count.
                let color_count = cfg.flash.text_colors.len();
                for (i, color) in cfg.flash.text_colors.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{}.", i + 1))
                                .size(12.0)
                                .color(theme::text_tertiary()),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add_enabled(
                                    color_count > 1,
                                    controls::Btn::new("Remove").small().danger(),
                                )
                                .clicked()
                            {
                                remove = Some(i);
                            }
                            if color_picker::color_picker_button(
                                ui,
                                &format!("flash_color_{i}"),
                                color,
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
                    cfg.flash.text_colors.remove(i);
                    *changed = true;
                }
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            cfg.flash.text_colors.len() < 6,
                            controls::Btn::new("Add colour"),
                        )
                        .clicked()
                    {
                        // A sensible next pick rather than transparent black:
                        // warm the wheel a step from whatever is last.
                        let last = cfg.flash.text_colors.last().copied().unwrap_or([1.0; 4]);
                        let (h, s, v) = color_picker::rgb_to_hsv(last[0], last[1], last[2]);
                        let (r, g, b) = color_picker::hsv_to_rgb((h + 0.12) % 1.0, s, v);
                        cfg.flash.text_colors.push([r, g, b, last[3]]);
                        *changed = true;
                    }
                    ui.add_space(14.0);
                    if ui
                        .add_enabled(
                            cfg.flash.text_colors.len() >= 2,
                            egui::Checkbox::new(&mut cfg.flash.gradient_text, "Gradient sweep"),
                        )
                        .on_hover_text(
                            "Paints every color as one gradient across the text. Each flash \
                             starts the sweep on the next color, so it still changes every turn.",
                        )
                        .changed()
                    {
                        *changed = true;
                    }
                    ui.add_space(14.0);
                    if ui
                        .toggle(&mut cfg.flash.shine, "Shine sweep")
                        .on_hover_text(
                            "After the text has appeared, a single wave crosses it from the \
                             left end to the right, roughly at reading pace. The Shine speed \
                             control below sets how long that one pass takes.",
                        )
                        .changed()
                    {
                        *changed = true;
                    }
                });
            },
        );

        // Greyed out rather than left looking live but inert when the shine
        // itself is off.
        ui.add_enabled_ui(cfg.flash.shine, |ui| {
            Self::row_stacked(
                ui,
                "Shine speed",
                Some(
                    "How long the single wave takes to cross the text, once it has settled \
                      on screen. Around a second reads like natural reading pace.",
                ),
                |ui| {
                    if ui
                        .add(
                            controls::Slider::new(&mut cfg.flash.shine_speed_secs, 0.2..=5.0)
                                .suffix(" s")
                                .step_by(0.1),
                        )
                        .changed()
                    {
                        *changed = true;
                    }
                },
            );
        });
    }

    pub(super) fn sec_flash_backdrop(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Background");

        Self::row_select(
            ui,
            "Style",
            Some("Drawn behind the message itself — never the whole screen."),
            |ui| {
                if let Some(option) = controls::choice(
                    ui,
                    "cfg_flash_bg_kind",
                    cfg.flash.bg_kind,
                    &FlashBackground::ALL.map(|o| (o, o.label())),
                ) {
                    cfg.flash.bg_kind = option;
                    *changed = true;
                }
            },
        );

        Self::row_stacked(
            ui,
            "Effectiveness",
            Some(
                "0% is invisible; 100% is the full effect. For Frosted and Blur this also \
                  scales how strong the blur is.",
            ),
            |ui| {
                let mut pct = (cfg.flash.bg_strength.clamp(0.0, 1.0) * 100.0).round() as i32;
                if ui
                    .add(
                        controls::Slider::new(&mut pct, 0..=100)
                            .custom_formatter(|v, _| format!("{}%", v.round() as i64)),
                    )
                    .changed()
                {
                    cfg.flash.bg_strength = pct as f32 / 100.0;
                    *changed = true;
                }
            },
        );

        Self::row_stacked(
            ui,
            "Padding",
            Some(
                "How far the background reaches beyond the message, on every side. Small hugs \
                  the text; large makes a broad plate of it.",
            ),
            |ui| {
                if ui
                    .add(
                        controls::Slider::new(&mut cfg.flash.bg_padding, 0.0..=200.0).suffix(" px"),
                    )
                    .changed()
                {
                    *changed = true;
                }
            },
        );

        if cfg.flash.bg_kind.samples_desktop() && !crate::underlay::supported() {
            ui.label(
                RichText::new(
                    "While Frosted or Blur is on, the flash is kept out of screenshots and \
                     screen sharing — that is what stops the blur from sampling itself and \
                     smearing. Switch to any other style to be captured again.",
                )
                .font(theme::help_font())
                .color(theme::text_secondary()),
            );
        }
    }

    pub(super) fn sec_flash_anim(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Animation");

        Self::row_stacked(
            ui,
            "Style",
            Some("How the flash arrives — and how it leaves. Each style covers both halves."),
            |ui| {
                controls::combo("flash_anim_combo")
                    .selected_text(cfg.flash.anim.label())
                    .show_ui(ui, |ui| {
                        for anim in FlashAnim::ALL {
                            if controls::pick(ui, &mut cfg.flash.anim, anim, anim.label()).clicked()
                            {
                                *changed = true;
                            }
                        }
                    });
            },
        );

        Self::row_stacked(
            ui,
            "Animation length",
            Some("Short is snappy, long is smooth. Applies to the entry and the exit alike."),
            |ui| {
                if ui
                    .add(
                        controls::Slider::new(&mut cfg.flash.anim_speed_secs, 0.1..=3.0)
                            .suffix(" s")
                            .step_by(0.05),
                    )
                    .changed()
                {
                    *changed = true;
                }
            },
        );
    }

    pub(super) fn sec_flash_behavior(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "On screen");

        Self::row_inline(ui, "Monitor", |ui| {
            let monitors = crate::notch::window::monitor_rects();
            let current = cfg
                .flash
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

            controls::combo("flash_monitor_combo")
                .selected_text(label)
                .show_ui(ui, |ui| {
                    for (i, m) in monitors.iter().enumerate() {
                        let text = format!(
                            "Display {} — {}x{}",
                            i + 1,
                            m.right - m.left,
                            m.bottom - m.top
                        );
                        if controls::pick(ui, &mut cfg.flash.monitor_index, i, text).clicked() {
                            *changed = true;
                        }
                    }
                });
        });

        Self::row_inline(ui, "Always on top", |ui| {
            if ui
                .toggle(&mut cfg.flash.always_on_top, "")
                .on_hover_text("Keep the flash above all open windows")
                .changed()
            {
                *changed = true;
            }
        });

        Self::row_inline(ui, "Click-Through Mode", |ui| {
            if ui
                .toggle(&mut cfg.flash.click_through, "")
                .on_hover_text("Let clicks pass through the flash to whatever is underneath")
                .changed()
            {
                *changed = true;
            }
        });
    }
}
