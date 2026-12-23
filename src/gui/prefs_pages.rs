//! Preferences: app stats, features, the window's own look, general and storage.

use super::*;

impl SettingsApp {
    pub(super) fn page_app_stats(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs(1));

        let stats = crate::stats::snapshot();
        let metrics = [
            ("CPU", stats.cpu_pct, "All processors"),
            ("RAM", stats.ram_pct, "Physical memory"),
            ("GPU", stats.gpu_pct, "Busiest engine across the PC"),
        ];

        Frame::none()
            .fill(theme::surface())
            .stroke(Stroke::new(1.0_f32, theme::divider()))
            .rounding(Rounding::same(14.0))
            .inner_margin(Margin::same(20.0))
            .show(ui, |ui| {
                ui.set_min_height(206.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Your PC")
                                .font(theme::medium(theme::SIZE_HELP))
                                .color(theme::text_secondary()),
                        );
                        ui.label(
                            RichText::new("Whole-system overview")
                                .font(theme::semibold(theme::SIZE_HEADING))
                                .color(theme::text_primary()),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new("Updates every second")
                                .font(theme::medium(theme::SIZE_HELP))
                                .color(theme::text_secondary()),
                        );
                        ui.add_space(7.0);
                        let (dot_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
                        ui.painter()
                            .circle_filled(dot_rect.center(), 3.5, theme::accent());
                    });
                });

                ui.add_space(16.0);
                ui.columns(3, |columns| {
                    for (column, (label, value, hint)) in columns.iter_mut().zip(metrics) {
                        column.label(
                            RichText::new(label)
                                .font(theme::medium(theme::SIZE_HELP))
                                .color(theme::text_secondary()),
                        );
                        let sample = value;
                        let rendered_value = sample
                            .map(|pct| format!("{pct:.0}%"))
                            .unwrap_or_else(|| "—".to_string());
                        column.label(
                            RichText::new(rendered_value)
                                .font(egui::FontId::new(29.0, egui::FontFamily::Monospace))
                                .strong()
                                .color(theme::text_primary()),
                        );
                        column.add_space(2.0);
                        column.label(
                            RichText::new(hint)
                                .font(theme::help_font())
                                .color(theme::text_secondary()),
                        );
                        if let Some(pct) = sample {
                            column.add_space(8.0);
                            column.add(
                                egui::ProgressBar::new(pct / 100.0)
                                    .desired_width(column.available_width()),
                            );
                        } else {
                            column.add_space(11.0);
                            column.label(
                                RichText::new("Waiting for sample")
                                    .font(theme::help_font())
                                    .color(theme::text_tertiary()),
                            );
                        }
                    }
                });

                ui.add_space(13.0);
                ui.separator();
                ui.add_space(5.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("Memory")
                            .font(theme::medium(theme::SIZE_HELP))
                            .color(theme::text_secondary()),
                    );
                    let memory = if stats.ram_total > 0 {
                        format!(
                            "{} of {}",
                            crate::stats::format_bytes(stats.ram_used),
                            crate::stats::format_bytes(stats.ram_total)
                        )
                    } else {
                        "—".to_string()
                    };
                    ui.label(
                        RichText::new(memory)
                            .font(egui::FontId::monospace(12.0))
                            .color(theme::text_primary()),
                    );
                    ui.add_space(18.0);
                    ui.label(
                        RichText::new("Power")
                            .font(theme::medium(theme::SIZE_HELP))
                            .color(theme::text_secondary()),
                    );
                    ui.label(
                        RichText::new(stats.power_value())
                            .font(egui::FontId::monospace(12.0))
                            .color(theme::text_primary()),
                    );
                    ui.label(
                        RichText::new(format!("· {}", stats.power_hint()))
                            .font(theme::help_font())
                            .color(theme::text_secondary()),
                    );
                });
            });

        ui.add_space(20.0);
        Self::section_title(ui, "When the notch closes");
        let mut default_stats =
            cx.cfg.notch.default_collapsed == crate::config::CollapsedMode::Stats;
        if ui
            .toggle(&mut default_stats, "Rest on Stats when the notch closes")
            .changed()
        {
            cx.cfg.notch.set_stats_default(default_stats);
            *cx.changed = true;
        }
        ui.label(
            RichText::new(
                "CPU and memory cover the entire PC. GPU is the busiest physical engine after combining its process readings.",
            )
            .font(theme::help_font())
            .color(theme::text_secondary()),
        );
    }

    /// A feature's on/off row: its name, an optional line saying what it is,
    /// and a switch on the right. Returns whether the switch moved.
    pub(super) fn feature_switch(
        ui: &mut egui::Ui,
        name: &str,
        about: Option<&str>,
        on: &mut bool,
    ) -> bool {
        let mut changed = false;
        Self::setting_row(ui, name, about, 40., 12., |ui| {
            changed = ui.toggle(on, "").changed();
        });
        changed
    }

    // Indices 0 through 2 belong to the three notch shortcuts.
    pub(super) const SWIPE_KEY: usize = 3;
    /// The custom key row is open but not listening yet.
    pub(super) const SWIPE_KEY_READY: usize = 4;

    pub(super) fn editing_swipe_key(recording: Option<usize>) -> bool {
        matches!(recording, Some(Self::SWIPE_KEY | Self::SWIPE_KEY_READY))
    }

    pub(super) fn tab_settings_features(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        let cfg = &mut *cx.cfg;
        let mut changed = Self::feature_switch(ui, "Notch", None, &mut cfg.notch.enabled);
        changed |= Self::feature_switch(ui, "Banner", Some(BANNER_BLURB), &mut cfg.overlay_enabled);
        changed |= Self::feature_switch(ui, "Flash", Some(FLASH_BLURB), &mut cfg.flash.enabled);
        let dock_new =
            !cfg.settings_window.dock_features_seen || slots::NEW_SWITCHES.get(ui.ctx()).is_some();
        let swipe_new =
            !cfg.settings_window.window_swipe_seen || slots::NEW_SWIPE.get(ui.ctx()).is_some();
        let switches = [
            ("Dock", "Replace the Windows taskbar with Start, pins and open apps.",
                &mut cfg.dock.enabled, dock_new, slots::SWITCHES_IN_VIEW),
            ("Control Center", "Open quick controls, tray apps and notifications from Venu’s tray menu or the Dock clock.",
                &mut cfg.control_center, dock_new, slots::SWITCHES_IN_VIEW),
            ("Switch Windows", "Browse recent windows across screens. Release the key to switch or press Esc to cancel.",
                &mut cfg.window_swipe, swipe_new, slots::SWIPE_IN_VIEW),
        ];
        for (title, help, on, show_new, seen) in switches {
            let width = if show_new { 88. } else { 40. };
            Self::setting_row(ui, title, Some(help), width, 12., |ui| {
                let toggle = ui.toggle(on, "");
                changed |= toggle.changed();
                if show_new {
                    Self::new_badge(ui.painter(), toggle.rect.left_center() - Vec2::new(19., 2.));
                    seen.set(ui.ctx(), ui.is_rect_visible(toggle.rect));
                }
            });
        }
        *cx.changed |= changed;
    }

    pub(super) fn control_center_preview(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        super::feature_preview::center_tabs(ui);
        ui.add_space(8.);
        ui.label(RichText::new(if cx.cfg.dock.enabled && cx.cfg.dock.tray {
            "Open Control Center from the Dock clock or Venu’s tray menu. This preview uses sample data."
        } else {
            "Right-click Venu in the Windows tray and choose Open Control Center. This preview uses sample data."
        }).size(theme::SIZE_HELP).color(theme::text_secondary()));
    }

    pub(super) fn window_swipe_controls(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        use crate::swipe::Trigger;
        let cfg = &mut *cx.cfg;
        let mut changed = false;
        let help = match cfg.swipe_trigger {
            Trigger::Swipe => {
                "Move left for the last window or right for older windows. No click needed."
            }
            Trigger::Scroll => "Scroll up to move left or down to move right.",
        };
        Self::row_select(ui, "Mouse gesture", Some(help), |ui| {
            if let Some(value) = controls::choice(
                ui,
                "swipe_trigger",
                cfg.swipe_trigger,
                &[
                    (Trigger::Swipe, "Swipe mouse"),
                    (Trigger::Scroll, "Scroll mouse"),
                ],
            ) {
                cfg.swipe_trigger = value;
                changed = true;
            }
        });
        let listening = *cx.recording_hotkey == Some(Self::SWIPE_KEY);
        let editing_key = Self::editing_swipe_key(*cx.recording_hotkey);
        let presets = [
            "Alt",
            "Ctrl",
            "Shift",
            "Ctrl + Alt",
            "Ctrl + Shift",
            "Alt + Shift",
        ];
        let selected = presets.iter().position(|k| *k == cfg.swipe_key);
        use crate::swipe::side;
        let help = if listening {
            "Press a letter, number, function key or side mouse button. Esc cancels."
        } else if editing_key {
            "Click the button, then press the key or side mouse button you want."
        } else if [side::BACK, side::FORWARD].contains(&cfg.swipe_key.as_str()) {
            "Hold the button to browse windows. A quick tap still works as usual."
        } else if selected.is_none() {
            "The active app may also type this key or run its shortcut."
        } else {
            "Choose a key to hold while you browse windows."
        };
        Self::row_select(ui, "Hold key", Some(help), |ui| {
            if editing_key {
                // Laid out from the right, so Cancel stays put as the other
                // label changes.
                let cancel = controls::button(ui, "Cancel");
                let text = if listening {
                    "Press a key…"
                } else {
                    "Click to set"
                };
                let button = ui.add(controls::Btn::new(text).selected(listening));
                if cancel.clicked() {
                    *cx.recording_hotkey = None;
                    return;
                }
                if button.clicked() {
                    *cx.recording_hotkey = Some(if listening {
                        Self::SWIPE_KEY_READY
                    } else {
                        Self::SWIPE_KEY
                    });
                    return;
                }
                if !listening {
                    return;
                }
                // The dropdown returns focus to its trigger on keyboard
                // selection. Only an active editor should take the next key.
                let typing = ui
                    .memory(|m| m.focused())
                    .is_some_and(|id| egui::TextEdit::load_state(ui.ctx(), id).is_some());
                let on_buttons = cancel.contains_pointer() || button.contains_pointer();
                // A click elsewhere stops listening but keeps the row open.
                if typing
                    || ui.input(|i| {
                        !i.focused
                            || i.key_pressed(egui::Key::Tab)
                            || (!on_buttons
                                && [
                                    egui::PointerButton::Primary,
                                    egui::PointerButton::Secondary,
                                    egui::PointerButton::Middle,
                                ]
                                .into_iter()
                                .any(|b| i.pointer.button_pressed(b)))
                    })
                {
                    *cx.recording_hotkey = Some(Self::SWIPE_KEY_READY);
                    return;
                }
                let pressed = ui.input(|i| {
                    i.events.iter().find_map(|event| match event {
                        egui::Event::Key {
                            key,
                            pressed: true,
                            repeat: false,
                            ..
                        } => Some(key.name()),
                        egui::Event::PointerButton {
                            button: egui::PointerButton::Extra1,
                            pressed: true,
                            ..
                        } => Some(side::BACK),
                        egui::Event::PointerButton {
                            button: egui::PointerButton::Extra2,
                            pressed: true,
                            ..
                        } => Some(side::FORWARD),
                        _ => None,
                    })
                });
                if let Some(name) = pressed {
                    if name == egui::Key::Escape.name() {
                        *cx.recording_hotkey = None;
                    } else if crate::swipe::custom_key(name).is_some() {
                        cfg.swipe_key = name.to_owned();
                        *cx.recording_hotkey = None;
                        changed = true;
                    }
                }
            } else {
                let shown = cfg.swipe_key.clone();
                controls::combo("window_swipe_key")
                    .selected_text(RichText::new(shown).font(theme::medium(theme::SIZE_LABEL)))
                    .width(controls::DROPDOWN_WIDTH)
                    .show_ui(ui, |ui| {
                        let mut current = selected;
                        for (index, label) in presets.iter().enumerate() {
                            if controls::pick(ui, &mut current, Some(index), *label).changed() {
                                cfg.swipe_key = label.to_string();
                                changed = true;
                            }
                        }
                        if controls::pick(ui, &mut current, None, "Custom key…").clicked() {
                            *cx.recording_hotkey = Some(Self::SWIPE_KEY_READY);
                        }
                    });
            }
        });
        if Self::editing_swipe_key(*cx.recording_hotkey) {
            slots::SWIPE_RECORDING.set(ui.ctx(), ());
        }
        let (value, help) = match cfg.swipe_trigger {
            Trigger::Swipe => (
                &mut cfg.swipe_sensitivity,
                "Lower values require more mouse movement per window. 100% is the original speed.",
            ),
            Trigger::Scroll => (
                &mut cfg.scroll_sensitivity,
                "At 50%, two notches move one window. Above 100%, quick scrolling moves faster.",
            ),
        };
        Self::row_slider(ui, "Sensitivity", Some(help), |ui| {
            changed |= ui
                .add(
                    controls::Slider::new(value, crate::swipe::SENSITIVITY)
                        .step_by(5.)
                        .suffix("%"),
                )
                .changed();
        });
        use crate::swipe::Background;
        Self::row_select(
            ui,
            "Background",
            Some("Choose what appears behind the window previews."),
            |ui| {
                if let Some(value) = controls::choice(
                    ui,
                    "switch_background",
                    cfg.switch_background,
                    &[
                        (Background::Frosted, "Frosted glass"),
                        (Background::Tint, "Transparent tint"),
                        (Background::None, "None"),
                        (Background::Solid, "Solid"),
                    ],
                ) {
                    cfg.switch_background = value;
                    changed = true;
                }
            },
        );
        changed |= Self::feature_switch(ui,"Show activation hint",
            Some("Show a hint beside the pointer after holding the key for 300 ms. You can start moving or scrolling immediately."),
            &mut cfg.switch_hint);
        *cx.changed |= changed;
    }

    pub(super) fn dock_appearance(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        let d = &mut cx.cfg.dock;
        let mut changed = false;
        changed |= Self::feature_switch(
            ui,
            "Clock and system tray",
            Some("Show the time, date and system tray. Clicks open Windows panels when Control Center is off."),
            &mut d.tray,
        );
        use crate::dock::{GenieMode, Spacing};
        if d.tray {
            Self::row_slider(ui, "Clock text", Some("Resize the time and date."), |ui| {
                changed |= ui
                    .add(controls::Slider::new(&mut d.clock_scale, 60..=120).suffix("%"))
                    .changed();
            });
            Self::row_slider(
                ui,
                "Tray icons",
                Some("Resize the network, sound and battery symbols."),
                |ui| {
                    changed |= ui
                        .add(controls::Slider::new(&mut d.icon_scale, 60..=120).suffix("%"))
                        .changed();
                },
            );
        }
        Self::row_select(
            ui,
            "Genie",
            Some("Choose how windows move into and out of the Dock."),
            |ui| {
                if let Some(value) = controls::choice(
                    ui,
                    "dock_genie",
                    d.genie,
                    &[
                        (GenieMode::Instant, "Instant"),
                        (GenieMode::Quick, "Quick Genie"),
                        (GenieMode::MacDock, "MacDock Genie"),
                    ],
                ) {
                    d.genie = value;
                    changed = true;
                }
            },
        );
        changed |= Self::feature_switch(
            ui,
            "Window previews",
            Some("Hover over a running app to see a snapshot of its window."),
            &mut d.previews,
        );
        Self::row_slider(ui, "Icon size", None, |ui| {
            changed |= ui
                .add(controls::Slider::new(&mut d.size, 32..=72).suffix(" px"))
                .changed();
        });
        Self::row_select(
            ui,
            "Icon spacing",
            Some("Adjust the gaps in both the Dock and the system tray."),
            |ui| {
                if let Some(value) = controls::choice(
                    ui,
                    "dock_spacing",
                    d.spacing,
                    &[
                        (Spacing::Compact, "Compact"),
                        (Spacing::Standard, "Standard"),
                        (Spacing::Spacious, "Spacious"),
                    ],
                ) {
                    d.spacing = value;
                    changed = true;
                }
            },
        );
        Self::row_slider(
            ui,
            "Space below the Dock",
            Some("Lift the Dock and the tray off the bottom edge of the screen. At 0 they sit on the edge."),
            |ui| {
                changed |= ui
                    .add(controls::Slider::new(&mut d.bottom_gap, 0..=24).suffix(" px"))
                    .changed();
            },
        );
        Self::row_slider(
            ui,
            "Space around icons",
            Some("Room above and below the icons. The Dock keeps its height, so more space makes the icons smaller."),
            |ui| {
                changed |= ui
                    .add(
                        controls::Slider::new(
                            &mut d.padding,
                            crate::dock::PADDING_MIN..=crate::dock::PADDING_MAX,
                        )
                        .suffix("%"),
                    )
                    .changed();
            },
        );
        Self::row_slider(ui, "Glass opacity", None, |ui| {
            changed |= ui
                .add(controls::Slider::new(&mut d.opacity, 18..=90).suffix("%"))
                .changed();
        });
        Self::row_slider(ui, "Roundedness", None, |ui| {
            changed |= ui
                .add(controls::Slider::new(&mut d.roundness, 0..=100).suffix("%"))
                .changed();
        });
        changed |= Self::feature_switch(
            ui,
            "Icon backgrounds",
            Some("Frame each icon in glass that matches the Dock."),
            &mut d.icon_backgrounds,
        );
        changed |= Self::feature_switch(
            ui,
            "Christmas theme",
            Some("Add a dusting of snow along the top of the Dock."),
            &mut d.christmas,
        );
        ui.label(
            RichText::new("Click to open, minimize or restore an app. Right-click for its menu.")
                .size(theme::SIZE_HELP)
                .color(theme::text_secondary()),
        );

        *cx.changed |= changed;
    }

    pub(super) fn dock_pins(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        let d = &mut cx.cfg.dock;
        let mut changed = Self::feature_switch(
            ui, "Lock Dock", Some("Prevent dragging items and dropping files on the Dock. You can still edit pins here."), &mut d.locked,
        );
        ui.horizontal_wrapped(|ui| {
            if controls::button(ui, "Pin apps or files…").clicked() {
                for path in filedlg::pick_files("Pin to Dock") {
                    changed |= d.pin(path);
                }
            }
            if controls::button(ui, "Pin folder…").clicked() {
                if let Some(path) = filedlg::pick_folder("Pin a folder to the Dock") {
                    changed |= d.pin(path);
                }
            }
            if controls::button(ui, "Add separator").clicked() {
                d.pins.push(None);
                changed = true;
            }
        });
        ui.label(
                RichText::new(if d.locked {
                    "You can also unlock the Dock from its right-click menu."
                } else {
                    "Drag within the pinned or running section to reorder. Drop files and folders to pin them."
                })
                    .size(theme::SIZE_HELP)
                    .color(theme::text_secondary()),
            );
        let mut remove = None;
        let mut swap = None;
        for (i, pin) in d.pins.iter().enumerate() {
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    if ui.add(controls::Btn::new("Remove").small()).clicked() {
                        remove = Some(i);
                    }
                    if i > 0 && ui.add(controls::Btn::new("Up").small()).clicked() {
                        swap = Some((i, i - 1));
                    }
                    if i + 1 < d.pins.len() && ui.add(controls::Btn::new("Down").small()).clicked()
                    {
                        swap = Some((i, i + 1));
                    }
                    ui.label(egui::RichText::new(
                        pin.as_deref()
                            .map(crate::notch::shelf::display_name)
                            .unwrap_or_else(|| "Separator".into()),
                    ))
                    .on_hover_text(pin.as_deref().unwrap_or("Separator"));
                })
            });
        }
        ui.add_space(12.);
        ui.label(RichText::new("Windows taskbar").font(theme::semibold(theme::SIZE_HEADING)));
        ui.label(RichText::new("These pins follow Windows. Choose Keep in Venu to keep one even after you unpin it in Windows.").size(theme::SIZE_HELP).color(theme::text_secondary()));
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs(1));
        let windows = crate::dock::windows_pins();
        if windows.is_empty() {
            ui.label(
                RichText::new("No additional Windows pins to show.")
                    .size(theme::SIZE_HELP)
                    .color(theme::text_secondary()),
            );
        }
        for (path, name) in windows {
            ui.push_id(&path, |ui| {
                ui.horizontal(|ui| {
                    if ui.add(controls::Btn::new("Keep in Venu").small()).clicked() {
                        if let Some(saved) = crate::dock::keep_pin(&path) {
                            changed |= d.pin(saved);
                        }
                    }
                    ui.label(name).on_hover_text(&path);
                })
            });
        }
        ui.add_space(12.);
        ui.collapsing("Dock credits", |ui| {
            ui.label(include_str!("../../THIRD_PARTY_NOTICES.md"));
        });
        if let Some(i) = remove {
            d.remove_pin(i);
            changed = true;
        }
        if let Some((a, b)) = swap {
            d.pins.swap(a, b);
            changed = true;
        }
        if changed {
            *cx.changed = true;
        }
    }

    pub(super) fn tab_settings_appearance(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        let win = &mut cx.cfg.settings_window;

        Self::row_select(
            ui,
            "Settings theme",
            Some("Changes this window only. The notch keeps its own colours."),
            |ui| {
                let options: Vec<(SettingsTheme, &str)> =
                    SettingsTheme::ALL.iter().map(|t| (*t, t.label())).collect();
                if let Some(picked) = controls::choice(ui, "settings_theme", win.theme, &options) {
                    win.theme = picked;
                    *cx.changed = true;
                }
            },
        );

        // Swatches beside the label, or under it in a narrow column. The row
        // lays out right to left, so the picker comes first and the swatches
        // run in reverse.
        Self::swatch_row(ui, "Settings accent colour", |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if color_picker::color_picker_button(ui, "Custom accent", &mut win.accent).changed() {
                win.accent[3] = 1.0;
                *cx.changed = true;
            }
            ui.add_space(4.0);
            for preset in ACCENT_PRESETS.iter().rev() {
                if Self::accent_dot(ui, *preset, win.accent == *preset).clicked() {
                    win.accent = *preset;
                    *cx.changed = true;
                }
            }
        });

        // Opaque themes have no glass, so the strength would do nothing.
        // The saved value stays put for when glass comes back.
        if win.theme != SettingsTheme::GlassTint {
            return;
        }
        Self::row_slider(
            ui,
            "Glass strength",
            Some("Lower lets more of your desktop show through this window."),
            |ui| {
                let mut pct = (win.glass * 100.0).round();
                let floor = (crate::config::SettingsWindowConfig::MIN_GLASS * 100.0).round();
                if ui
                    .add(
                        controls::Slider::new(&mut pct, floor..=100.0)
                            .fixed_decimals(0)
                            .suffix("%"),
                    )
                    .changed()
                {
                    win.glass = pct / 100.0;
                    *cx.changed = true;
                }
            },
        );
    }

    pub(super) fn tab_settings_general(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        let win = &mut cx.cfg.settings_window;
        Self::row_inline(ui, "Pin Settings above other windows", |ui| {
            // The window level follows in render_settings.
            if ui
                .toggle(&mut win.pinned, "")
                .on_hover_text("Keep Settings above other windows")
                .changed()
            {
                *cx.changed = true;
            }
        });

        Self::row_inline(ui, "Settings view", |ui| {
            if let Some(to) = controls::choice(ui, "settings_view", win.view, &VIEW_OPTIONS) {
                switch_view_request(ui.ctx(), to);
            }
        });
        Self::row_inline(ui, "Interaction sounds", |ui| {
            if ui.toggle(&mut win.interaction_sounds, "").changed() {
                *cx.changed = true;
            }
        });
        Self::row_inline(ui, "Reduce motion", |ui| {
            if ui
                .toggle(&mut win.reduce_motion, "")
                .on_hover_text("Fades instead of moving. Windows' own setting also applies.")
                .changed()
            {
                *cx.changed = true;
            }
        });
        Self::row_inline(ui, "What’s new", |ui| {
            if controls::small_button(ui, "Open").clicked() {
                slots::OPEN_NEWS.set(ui.ctx(), ());
            }
        });

        let store = crate::autostart::managed_by_windows();
        // Why the last request did not stick, kept until the next one.
        let note_id = egui::Id::new("startup_note");
        Self::setting_row(
            ui,
            "Start with Windows",
            Some("Venu starts quietly in the tray when you sign in."),
            40.,
            12.,
            |ui| {
                let mut enabled = cx.cfg.launch_on_startup;
                let check = ui.toggle(&mut enabled, "").on_hover_text(if store {
                    "Uses the Store app's Windows startup task"
                } else {
                    "Registers venu.exe under your user's Run key, no admin rights needed"
                });
                if check.changed() {
                    let result = if enabled {
                        crate::autostart::enable()
                    } else {
                        crate::autostart::disable().map(|()| crate::autostart::StartupState::Off)
                    };
                    let note = match result {
                        Ok(state) => {
                            cx.cfg.launch_on_startup = state.is_on();
                            *cx.changed = true;
                            match state {
                            crate::autostart::StartupState::BlockedByUser => Some(
                                "Venu is switched off in Windows Settings \u{203A} Apps \u{203A} \
                                 Startup. Switch it on there; Venu will not override your choice.",
                            ),
                            crate::autostart::StartupState::BlockedByPolicy => {
                                Some("Your organisation's policy controls startup apps on this PC.")
                            }
                            _ => None,
                        }
                        }
                        Err(e) => {
                            eprintln!("[settings] autostart toggle failed: {e}");
                            Some("Windows did not accept the change. Try again, or use Settings \u{203A} Apps \u{203A} Startup.")
                        }
                    };
                    ui.ctx().data_mut(|d| match note {
                        Some(text) => d.insert_temp(note_id, text.to_owned()),
                        None => d.remove::<String>(note_id),
                    });
                }
            },
        );
        if let Some(text) = ui.ctx().data(|d| d.get_temp::<String>(note_id)) {
            ui.label(
                RichText::new(text)
                    .font(theme::help_font())
                    .color(Color32::from_rgb(244, 160, 92)),
            );
        }
        if cx.cfg.launch_on_startup && !store {
            if let Some(cmd) = crate::autostart::registered_command() {
                ui.label(
                    RichText::new(cmd)
                        .font(theme::help_font())
                        .color(theme::text_tertiary()),
                );
            }
        }

        Self::update_rows(ui, cx);
    }

    /// Preferences › General: the Updates row, whose one button follows the
    /// check and install, and the daily-check switch. Every request runs on
    /// the update worker; this only reads its status.
    fn update_rows(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        use crate::updates::{self, InstallKind, Status};

        if updates::kind() == InstallKind::Store {
            Self::setting_row(
                ui,
                "Updates",
                Some("Venu updates through the Microsoft Store."),
                0.,
                12.,
                |_| {},
            );
            return;
        }
        let current = updates::current_version();
        let status = updates::status();
        let offer = match &status {
            Status::Available(o) | Status::Downloading(o, _) => Some(o),
            Status::Failed { offer, .. } => offer.as_ref(),
            _ => None,
        };
        // Whether Update can install here, or only point at GitHub.
        let installs = offer.is_some_and(|o| o.asset.is_some()) && updates::can_self_update();
        let help = match (&status, offer) {
            (Status::UpToDate, _) => format!("Venu {current} is the latest version."),
            (_, Some(o)) if installs => {
                format!(
                    "Venu {} is ready to install. Venu restarts to finish.",
                    o.version
                )
            }
            (_, Some(o)) => format!("Venu {} is out. Get it from GitHub.", o.version),
            _ => format!("You have Venu {current}."),
        };
        let wide = matches!(status, Status::Available(_)) && installs;
        Self::setting_row(
            ui,
            "Updates",
            Some(&help),
            if wide { 240. } else { 170. },
            12.,
            |ui| match &status {
                Status::Checking => {
                    ui.add(controls::Btn::new("Checking…").busy(true));
                }
                Status::Downloading(_, pct) => {
                    ui.add(controls::Btn::new(format!("Downloading… {pct}%")).busy(true));
                }
                Status::Restarting => {
                    ui.add(controls::Btn::new("Restarting…").busy(true));
                }
                Status::Available(o) if installs => {
                    if ui
                        .add(controls::Btn::new(format!("Update to {}", o.version)).primary())
                        .clicked()
                    {
                        updates::install();
                    }
                    if ui
                        .add(controls::Btn::new("Release notes").ghost().small())
                        .clicked()
                    {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(&o.page));
                    }
                }
                Status::Available(o) | Status::Failed { offer: Some(o), .. } if !installs => {
                    if ui
                        .add(controls::Btn::new(format!("Get {}", o.version)).primary())
                        .clicked()
                    {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(&o.page));
                    }
                }
                Status::Failed { offer, .. } => {
                    if controls::button(ui, "Try again").clicked() {
                        if offer.is_some() {
                            updates::install();
                        } else {
                            updates::check_now();
                        }
                    }
                }
                _ => {
                    if controls::button(ui, "Check for updates").clicked() {
                        updates::check_now();
                    }
                }
            },
        );
        if let Status::Failed { message, .. } = &status {
            ui.label(
                RichText::new(message)
                    .font(theme::help_font())
                    .color(Color32::from_rgb(244, 160, 92)),
            );
        }

        Self::setting_row(
            ui,
            "Check automatically",
            Some("Looks for a new version once a day. Nothing installs until you press Update."),
            40.,
            12.,
            |ui| {
                if ui.toggle(&mut cx.cfg.check_for_updates, "").changed() {
                    *cx.changed = true;
                }
            },
        );
    }

    pub(super) fn tab_prefs_storage(ui: &mut egui::Ui, _cx: &mut PageCtx<'_>) {
        ui.label(
            RichText::new("Saved here as soon as you change anything.")
                .font(theme::help_font())
                .color(theme::text_secondary()),
        );
        ui.add_space(8.0);

        let path = AppConfig::config_path();
        let shown = path.display().to_string();
        let mut readonly = shown.as_str();
        // Right to left: the button takes its width first and the path
        // fills what is left, so the row never runs past the card.
        let row = Vec2::new(ui.available_width(), 32.0);
        ui.allocate_ui_with_layout(row, egui::Layout::right_to_left(Align::Center), |ui| {
            if ui
                .add(controls::Btn::new("Copy path"))
                .on_hover_text("Copy the settings file path to the clipboard")
                .clicked()
            {
                ui.ctx().copy_text(shown.clone());
            }
            // `desired_width` is the text width; the margin is added on top.
            let margin = controls::FIELD_MARGIN;
            ui.add(
                controls::field(&mut readonly)
                    .desired_width(ui.available_width() - margin.left - margin.right)
                    .vertical_align(Align::Center)
                    .font(egui::FontId::proportional(theme::SIZE_HELP)),
            );
        });
    }
}

