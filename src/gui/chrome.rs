//! The window around the pages: resize grips, the rail, search results, folding section headings and the title bar.

use super::*;

impl SettingsApp {
    /// Resize from any edge or corner: the window has no system frame, so
    /// it shows the resize cursor near an edge and hands a press there to
    /// Windows as a resize.
    pub(super) fn resize_grips(ctx: &egui::Context) {
        use egui::viewport::ResizeDirection as Dir;
        let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
            return;
        };
        let screen = ctx.screen_rect();
        let near_left = pos.x - screen.left() <= RESIZE_GRIP;
        let near_right = screen.right() - pos.x <= RESIZE_GRIP;
        let near_top = pos.y - screen.top() <= RESIZE_GRIP;
        let near_bottom = screen.bottom() - pos.y <= RESIZE_GRIP;
        let dir = match (near_left, near_right, near_top, near_bottom) {
            (true, _, true, _) => Dir::NorthWest,
            (_, true, true, _) => Dir::NorthEast,
            (true, _, _, true) => Dir::SouthWest,
            (_, true, _, true) => Dir::SouthEast,
            (true, _, _, _) => Dir::West,
            (_, true, _, _) => Dir::East,
            (_, _, true, _) => Dir::North,
            (_, _, _, true) => Dir::South,
            _ => return,
        };
        ctx.set_cursor_icon(match dir {
            Dir::North | Dir::South => egui::CursorIcon::ResizeVertical,
            Dir::East | Dir::West => egui::CursorIcon::ResizeHorizontal,
            Dir::NorthWest | Dir::SouthEast => egui::CursorIcon::ResizeNwSe,
            Dir::NorthEast | Dir::SouthWest => egui::CursorIcon::ResizeNeSw,
        });
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
        }
    }

    // -- chrome ----------------------------------------------------------

    /// Logo and name at the top of the rail. Also a handle: the window has no
    /// system title bar, so this and the page header are what move it.
    pub(super) fn draw_brand(ui: &mut egui::Ui, logo: Option<&egui::TextureHandle>) {
        let (rect, response) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), 36.0),
            Sense::click_and_drag(),
        );
        slots::BRAND_RECT.set(ui.ctx(), rect);
        if response.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }

        let compact = RAIL_COMPACT.with(|c| c.get());
        let mark = if compact {
            Rect::from_center_size(rect.center(), Vec2::splat(26.0))
        } else {
            Rect::from_min_size(
                rect.left_center() - Vec2::new(-4.0, 13.0),
                Vec2::splat(26.0),
            )
        };
        if let Some(logo) = logo {
            ui.painter().image(
                logo.id(),
                mark,
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        if compact {
            return;
        }
        ui.painter().text(
            egui::pos2(mark.right() + 12., rect.center().y),
            Align2::LEFT_CENTER,
            "Venu",
            theme::semibold(20.0),
            theme::text_primary(),
        );
    }

    /// The search box. Typing filters the rail down to the tabs that match.
    pub(super) fn draw_search(ui: &mut egui::Ui, query: &mut String, id: egui::Id) {
        let height = 36.0;
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
        let focused = ui.memory(|m| m.has_focus(id));
        let ring = ui
            .ctx()
            .animate_bool_with_time(id.with("ring"), focused, 0.14);

        ui.painter().rect(
            rect,
            Rounding::same(10.0),
            theme::field(),
            Stroke::new(
                1.0,
                lerp_color(theme::outline(), theme::accent().gamma_multiply(0.8), ring),
            ),
        );
        paint_glyph(
            ui.painter(),
            Glyph::Search,
            rect.left_center() + Vec2::new(14.0, 0.0),
            theme::text_tertiary(),
        );

        if query.is_empty() {
            ui.painter().text(
                rect.right_center() - Vec2::new(10., 0.),
                Align2::RIGHT_CENTER,
                "Ctrl F",
                theme::medium(11.),
                theme::text_tertiary(),
            );
        }
        let field = Rect::from_min_max(
            rect.left_top() + Vec2::new(28.0, 0.0),
            rect.right_bottom() - Vec2::new(if query.is_empty() { 44.0 } else { 28.0 }, 0.0),
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(field)
                .layout(Layout::left_to_right(Align::Center)),
        );
        child.add(
            egui::TextEdit::singleline(query)
                .id(id)
                .hint_text(RichText::new("Search settings").color(theme::text_tertiary()))
                .frame(false)
                .desired_width(field.width())
                .font(theme::medium(13.))
                .margin(Margin::symmetric(2.0, 0.0)),
        );

        if !query.is_empty() {
            let clear = Rect::from_center_size(
                rect.right_center() - Vec2::new(15.0, 0.0),
                Vec2::splat(20.0),
            );
            let response = ui.interact(clear, id.with("clear"), Sense::click());
            let tone = if response.hovered() {
                theme::text_primary()
            } else {
                theme::text_tertiary()
            };
            paint_glyph(ui.painter(), Glyph::Close, clear.center(), tone);
            if response.clicked() {
                query.clear();
            }
        }
    }

    /// One row of the rail: icon, label, hover wash and press feedback.
    /// Returns the row's rect and whether it was clicked. The selection pill
    /// is not drawn here; it glides between rows and is painted by the caller.
    pub(super) fn rail_row(
        ui: &mut egui::Ui,
        icon: Option<Icon>,
        label: &str,
        detail: Option<&str>,
        selected: bool,
    ) -> (Rect, bool) {
        let width = ui.available_width();
        let (rect, response) = ui.allocate_exact_size(
            Vec2::new(
                width,
                if RAIL_COMPACT.with(|c| c.get()) {
                    34.
                } else {
                    36.
                },
            ),
            Sense::click(),
        );
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, label)
        });
        if RAIL_COMPACT.with(|c| c.get()) {
            // Icons only: the name moves to a tooltip and the screen-reader
            // label above.
            if response.hovered() && !selected {
                RAIL_HOVER.with(|h| h.set(Some(rect)));
            }
            let tone = if selected {
                theme::accent()
            } else {
                theme::text_secondary()
            };
            match icon {
                Some(icon) => paint_icon(ui.painter(), icon, rect.center(), tone),
                None => {
                    // A child row: its initial, smaller, so it reads as
                    // belonging under the row above.
                    let initial: String = label.chars().take(1).collect();
                    ui.painter().text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        initial,
                        egui::FontId::proportional(theme::SIZE_HELP),
                        tone,
                    );
                }
            }
            let response = response.on_hover_text(label);
            ui.add_space(2.0);
            return (rect, response.clicked());
        }

        // The hover wash is not painted here: one wash glides between
        // rows, painted by the caller with [`Self::paint_rail_hover`].
        if response.hovered() && !selected {
            RAIL_HOVER.with(|h| h.set(Some(rect)));
        }
        let tone = if selected {
            theme::accent_text()
        } else {
            theme::text_secondary()
        };
        let mut x = rect.left() + 12.0;
        if let Some(icon) = icon {
            let glyph_tone = if selected { theme::accent() } else { tone };
            paint_icon(
                ui.painter(),
                icon,
                egui::pos2(x + 9.0, rect.center().y),
                glyph_tone,
            );
        }
        // A row without an icon is a child row: its label lines up with its
        // parent's, which is what makes the indent read as belonging.
        x += 30.0;
        let galley = ui.painter().layout_no_wrap(
            label.to_owned(),
            // The picked row sits one weight above the rest, as in the
            // prototype (460 → 560). Light body text is Regular, so it takes
            // Medium; dark body text is already Medium, so it takes SemiBold.
            if !selected {
                theme::body_font()
            } else if theme::is_light() {
                theme::medium(14.)
            } else {
                theme::semibold(14.)
            },
            tone,
        );
        let label_width = galley.size().x;
        ui.painter().galley(
            egui::pos2(x, rect.center().y - galley.size().y * 0.5),
            galley,
            tone,
        );
        if let Some(detail) = detail {
            ui.painter().text(
                egui::pos2(x + label_width + 8.0, rect.center().y),
                Align2::LEFT_CENTER,
                detail,
                egui::FontId::proportional(11.0),
                theme::text_tertiary(),
            );
        }

        ui.add_space(2.0);
        (rect, response.clicked())
    }

    /// Paint the rail's selection pill at `target`, gliding from wherever it
    /// was. Only the vertical position moves: rows are all one size.
    pub(super) fn paint_rail_pill(
        ui: &egui::Ui,
        pill: egui::layers::ShapeIdx,
        target: Rect,
        key: &str,
    ) {
        let y = motion::animate(
            ui.ctx(),
            egui::Id::new(key),
            target.top(),
            motion::RAIL_SECS,
            motion::GLIDE,
            true,
        );
        let moved = Rect::from_min_size(egui::pos2(target.left(), y), target.size());
        ui.painter().set(
            pill,
            egui::Shape::rect_filled(moved, Rounding::same(10.0), theme::accent_wash()),
        );
    }

    /// Paint the rail's hover wash into `shape`: one wash that glides from
    /// row to row as the pointer moves, rather than each row lighting up on
    /// its own. Fades in where the pointer enters and out when it leaves.
    pub(super) fn paint_rail_hover(ui: &egui::Ui, shape: egui::layers::ShapeIdx, key: &str) {
        let target = RAIL_HOVER.with(|h| h.take());
        let id = egui::Id::new(key);
        let ctx = ui.ctx();
        let alpha = ctx.animate_bool_with_time(id.with("on"), target.is_some(), 0.12);
        let mut shown: Option<Rect> = ctx.data(|d| d.get_temp(id));
        if let Some(target) = target {
            let next = match shown {
                // Already showing: glide. Arriving from nothing: appear in
                // place, so the wash never sweeps in from a far row.
                Some(from) if alpha > 0.05 => {
                    let dt = ctx.input(|i| i.stable_dt).clamp(0.0, 0.1);
                    let k = 1.0 - (-dt / 0.045).exp();
                    let y = from.top() + (target.top() - from.top()) * k;
                    if (target.top() - y).abs() > 0.3 {
                        ctx.request_repaint();
                        Rect::from_min_size(egui::pos2(target.left(), y), target.size())
                    } else {
                        target
                    }
                }
                _ => target,
            };
            shown = Some(next);
            ctx.data_mut(|d| d.insert_temp(id, next));
        }
        if let Some(rect) = shown {
            if alpha > 0.001 {
                ui.painter().set(
                    shape,
                    egui::Shape::rect_filled(
                        rect,
                        Rounding::same(10.0),
                        theme::surface().gamma_multiply(alpha),
                    ),
                );
            }
        }
    }

    /// The navigation rail: the notch as a collapsible row with its pages
    /// under it, then the Banner and Flash. Only features that are switched
    /// on are listed. Preferences comes last, under a hairline.
    pub(super) fn draw_nav(
        ui: &mut egui::Ui,
        active: usize,
        cfg: &AppConfig,
        notch_open: &mut bool,
        view: SettingsView,
    ) -> Option<usize> {
        let hover = ui.painter().add(egui::Shape::Noop);
        let pill = ui.painter().add(egui::Shape::Noop);
        let mut target = None;
        let mut picked = None;

        if cfg.notch.enabled && view != SettingsView::Old {
            Self::rail_group_label(ui, "Notch");
            let pages = pages_for(view);
            for (index, page) in pages.iter().enumerate().take(notch_pages(view)) {
                let (rect, clicked) =
                    Self::rail_row(ui, Some(page.id.icon()), page.title, None, index == active);
                if index == active {
                    target = Some(rect)
                }
                if clicked {
                    picked = Some(index)
                }
            }
        } else if cfg.notch.enabled {
            let pages = pages_for(view);
            let notch_count = notch_pages(view);
            let in_notch = active < notch_count;
            let t = ui.ctx().animate_bool_with_time(
                egui::Id::new("notch_tree"),
                *notch_open,
                NAV_TREE_SECS,
            );
            // Cubic ease-out: the rows start moving the moment the row is
            // clicked and settle gently.
            let open = 1.0 - (1.0 - t).powi(3);

            let (row, clicked) = Self::rail_row(
                ui,
                Some(Icon::Notch),
                "Notch",
                None,
                in_notch && !*notch_open,
            );
            if !RAIL_COMPACT.with(|c| c.get()) {
                Self::paint_chevron(
                    ui.painter(),
                    row.right_center() - Vec2::new(16.0, 0.0),
                    open,
                );
            }
            if clicked {
                *notch_open = !*notch_open;
            }
            if in_notch && open < 0.5 {
                target = Some(row);
            }

            // The height the child rows took when last drawn; a guess the
            // first time, corrected on the frame after.
            let full_id = egui::Id::new("notch_tree_height");
            let full = ui
                .ctx()
                .data(|d| d.get_temp::<f32>(full_id))
                .unwrap_or(41.0 * notch_count as f32);
            let shown = full * open;
            if shown > 0.5 {
                let width = ui.available_width();
                let (area, _) = ui.allocate_exact_size(Vec2::new(width, shown), Sense::hover());
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(Rect::from_min_size(area.min, Vec2::new(width, full)))
                        .layout(Layout::top_down(Align::Min)),
                );
                child.set_clip_rect(area.intersect(ui.clip_rect()));
                child.multiply_opacity(open);
                for (index, page) in pages.iter().enumerate().take(notch_count) {
                    let selected = active == index;
                    let (rect, clicked) =
                        Self::rail_row(&mut child, None, page.title, None, selected);
                    if selected && open >= 0.5 {
                        target = Some(rect);
                    }
                    if clicked {
                        picked = Some(index);
                    }
                }
                let used = child.min_rect().height();
                ui.ctx().data_mut(|d| d.insert_temp(full_id, used));
            }
        }

        if view != SettingsView::Old
            && (cfg.overlay_enabled
                || cfg.flash.enabled
                || cfg.dock.enabled
                || cfg.control_center
                || cfg.window_swipe)
        {
            Self::rail_group_label(ui, "On screen");
        }
        for (index, page) in pages_for(view).iter().enumerate().skip(notch_pages(view)) {
            if index == prefs_page(view) || !page.feature.enabled(cfg) {
                continue;
            }
            let selected = active == index;
            let (rect, clicked) =
                Self::rail_row(ui, Some(page.id.icon()), page.title, None, selected);
            if selected {
                target = Some(rect);
            }
            if clicked {
                picked = Some(index);
            }
        }

        // Preferences shapes the whole Settings window rather than one
        // feature, so a quiet hairline sets it apart from the pages above.
        ui.add_space(12.0);
        let (line, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.), Sense::hover());
        let inset = if RAIL_COMPACT.with(|c| c.get()) {
            8.
        } else {
            12.
        };
        ui.painter().hline(
            egui::Rangef::new(line.left() + inset, line.right() - inset),
            line.center().y,
            Stroke::new(1., theme::divider()),
        );
        ui.add_space(12.0);
        let prefs = prefs_page(view);
        let (rect, clicked) = Self::rail_row(
            ui,
            Some(Icon::Gear),
            pages_for(view)[prefs].title,
            None,
            active == prefs,
        );
        if Self::show_feature_badges(ui.ctx(), cfg) {
            let compact = RAIL_COMPACT.with(|c| c.get());
            let anchor = if compact {
                rect.center_top() + Vec2::new(9., 0.)
            } else {
                rect.right_center() - Vec2::new(19., 2.)
            };
            Self::new_badge(ui.painter(), anchor);
        }
        // A new version waits in Preferences › General.
        if crate::updates::status().available() {
            let gear = if RAIL_COMPACT.with(|c| c.get()) {
                rect.center()
            } else {
                egui::pos2(rect.left() + 21., rect.center().y)
            };
            ui.painter()
                .circle_filled(gear + Vec2::new(7., -7.), 3.5, theme::accent());
        }
        if active == prefs {
            target = Some(rect);
        }
        if clicked {
            picked = Some(prefs);
        }

        if let Some(target) = target {
            Self::paint_rail_pill(ui, pill, target, "nav_pill");
        }
        Self::paint_rail_hover(ui, hover, "nav_hover");
        picked
    }

    /// A quiet group heading in New View's rail.
    pub(super) fn rail_group_label(ui: &mut egui::Ui, label: &str) {
        if !RAIL_COMPACT.with(|c| c.get()) {
            ui.add_space(12.);
            let (r, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 27.), Sense::hover());
            ui.painter().text(
                r.left_center() + Vec2::new(12., 0.),
                Align2::LEFT_CENTER,
                label,
                theme::medium(12.),
                theme::text_tertiary(),
            );
        }
    }

    pub(super) fn github_card(ui: &mut egui::Ui, compact: bool) {
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 42.), Sense::click());
        let label = "Star on GitHub";
        let response = response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("Star on GitHub · Open Venu in your browser");
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Link, true, label));
        let p = ui.painter();
        let fill = if response.is_pointer_button_down_on() {
            theme::surface_active()
        } else if response.hovered() {
            theme::surface_hover()
        } else {
            theme::card()
        };
        let stroke = if response.has_focus() {
            Stroke::new(1.5, theme::accent())
        } else {
            Stroke::new(1., theme::outline())
        };
        p.rect(rect, Rounding::same(10.0), fill, stroke);
        let center = if compact {
            rect.center()
        } else {
            rect.left_center() + Vec2::new(22., 0.)
        };
        Self::gold_star(p, center, 9.);
        if !compact {
            p.text(
                rect.left_center() + Vec2::new(40., 0.),
                Align2::LEFT_CENTER,
                label,
                theme::medium(14.),
                theme::text_primary(),
            );
            let tip = rect.right_center() + Vec2::new(-15., -4.);
            let ink = Stroke::new(1.4, theme::text_secondary());
            for delta in [Vec2::new(-8., 8.), Vec2::new(-7., 0.), Vec2::new(0., 7.)] {
                p.line_segment([tip, tip + delta], ink);
            }
        }
        if response.clicked() {
            sound::offer(ui.ctx(), sound::Cue::Click);
            ui.ctx().open_url(egui::OpenUrl::new_tab(
                "https://github.com/imnakul/venu---Dynamic-Notch-for-Windows",
            ));
        }
    }

    pub(super) fn sidebar_footer(ui: &mut egui::Ui, compact: bool) {
        let (area, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.), Sense::hover());
        let greeting = "Jai Shree Krishna";
        let footer_font = egui::FontId::proportional(12.);
        let version = concat!("v", env!("CARGO_PKG_VERSION"));
        response.on_hover_text(format!("{greeting} ♥\nVenu {version}"));
        let heart = if compact {
            area.center()
        } else {
            area.right_center() - Vec2::new(9., 0.)
        };
        if !compact {
            ui.painter().text(
                area.left_center() + Vec2::new(6., 0.),
                Align2::LEFT_CENTER,
                version,
                egui::FontId::proportional(12.),
                theme::text_secondary(),
            );
            ui.painter().text(
                heart - Vec2::new(10., 0.),
                Align2::RIGHT_CENTER,
                greeting,
                footer_font.clone(),
                theme::text_secondary(),
            );
        }
        ui.painter().text(
            heart,
            Align2::CENTER_CENTER,
            "♥",
            footer_font,
            if theme::is_light() {
                Color32::from_rgb(189, 46, 86)
            } else {
                Color32::from_rgb(255, 118, 147)
            },
        );
    }

    /// A small chevron that turns from pointing right (closed) to pointing
    /// down (open) as `open` runs from 0 to 1.
    pub(super) fn paint_chevron(painter: &egui::Painter, center: egui::Pos2, open: f32) {
        let angle = open * std::f32::consts::FRAC_PI_2;
        let (sin, cos) = angle.sin_cos();
        let turn = |x: f32, y: f32| center + Vec2::new(x * cos - y * sin, x * sin + y * cos);
        let stroke = Stroke::new(1.4, theme::text_tertiary());
        painter.line_segment([turn(-1.6, -3.6), turn(2.0, 0.0)], stroke);
        painter.line_segment([turn(2.0, 0.0), turn(-1.6, 3.6)], stroke);
    }

    /// The rail while searching: one row per matching section.
    pub(super) fn draw_results(
        ui: &mut egui::Ui,
        query: &str,
        cfg: &AppConfig,
        view: SettingsView,
    ) -> Option<(usize, usize)> {
        let hits = search_in(view, query, cfg);
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            ui.label(
                RichText::new(match hits.len() {
                    0 => "No results".to_owned(),
                    1 => "1 result".to_owned(),
                    n => format!("{n} results"),
                })
                .font(theme::help_font())
                .color(theme::text_tertiary()),
            );
        });
        ui.add_space(4.0);

        if hits.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.add_space(12.0);
                ui.label(
                    RichText::new("Try a setting's name, like \"blur\", \"font\" or \"monitor\".")
                        .font(theme::help_font())
                        .color(theme::text_secondary()),
                );
            });
            return None;
        }

        let hover = ui.painter().add(egui::Shape::Noop);
        let mut picked = None;
        for (p, s) in hits {
            let page = &pages_for(view)[p];
            let icon = match page.feature {
                Feature::Notch => Icon::Notch,
                Feature::Banner => Icon::Monitor,
                Feature::Dock => Icon::Dock,
                Feature::ControlCenter => Icon::ControlCenter,
                Feature::WindowSwipe => Icon::WindowSwipe,
                Feature::Flash => Icon::Bolt,
                Feature::Settings => Icon::Gear,
            };
            let (_, clicked) = Self::rail_row(
                ui,
                Some(icon),
                page.sections[s].title,
                Some(page.title),
                false,
            );
            if clicked {
                picked = Some((p, s));
            }
        }
        Self::paint_rail_hover(ui, hover, "results_hover");
        picked
    }

    /// Draws one section, with the heading readers of `HEADING` expect.
    pub(super) fn draw_section(
        ui: &mut egui::Ui,
        page: &Page,
        section: &Section,
        cx: &mut PageCtx<'_>,
    ) {
        HEADING.with(|h| h.set(section.title));
        NEW_VIEW.with(|v| v.set(cx.cfg.settings_window.view != SettingsView::Old));
        if page.own_cards {
            (section.draw)(ui, cx);
            HEADING.with(|h| h.set(""));
            return;
        }
        let left = ui.cursor().left();
        let right = left + ui.available_width();
        if NEW_VIEW.with(|v| v.get()) {
            // New View matches Appearance: rows edge to edge, no panel.
            Self::card_begin_flat(ui, left, right);
            (section.draw)(ui, cx);
            Self::card_end(ui);
            HEADING.with(|h| h.set(""));
            return;
        }
        // The section's settings sit on a card, inset from its edges.
        Frame::none()
            .inner_margin(Margin::symmetric(CARD_PAD_X, 0.0))
            .show(ui, |ui| {
                Self::card_begin(ui, left, right);
                (section.draw)(ui, cx);
                Self::card_end(ui);
            });
        HEADING.with(|h| h.set(""));
    }

    /// Content that folds away: drawn whole while `reveal` is 1, nothing at
    /// 0, and in between shown through a window that grows or shrinks with
    /// it, fading as it goes. The full height is measured whenever it is
    /// drawn open, so the window knows how far to go.
    pub(super) fn fold(
        ui: &mut egui::Ui,
        id: egui::Id,
        reveal: f32,
        add: impl FnOnce(&mut egui::Ui),
    ) {
        let height_id = id.with("height");
        if reveal >= 1.0 {
            let top = ui.cursor().top();
            add(ui);
            let height = ui.cursor().top() - top;
            ui.ctx().data_mut(|d| d.insert_temp(height_id, height));
            return;
        }
        if reveal <= 0.0 {
            return;
        }
        let full: f32 = ui.ctx().data(|d| d.get_temp(height_id)).unwrap_or(0.0);
        let shown = (full * reveal).max(0.0);
        let rect = Rect::from_min_size(
            ui.cursor().min,
            Vec2::new(ui.available_width(), full.max(1.0)),
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::top_down(Align::Min)),
        );
        let clip = Rect::from_min_size(rect.min, Vec2::new(rect.width(), shown));
        child.set_clip_rect(clip.intersect(ui.clip_rect()));
        child.multiply_opacity(reveal);
        add(&mut child);
        ui.allocate_exact_size(Vec2::new(rect.width(), shown), Sense::hover());
    }

    /// A section heading that folds its section: a chevron before the name,
    /// turned down while open. The whole line is the click target. Glows in
    /// the accent for a moment when the section was just found by search,
    /// so the eye lands on it.
    pub(super) fn section_heading(
        ui: &mut egui::Ui,
        title: &str,
        glow: f32,
        open: f32,
    ) -> egui::Response {
        let font = theme::semibold(theme::SIZE_HEADING);
        let height = ui.fonts(|f| f.row_height(&font)) + 8.0;
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
        let hover =
            ui.ctx()
                .animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.1);
        let base = lerp_color(theme::text_primary(), theme::accent(), glow);
        let tone = lerp_color(base.gamma_multiply(0.92), base, hover);
        Self::paint_chevron(ui.painter(), rect.left_center() + Vec2::new(6.0, 0.0), open);
        ui.painter().text(
            rect.left_center() + Vec2::new(20.0, 0.0),
            Align2::LEFT_CENTER,
            title,
            font,
            tone,
        );
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    }

    pub(super) fn gold_star(painter: &egui::Painter, center: egui::Pos2, radius: f32) {
        let mut mesh = egui::Mesh::default();
        let mut rim = Vec::with_capacity(10);
        let mut vertex = |offset: Vec2| {
            let p = offset / radius;
            let gold = lerp_color(
                Color32::from_rgb(255, 230, 100),
                Color32::from_rgb(255, 157, 12),
                (p.y + 1.) * 0.5,
            );
            mesh.colored_vertex(center + offset, gold);
        };
        vertex(Vec2::ZERO);
        for i in 0..10 {
            let angle = (i as f32 * 0.2 - 0.5) * std::f32::consts::PI;
            let offset = Vec2::angled(angle) * radius * if i % 2 == 0 { 1. } else { 0.51 };
            vertex(offset);
            rim.push(center + offset);
        }
        for i in 0..10 {
            mesh.add_triangle(0, i + 1, (i + 1) % 10 + 1);
        }
        painter.add(egui::Shape::closed_line(
            rim,
            Stroke::new(2., Color32::from_rgb(160, 93, 6)),
        ));
        painter.add(egui::Shape::mesh(mesh));
    }

    /// The page heading, which doubles as the window's title bar: it moves
    /// the window and carries the view selector, bell and window controls.
    pub(super) fn draw_title_bar(
        ui: &mut egui::Ui,
        page: &Page,
        view: SettingsView,
        unread: usize,
        new_badge: bool,
    ) -> TitleAction {
        let (bar, _) = ui.allocate_exact_size(
            Vec2::new(
                ui.available_width(),
                if ui.ctx().screen_rect().height() < 560. {
                    44.
                } else {
                    56.
                },
            ),
            Sense::hover(),
        );
        slots::HEADER_BOTTOM.set(ui.ctx(), bar.bottom());
        let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        let drag = ui.interact(bar, egui::Id::new("title_drag"), Sense::click_and_drag());
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }

        ui.painter().text(
            bar.left_center(),
            Align2::LEFT_CENTER,
            page.title,
            theme::semibold(theme::SIZE_TITLE),
            theme::text_primary(),
        );

        let mut action = if drag.double_clicked() {
            TitleAction::Maximize(!maximized)
        } else {
            TitleAction::None
        };
        let controls = [
            (Glyph::Close, "Hide to tray", TitleAction::Hide),
            if maximized {
                (
                    Glyph::Restore,
                    "Restore window",
                    TitleAction::Maximize(false),
                )
            } else {
                (
                    Glyph::Maximize,
                    "Maximise window",
                    TitleAction::Maximize(true),
                )
            },
            (Glyph::Minimize, "Minimise", TitleAction::Minimize),
        ];
        let mut right = bar.right();
        for (glyph, tip, pressed) in controls {
            let rect = Rect::from_min_size(
                egui::pos2(right - 34.0, bar.center().y - 14.0),
                Vec2::new(34.0, 28.0),
            );
            right -= 36.0;
            let response = ui
                .interact(rect, egui::Id::new(("title_btn", glyph)), Sense::click())
                .on_hover_text(tip);
            let hover =
                ui.ctx()
                    .animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.1);
            let wash = if glyph == Glyph::Close {
                Color32::from_rgb(196, 43, 28)
            } else {
                theme::surface_active()
            };
            if hover > 0.001 {
                ui.painter()
                    .rect_filled(rect, Rounding::same(6.0), wash.gamma_multiply(hover));
            }
            response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
            let tone = if response.has_focus() || hover > 0.5 {
                theme::text_primary()
            } else {
                theme::text_secondary()
            };
            paint_glyph(ui.painter(), glyph, rect.center(), tone);

            if response.clicked() {
                action = pressed;
            }
        }

        // The bell: What's new, with a dot while any card is unread.
        let bell = Rect::from_min_size(
            egui::pos2(right - 34.0, bar.center().y - 14.0),
            Vec2::new(34.0, 28.0),
        );
        slots::BELL_RECT.set(ui.ctx(), bell);
        let bell_response = ui
            .interact(bell, egui::Id::new("title_bell"), Sense::click())
            .on_hover_text(if unread > 0 {
                "What’s new — unread updates"
            } else {
                "What’s new"
            });
        let bell_hover = ui.ctx().animate_bool_with_time(
            bell_response.id.with("hover"),
            bell_response.hovered(),
            0.1,
        );
        if bell_hover > 0.001 {
            ui.painter().rect_filled(
                bell,
                Rounding::same(6.0),
                theme::surface_active().gamma_multiply(bell_hover),
            );
        }
        paint_bell(
            ui.painter(),
            bell.center(),
            if bell_hover > 0.5 {
                theme::text_primary()
            } else {
                theme::text_secondary()
            },
        );
        if unread > 0 {
            ui.painter()
                .circle_filled(bell.center() + Vec2::new(6.0, -6.0), 3.5, theme::accent());
        }
        if bell_response.clicked() {
            action = TitleAction::News;
        }

        // Each icon describes the arrangement of the preview and controls.
        const CELL: f32 = 42.;
        let width = VIEW_OPTIONS.len() as f32 * CELL;
        // Match the content column, which excludes the navigation rail.
        let switch = Rect::from_center_size(bar.center(), Vec2::new(width, 36.));
        slots::TITLE_BAR_RECT.set(ui.ctx(), bar);
        slots::VIEW_SWITCH_RECT.set(ui.ctx(), switch);
        ui.painter().rect(
            switch,
            Rounding::same(10.0),
            theme::field(),
            Stroke::new(1., theme::divider()),
        );
        let at = VIEW_OPTIONS
            .iter()
            .position(|(v, _)| *v == view)
            .unwrap_or(1);
        let glide = motion::animate(
            ui.ctx(),
            egui::Id::new("view_switch"),
            at as f32,
            motion::SWITCH_SECS,
            motion::GLIDE,
            true,
        );
        let thumb = Rect::from_min_size(
            switch.min + Vec2::new(4. + glide * CELL, 4.),
            Vec2::new(CELL - 8., 28.),
        );
        ui.painter()
            .rect_filled(thumb, Rounding::same(6.0), theme::surface_active());
        for (i, (option, label)) in VIEW_OPTIONS.into_iter().enumerate() {
            let cell = Rect::from_min_size(
                switch.min + Vec2::new(i as f32 * CELL, 0.),
                Vec2::new(CELL, 36.),
            );
            let response = ui
                .interact(cell, egui::Id::new(("view_switch", i)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(label);
            let selected = view == option;
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, selected, label)
            });
            let ink = if selected || response.hovered() {
                theme::text_primary()
            } else {
                theme::text_secondary()
            };
            let rect = Rect::from_center_size(cell.center(), Vec2::new(17., 14.));
            let stroke = Stroke::new(1.4, ink);
            let p = ui.painter();
            p.rect_stroke(rect, Rounding::same(2.5), stroke);
            match option {
                SettingsView::Old => {
                    for y in [-2.3, 2.3] {
                        p.hline(
                            rect.left() + 3.5..=rect.right() - 3.5,
                            rect.center().y + y,
                            stroke,
                        );
                    }
                }
                SettingsView::New => {
                    p.hline(rect.x_range(), rect.center().y, stroke);
                }
                SettingsView::Experimental => {
                    p.vline(rect.center().x + 1., rect.y_range(), stroke);
                }
            }
            if response.has_focus() {
                p.rect_stroke(
                    cell.shrink(3.),
                    Rounding::same(6.),
                    Stroke::new(1.5, theme::accent()),
                );
            }
            if response.clicked() && !selected {
                action = TitleAction::SwitchView(option);
            }
        }
        if new_badge {
            Self::new_badge(ui.painter(), switch.right_top());
        }
        action
    }

    /// A small "New" pill in the accent colour, centred on `corner`, the
    /// way apps mark a feature that has not been tried yet.
    pub(super) fn new_badge(painter: &egui::Painter, corner: egui::Pos2) {
        let fill = theme::accent();
        // Dark text on a light accent, white on everything else.
        let [r, g, b, _] = fill.to_array().map(f32::from);
        let text = if 0.299 * r + 0.587 * g + 0.114 * b > 160. {
            Color32::from_rgb(20, 20, 24)
        } else {
            Color32::WHITE
        };
        let galley = painter.layout_no_wrap("New".to_owned(), theme::semibold(11.0), text);
        let size = galley.size() + Vec2::new(12., 4.);
        // Pulled in from the corner so it overlaps the switcher's edge and
        // stays clear of the window's top.
        let center = corner + Vec2::new(-size.x * 0.25, 2.);
        let pill = Rect::from_center_size(center, size);
        painter.rect_filled(pill, Rounding::same(size.y / 2.), fill);
        painter.galley(pill.center() - galley.size() / 2., galley, text);
    }
}
