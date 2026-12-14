//! The finder: search across every page's sections, and the New View
//! search box that lists them.

use super::*;

/// Every section whose title, page or keywords contain all the words of
/// `query`, as `(page, section)` indices, in rail order. Pages of a feature
/// that is switched off are left out: they are not in the rail either.
#[cfg(test)]
pub(super) fn search(query: &str, cfg: &AppConfig) -> Vec<(usize, usize)> {
    search_in(SettingsView::Old, query, cfg)
}

/// The current value a finder row shows for `section`, where one value
/// sums it up. Only the user's own settings, never notification text,
/// clipboard contents or paths.
pub(super) fn finder_value(section: &Section, cfg: &AppConfig) -> Option<String> {
    let n = &cfg.notch;
    Some(match section.id {
        SectionId::Widget(kind) => if n.slides.contains(&kind) {
            "On"
        } else {
            "Off"
        }
        .to_owned(),
        SectionId::Shape => n.shape.preset.label().to_owned(),
        SectionId::Size => format!("{} × {}", n.collapsed_width, n.collapsed_height),
        SectionId::Position => match n.align {
            crate::config::NotchAlign::Left => "Left",
            crate::config::NotchAlign::Center => "Centre",
            crate::config::NotchAlign::Right => "Right",
        }
        .to_owned(),
        SectionId::Theme => cfg.settings_window.theme.label().to_owned(),
        SectionId::Animation => format!("{} fps", crate::frame_rate::target_fps(cfg)),
        _ => return None,
    })
}

/// [`search`] over the page table of `view`.
pub(super) fn search_in(view: SettingsView, query: &str, cfg: &AppConfig) -> Vec<(usize, usize)> {
    let terms: Vec<String> = query.split_whitespace().map(|t| t.to_lowercase()).collect();
    if terms.is_empty() {
        return Vec::new();
    }
    let mut hits = Vec::new();
    for (p, page) in pages_for(view).iter().enumerate() {
        if !page.feature.enabled(cfg) {
            continue;
        }
        for (s, section) in page.sections.iter().enumerate() {
            let hay =
                format!("{} {} {}", page.title, section.title, section.keywords).to_lowercase();
            if terms.iter().all(|term| hay.contains(term.as_str())) {
                hits.push((p, s));
            }
        }
    }
    hits
}

/// Shown when the finder has nothing for the query.
pub(super) const FINDER_EMPTY: &str = "No settings found. Try “shape” or “hover”.";
/// The finder's width when the window has room for it.
pub(super) const FINDER_WIDTH: f32 = 480.0;

/// The New View finder: a centred box over the page, opened from the rail's
/// search box or Ctrl+F. Holds what has been typed and the highlighted row.
#[derive(Default)]
pub(super) struct Finder {
    pub(super) query: String,
    pub(super) highlight: usize,
    /// Focus the text box on the first frame only.
    pub(super) focused: bool,
}

/// What the finder asked for this frame.
#[derive(Debug, PartialEq)]
pub(super) enum FinderAction {
    None,
    Close,
    /// Jump to this (page, section).
    Go(usize, usize),
}

/// Where the finder sits: centred, 480 wide or the room there is, kept
/// inside the window's inset.
pub(super) fn finder_rect(screen: Rect) -> Rect {
    let inner = screen.shrink(controls::MENU_INSET);
    let width = FINDER_WIDTH.min(inner.width());
    let top = (inner.top() + inner.height() * 0.12).min(inner.top() + 72.0);
    Rect::from_min_max(
        egui::pos2(inner.center().x - width / 2.0, top),
        egui::pos2(inner.center().x + width / 2.0, inner.bottom()),
    )
}