impl SettingsApp {
    /// How smoothly the overlays animate: match the screen (the default), a
    /// custom rate up to the screen's, and a 60 fps battery cap over both.
    pub(super) fn tab_settings_animation(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        use crate::config::{FrameRateConfig, FrameRateMode};

        let screen =
            FrameRateConfig::screen_fps(crate::frame_rate::screen_hz(cx.cfg.notch.monitor_index));
        let rate = &mut cx.cfg.frame_rate;

        let match_label = format!("Match screen ({screen} Hz)");
        let options = [
            (FrameRateMode::MatchScreen, match_label.as_str()),
            (FrameRateMode::Custom, "Custom"),
        ];
        let help = format!(
            "How often the notch, banner and flash redraw while they move. Now {} fps.",
            rate.target_fps(screen)
        );
        Self::row_select(ui, "Frame rate", Some(&help), |ui| {
            if let Some(mode) = controls::choice(ui, "frame_rate_mode", rate.mode, &options) {
                if mode != rate.mode {
                    rate.mode = mode;
                    *cx.changed = true;
                }
            }
        });

        if rate.mode == FrameRateMode::Custom {
            let help = format!(
                "From {} fps up to your screen's {screen} Hz. Higher looks smoother and uses more power.",
                FrameRateConfig::MIN_FPS
            );
            Self::row_slider(ui, "Custom rate", Some(&help), |ui| {
                // Shown within this screen's range. The saved value is kept
                // as chosen, so a faster screen later gets it back.
                let mut fps = rate.custom_fps.clamp(FrameRateConfig::MIN_FPS, screen);
                if ui
                    .add(
                        controls::Slider::new(&mut fps, FrameRateConfig::MIN_FPS..=screen)
                            .suffix(" fps"),
                    )
                    .changed()
                {
                    rate.custom_fps = fps;
                    *cx.changed = true;
                }
            });
        }

        Self::setting_row(
            ui,
            "Save battery",
            Some("Limits animation to 60 fps, whichever rate is chosen above."),
            40.,
            12.,
            |ui| {
                if ui.toggle(&mut rate.save_battery, "").changed() {
                    *cx.changed = true;
                }
            },
        );
    }
}
