//! The What's new panel under the title bar's bell.

use super::*;

/// Room right of the cards for the What's new scrollbar.
const SCROLL_GUTTER: f32 = 12.;

/// What the What's new panel asked for this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NewsAction {
    None,
    Close,
    /// Read state changed; save it.
    Changed,
    /// A card's action: go to its setting.
    Go(navigation::ControlId),
}

impl SettingsApp {
    /// The What's new panel: published cards only, newest first, drawn from
    /// compiled-in text. Nothing is fetched.
    pub(super) fn draw_news(&mut self, ctx: &egui::Context, cfg: &mut AppConfig) -> NewsAction {
        let mut action = NewsAction::None;
        let cards = announcements::RELEASES;
        let discover_features = !cfg.settings_window.dock_features_seen
            && !cards.iter().any(|card| card.id == "control-center");
        let read = &mut cfg.settings_window.read_announcement_ids;
        let unread = announcements::unread_count(cards, read);
        let screen = ctx.screen_rect();
        let width = (screen.width() - 56.).min(344.);
        let max_height = (screen.height() - 76.0).max(120.0);
        let open = motion::animate(
            ctx,
            egui::Id::new("news_open"),
            1.0,
            motion::OPEN_SECS,
            motion::FEEDBACK,
            false,
        );
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            return NewsAction::Close;
        }
        let area = egui::Area::new(egui::Id::new("whats_new"))
            .order(egui::Order::Foreground)
            .anchor(Align2::RIGHT_TOP, Vec2::new(-18.0, 62.0))
            .show(ctx, |ui| {
                ui.multiply_opacity(open);
                Frame::none()
                    .fill(theme::popup())
                    .stroke(Stroke::new(1.0, theme::outline()))
                    .rounding(10.0)
                    // The right padding holds the scrollbar, so it never
                    // sits on the cards: card, gap, bar, edge.
                    .inner_margin(Margin {
                        left: 16.,
                        right: 16. - SCROLL_GUTTER,
                        top: 16.,
                        bottom: 16.,
                    })
                    .show(ui, |ui| {
                        ui.set_width(width + SCROLL_GUTTER);
                        ui.spacing_mut().scroll.bar_width = 6.;
                        let header = ui.max_rect().with_max_x(ui.max_rect().left() + width);
                        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(header), |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("What’s new").font(theme::semibold(20.)));
                                if unread > 0 {
                                    let (badge, _) =
                                        ui.allocate_exact_size(Vec2::new(34., 19.), Sense::hover());
                                    ui.painter().rect_filled(badge, 9., theme::accent());
                                    ui.painter().text(
                                        badge.center(),
                                        Align2::CENTER_CENTER,
                                        "New",
                                        theme::semibold(11.),
                                        theme::on_accent(),
                                    );
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .add(controls::Btn::new("Close").small().ghost())
                                        .clicked()
                                    {
                                        action = NewsAction::Close;
                                    }
                                });
                            });
                            ui.horizontal(|ui| {
                                let count = if unread == 0 {
                                    "You’re all caught up".to_owned()
                                } else {
                                    format!("{unread} unread")
                                };
                                ui.label(
                                    RichText::new(count)
                                        .size(13.)
                                        .color(theme::text_secondary()),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .add_enabled(
                                            unread > 0,
                                            controls::Btn::new("Mark all as read").small().ghost(),
                                        )
                                        .clicked()
                                        && announcements::mark_all_read(read, cards)
                                    {
                                        action = NewsAction::Changed;
                                    }
                                });
                            });
                        });
                        ui.add_space(4.);
                        egui::ScrollArea::vertical()
                            .max_height(max_height - 126.)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.set_width(width);
                                // A shortcut to unseen settings, independent of the published
                                // release cards and their unread count.
                                if discover_features {
                                    Frame::none()
                                        .fill(theme::card())
                                        .rounding(10.0)
                                        .inner_margin(Margin::same(14.))
                                        .stroke(Stroke::new(1., theme::accent()))
                                        .show(ui, |ui| {
                                            ui.set_width(width - 32.);
                                            ui.label(
                                                RichText::new("Explore Dock and Control Center")
                                                    .font(theme::semibold(16.0))
                                                    .color(theme::text_primary()),
                                            );
                                            ui.label(
                                                RichText::new("Choose a new taskbar, quick controls or both in Preferences.")
                                                    .size(13.)
                                                    .color(theme::text_secondary()),
                                            );
                                            if controls::button(ui, "See new features").clicked() {
                                                action = NewsAction::Go(navigation::ControlId(
                                                    "settings.features.control_center",
                                                ));
                                            }
                                        });
                                    ui.add_space(4.);
                                }
                                for card in cards {
                                    let is_new = !announcements::is_read(card, read);
                                    Frame::none()
                                        .fill(theme::card())
                                        .inner_margin(Margin::same(14.))
                                        .rounding(10.0)
                                        .stroke(Stroke::new(1., theme::outline()))
                                        .show(ui, |ui| {
                                            ui.set_width(width - 32.);
                                            if card.target
                                                == navigation::ControlId("notch.shape.preset")
                                            {
                                                let (art, _) = ui.allocate_exact_size(
                                                    Vec2::new(ui.available_width(), 66.),
                                                    Sense::hover(),
                                                );
                                                notch_preview::news_art(ui.painter(), art);
                                            }
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(format!("Venu {}", card.version))
                                                        .size(12.)
                                                        .color(theme::text_secondary()),
                                                );
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        ui.label(
                                                            RichText::new(card.date)
                                                                .size(12.)
                                                                .color(theme::text_secondary()),
                                                        );
                                                    },
                                                );
                                            });
                                            ui.horizontal(|ui| {
                                                let (dot, _) = ui.allocate_exact_size(
                                                    Vec2::splat(8.),
                                                    Sense::hover(),
                                                );
                                                if is_new {
                                                    ui.painter().circle_filled(
                                                        dot.center(),
                                                        4.,
                                                        theme::accent(),
                                                    );
                                                }
                                                ui.label(
                                                    RichText::new(card.title)
                                                        .font(theme::semibold(16.0)),
                                                );
                                            });
                                            ui.label(
                                                RichText::new(card.body)
                                                    .size(13.)
                                                    .color(theme::text_secondary()),
                                            );
                                            if controls::button(ui, card.action).clicked() {
                                                announcements::mark_read(read, card.id);
                                                action = NewsAction::Go(card.target);
                                            }
                                        });
                                    ui.add_space(4.);
                                }
                            });
                    });
            });
        // A press outside the panel closes it. The bell toggles it itself.
        let outside = ctx.input(|i| {
            i.pointer.any_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| !area.response.rect.contains(p))
        });
        if outside && action == NewsAction::None {
            let bell = slots::BELL_RECT.get(ctx);
            let on_bell = ctx.input(|i| {
                i.pointer
                    .interact_pos()
                    .is_some_and(|p| bell.is_some_and(|b| b.contains(p)))
            });
            if !on_bell {
                action = NewsAction::Close;
            }
        }
        action
    }
}