/// Draw the finder over the page. Arrows move the highlight, Enter jumps to
/// it, Escape or a press outside closes. The text box and Escape stay put;
/// only the results scroll.
pub(super) fn draw_finder(
    ctx: &egui::Context,
    finder: &mut Finder,
    cfg: &AppConfig,
    view: SettingsView,
) -> FinderAction {
    let hits = if finder.query.trim().is_empty() {
        Vec::new()
    } else {
        search_in(view, &finder.query, cfg)
    };
    if finder.highlight >= hits.len() {
        finder.highlight = hits.len().saturating_sub(1);
    }
    // Keys first, so the text box never sees them.
    let (up, down, enter, escape) = ctx.input_mut(|i| {
        (
            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
            i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
            i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
        )
    });
    if escape {
        return FinderAction::Close;
    }
    let mut reveal = false;
    if down && finder.highlight + 1 < hits.len() {
        finder.highlight += 1;
        reveal = true;
    }
    if up && finder.highlight > 0 {
        finder.highlight -= 1;
        reveal = true;
    }
    if enter {
        if let Some(&(p, s)) = hits.get(finder.highlight) {
            return FinderAction::Go(p, s);
        }
    }

    let screen = ctx.screen_rect();
    let mut action = FinderAction::None;
    // Dims the page and swallows presses outside the box.
    let shade = egui::Area::new(egui::Id::new("finder_shade"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let response = ui.allocate_response(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(screen, Rounding::ZERO, Color32::from_black_alpha(70));
            response
        });
    if shade.inner.clicked() {
        action = FinderAction::Close;
    }

    let rect = finder_rect(screen);
    let input_id = egui::Id::new("finder_input");
    egui::Area::new(egui::Id::new("finder"))
        .order(egui::Order::Tooltip)
        .fixed_pos(rect.min)
        .show(ctx, |ui| {
            Frame::none()
                .fill(theme::popup())
                .stroke(Stroke::new(1.0, theme::outline()))
                .rounding(Rounding::same(12.0))
                .inner_margin(Margin::same(10.0))
                .show(ui, |ui| {
                    ui.set_width(rect.width() - 20.0);
                    ui.horizontal(|ui| {
                        paint_glyph(
                            ui.painter(),
                            Glyph::Search,
                            ui.cursor().min + Vec2::new(8.0, 15.0),
                            theme::text_tertiary(),
                        );
                        ui.add_space(22.0);
                        let edit = ui.add(
                            egui::TextEdit::singleline(&mut finder.query)
                                .id(input_id)
                                .hint_text(
                                    RichText::new("Search settings").color(theme::text_tertiary()),
                                )
                                .frame(false)
                                .desired_width(ui.available_width() - 70.0)
                                .font(theme::setting_label())
                                .margin(Margin::symmetric(2.0, 7.0)),
                        );
                        if !finder.focused {
                            edit.request_focus();
                            finder.focused = true;
                        }
                        if edit.changed() {
                            finder.highlight = 0;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if controls::small_button(ui, "Esc").clicked() {
                                action = FinderAction::Close;
                            }
                        });
                    });
                    if finder.query.trim().is_empty() {
                        return;
                    }
                    ui.add_space(6.0);
                    ui.painter().hline(
                        ui.max_rect().x_range(),
                        ui.cursor().top(),
                        Stroke::new(1.0, theme::divider()),
                    );
                    ui.add_space(6.0);
                    if hits.is_empty() {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(FINDER_EMPTY)
                                .font(theme::help_font())
                                .color(theme::text_secondary()),
                        );
                        ui.add_space(6.0);
                        return;
                    }
                    let max = (rect.height() - 80.0).max(controls::MENU_ROW * 2.0);
                    egui::ScrollArea::vertical()
                        .max_height(max)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            let pages = pages_for(view);
                            for (i, &(p, s)) in hits.iter().enumerate() {
                                let (row, response) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), 40.0),
                                    Sense::click(),
                                );
                                if response.hovered()
                                    && ctx.input(|inp| inp.pointer.delta() != Vec2::ZERO)
                                {
                                    finder.highlight = i;
                                }
                                if i == finder.highlight {
                                    ui.painter().rect_filled(
                                        row,
                                        Rounding::same(6.0),
                                        theme::accent_wash(),
                                    );
                                    if reveal {
                                        response.scroll_to_me(None);
                                    }
                                }
                                // Name over its page, the current value on
                                // the right.
                                let section = &pages[p].sections[s];
                                ui.painter().text(
                                    row.left_center() + Vec2::new(10.0, -7.0),
                                    Align2::LEFT_CENTER,
                                    section.title,
                                    theme::medium(theme::SIZE_LABEL),
                                    theme::text_primary(),
                                );
                                ui.painter().text(
                                    row.left_center() + Vec2::new(10.0, 9.0),
                                    Align2::LEFT_CENTER,
                                    pages[p].title,
                                    egui::FontId::proportional(theme::SIZE_HELP),
                                    theme::text_secondary(),
                                );
                                let value = finder_value(section, cfg);
                                if let Some(value) = &value {
                                    ui.painter().text(
                                        row.right_center() - Vec2::new(10.0, 0.0),
                                        Align2::RIGHT_CENTER,
                                        value,
                                        egui::FontId::proportional(theme::SIZE_HELP),
                                        theme::text_secondary(),
                                    );
                                }
                                let name = match &value {
                                    Some(v) => {
                                        format!("{}, {}, {}", section.title, pages[p].title, v)
                                    }
                                    None => format!("{}, {}", section.title, pages[p].title),
                                };
                                response.widget_info(|| {
                                    egui::WidgetInfo::selected(
                                        egui::WidgetType::Button,
                                        true,
                                        i == finder.highlight,
                                        &name,
                                    )
                                });
                                if response.clicked() {
                                    action = FinderAction::Go(p, s);
                                }
                            }
                        });
                });
        });
    action
}
