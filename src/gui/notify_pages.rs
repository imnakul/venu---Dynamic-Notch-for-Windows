//! Notification sections: general, Windows access, apps, colours, alerts and integration.

use super::*;

impl SettingsApp {
    pub(super) fn sec_notif_general(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Notifications");
        if ui
            .toggle(
                &mut cfg.notch.notifications.enabled,
                "Show notifications in the notch",
            )
            .changed()
        {
            *changed = true;
        }
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "When an app you allow sends a notification, the notch opens into a short alert \
                 with a glowing border, then settles back. Click the alert to read it in full.",
            )
            .font(theme::help_font())
            .color(theme::text_secondary()),
        );
    }

    /// Windows Notification Center: every app's toasts, through Windows' own
    /// listener. Only the Microsoft Store build has the package identity the
    /// API needs, so the portable build explains that instead of offering a
    /// button that cannot work.
    pub(super) fn sec_notif_windows(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        Self::section_title(ui, "Windows notifications");
        let packaged = crate::native_notifications::has_package_identity();
        ui.label(
            RichText::new(if packaged {
                "Show recent notifications from every Windows app in the notch. Windows asks \
                 for your permission first."
            } else {
                "Showing notifications from every Windows app needs the Microsoft Store \
                 version of Venu: Windows only lets packaged apps read the notification \
                 center. This build still shows alerts from the apps and tools above."
            })
            .font(theme::help_font())
            .color(theme::text_secondary()),
        );
        if !packaged {
            return;
        }
        ui.add_space(8.0);
        Self::row_inline(ui, "Access", |ui| {
            ui.label(
                RichText::new(crate::native_notifications::status_label())
                    .size(12.0)
                    .color(theme::text_primary()),
            );
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if cx.cfg.notch.notifications.windows_listener_enabled
                && ui.add(controls::Btn::new("Disconnect").danger()).clicked()
            {
                cx.cfg.notch.notifications.windows_listener_enabled = false;
                *cx.changed = true;
                *cx.native_notification_action = Some(NativeNotificationAction::Disconnect);
            }
            if !crate::native_notifications::is_connected()
                && controls::button(ui, "Connect Windows notifications…").clicked()
            {
                *cx.native_notification_action = Some(NativeNotificationAction::Connect);
            }
        });
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "Venu keeps the latest four in memory for this session only. Clearing them in \
                 the notch does not remove anything from Windows, and nothing is saved to disk.",
            )
            .font(theme::help_font())
            .color(theme::text_tertiary()),
        );
    }

    /// Names offered as one-click additions to the allowed apps.
    const SUGGESTED_APPS: [&'static str; 8] = [
        "Claude",
        "Codex",
        "Antigravity",
        "Cursor",
        "VS Code",
        "Terminal",
        "Slack",
        "Discord",
    ];

    pub(super) fn sec_notif_apps(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Allowed apps");
        ui.label(
            RichText::new(
                "Only these apps can open the notch. Leave the list empty to let every app \
                 through.",
            )
            .font(theme::help_font())
            .color(theme::text_secondary()),
        );
        ui.add_space(10.0);

        let notes = &mut cfg.notch.notifications;
        let mut edited = false;

        // The current list, as removable chips.
        let mut remove = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            if notes.allowed_apps.is_empty() {
                ui.label(
                    RichText::new("Every app is allowed")
                        .size(12.0)
                        .color(theme::text_tertiary()),
                );
            }
            for (i, app) in notes.allowed_apps.iter().enumerate() {
                let color = notes.get_app_color(app);
                if Self::app_chip(ui, app, color) {
                    remove = Some(i);
                }
            }
        });
        if let Some(i) = remove {
            notes.allowed_apps.remove(i);
            edited = true;
        }

        // Add by name.
        ui.add_space(10.0);
        let id = egui::Id::new("notif_add_app");
        let mut name = ui.data_mut(|d| d.get_temp::<String>(id).unwrap_or_default());
        // Right to left, so the field fills only what the button leaves.
        // One row tall: a bare `with_layout` would take every pixel left on
        // the page and centre the field in it.
        let row = Vec2::new(ui.available_width(), 32.0);
        ui.allocate_ui_with_layout(row, egui::Layout::right_to_left(Align::Center), |ui| {
            let add = controls::button(ui, "Add").clicked();
            let margin = controls::FIELD_MARGIN;
            let field = ui.add(
                controls::field(&mut name)
                    .hint_text(
                        RichText::new("App name, as it appears in its notifications")
                            .color(theme::text_tertiary()),
                    )
                    .desired_width(ui.available_width() - margin.left - margin.right),
            );
            let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (add || entered) && !name.trim().is_empty() {
                let new = name.trim().to_owned();
                if !notes
                    .allowed_apps
                    .iter()
                    .any(|a| a.eq_ignore_ascii_case(&new))
                {
                    notes.allowed_apps.push(new);
                    edited = true;
                }
                name.clear();
            }
        });
        ui.data_mut(|d| d.insert_temp(id, name));

        // Suggestions not yet on the list.
        let missing: Vec<&str> = Self::SUGGESTED_APPS
            .into_iter()
            .filter(|s| !notes.allowed_apps.iter().any(|a| a.eq_ignore_ascii_case(s)))
            .collect();
        if !missing.is_empty() {
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                ui.label(
                    RichText::new("Suggestions")
                        .font(theme::help_font())
                        .color(theme::text_tertiary()),
                );
                for app in missing {
                    if controls::small_button(ui, format!("+ {app}")).clicked() {
                        notes.allowed_apps.push(app.to_owned());
                        edited = true;
                    }
                }
            });
        }

        if edited {
            crate::notch::notify::update_server_allowed_apps(notes.allowed_apps.clone());
            *changed = true;
        }
    }

    /// A removable chip for one allowed app. Returns true when its remove
    /// button was clicked.
    pub(super) fn app_chip(ui: &mut egui::Ui, name: &str, color: [f32; 4]) -> bool {
        let galley = ui.painter().layout_no_wrap(
            name.to_owned(),
            egui::FontId::proportional(12.0),
            theme::text_primary(),
        );
        let size = Vec2::new(galley.size().x + 48.0, 26.0);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        ui.painter().rect(
            rect,
            Rounding::same(13.0),
            theme::surface_hover(),
            Stroke::new(1.0, theme::divider()),
        );
        let dot = Color32::from_rgb(
            (color[0] * 255.0) as u8,
            (color[1] * 255.0) as u8,
            (color[2] * 255.0) as u8,
        );
        ui.painter()
            .circle_filled(rect.left_center() + Vec2::new(13.0, 0.0), 4.0, dot);
        ui.painter().galley(
            egui::pos2(rect.left() + 23.0, rect.center().y - galley.size().y * 0.5),
            galley,
            theme::text_primary(),
        );
        let x = Rect::from_center_size(
            rect.right_center() - Vec2::new(13.0, 0.0),
            Vec2::splat(18.0),
        );
        let response = ui
            .interact(x, ui.id().with(("chip_remove", name)), Sense::click())
            .on_hover_text(format!("Stop allowing {name}"));
        if response.hovered() {
            ui.painter()
                .circle_filled(x.center(), 9.0, theme::surface_active());
        }
        paint_glyph(
            ui.painter(),
            Glyph::Close,
            x.center(),
            theme::text_secondary(),
        );
        response.clicked()
    }

    pub(super) fn sec_notif_colors(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "App colours");
        ui.label(
            RichText::new("The badge and glowing border each app's alerts wear.")
                .font(theme::help_font())
                .color(theme::text_secondary()),
        );
        ui.add_space(10.0);

        let notes = &mut cfg.notch.notifications;
        let apps: Vec<String> = if notes.allowed_apps.is_empty() {
            Self::SUGGESTED_APPS.iter().map(|s| s.to_string()).collect()
        } else {
            notes.allowed_apps.clone()
        };
        for app in apps {
            let mut color = notes.get_app_color(&app);
            let before = color;
            Self::color_row(ui, &app, &mut color, changed);
            if color != before {
                notes.app_colors.insert(app, color);
            }
        }
    }

    pub(super) fn sec_notif_alerts(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Alerts");

        Self::row_stacked(
            ui,
            "How long an alert stays",
            Some("Before the notch settles back. Hovering it keeps it open."),
            |ui| {
                *changed |= ui
                    .add(
                        controls::Slider::new(
                            &mut cfg.notch.notifications.toast_duration_secs,
                            2.0..=10.0,
                        )
                        .suffix(" s")
                        .step_by(0.5),
                    )
                    .changed();
            },
        );

        Self::row_inline(ui, "Border animation", |ui| {
            controls::combo("notif_glow_style")
                .selected_text(cfg.notch.notifications.glow_style.label())
                .show_ui(ui, |ui| {
                    for style in crate::config::NotificationGlowStyle::ALL {
                        if controls::pick(
                            ui,
                            &mut cfg.notch.notifications.glow_style,
                            style,
                            style.label(),
                        )
                        .clicked()
                        {
                            *changed = true;
                        }
                    }
                });
        });

        Self::divider(ui);
        Self::section_title(ui, "Battery");
        let battery = &mut cfg.notch.battery;
        if ui
            .toggle(&mut battery.enabled, "Charging and low-battery alerts")
            .changed()
        {
            *changed = true;
        }
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "A short alert when the charger goes in or out, and when the battery runs low. \
                 Nothing happens on a PC without a battery.",
            )
            .font(theme::help_font())
            .color(theme::text_secondary()),
        );
        ui.add_space(12.0);
        ui.add_enabled_ui(battery.enabled, |ui| {
            Self::row_stacked(
                ui,
                "Warn when the battery falls to",
                Some("And again at half of it."),
                |ui| {
                    *changed |= ui
                        .add(controls::Slider::new(&mut battery.low_pct, 5..=50).suffix("%"))
                        .changed();
                },
            );
        });
    }

    pub(super) fn sec_notif_integration(
        ui: &mut egui::Ui,
        cfg: &mut AppConfig,
        _changed: &mut bool,
    ) {
        Self::section_title(ui, "Send your own");
        ui.label(
            RichText::new(
                "Scripts, build tools and AI agents can raise an alert by posting JSON to Venu's \
                 local address. It only listens on this PC.",
            )
            .font(theme::help_font())
            .color(theme::text_secondary()),
        );
        ui.add_space(10.0);

        let url = format!(
            "http://127.0.0.1:{}/notify",
            cfg.notch.notifications.webhook_port
        );
        Self::row_inline(ui, "Address", |ui| {
            if ui.add(controls::Btn::new("Copy").small().ghost()).clicked() {
                ui.ctx().copy_text(url.clone());
            }
            ui.label(
                RichText::new(&url)
                    .font(egui::FontId::monospace(12.0))
                    .color(theme::text_primary()),
            );
        });

        let example = format!(
            "curl -X POST {url} -H \"Content-Type: application/json\" \
             -d '{{\"app\":\"Build\",\"title\":\"Done\",\"body\":\"All tests passed\"}}'"
        );
        Frame::none()
            .fill(theme::field())
            .rounding(Rounding::same(8.0))
            .inner_margin(Margin::same(10.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(
                    egui::Label::new(
                        RichText::new(&example)
                            .font(egui::FontId::monospace(12.0))
                            .color(theme::text_secondary()),
                    )
                    .wrap(),
                );
            });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui
                .add(controls::Btn::new("Copy example").small().ghost())
                .clicked()
            {
                ui.ctx().copy_text(example.clone());
            }
        });

        Self::divider(ui);
        Self::section_title(ui, "Try it");
        ui.horizontal(|ui| {
            let alerts_on = cfg.notch.notifications.enabled;
            if ui
                .add_enabled(alerts_on, controls::Btn::new("Send a test notification"))
                .on_disabled_hover_text("Turn on notifications to try one")
                .clicked()
            {
                if cfg.settings_window.view != SettingsView::Old {
                    // A labelled sample on the stage, for the configured
                    // duration from this press. Nothing reaches the notch
                    // or Windows.
                    notch_preview::trigger_alert(
                        ui.ctx(),
                        cfg.notch.notifications.toast_duration_secs,
                    );
                } else {
                    crate::notch::notify::global_store().write().push(
                        "Venu",
                        "This is a test",
                        "Alerts from your allowed apps will look like this.",
                        crate::notch::notify::NotificationLevel::Info,
                        cfg.notch.notifications.toast_duration_secs,
                        &[],
                    );
                }
            }
            if ui
                .add(controls::Btn::new("Clear all notifications").danger())
                .clicked()
            {
                crate::notch::notify::global_store().write().clear_all();
            }
        });
    }
}
