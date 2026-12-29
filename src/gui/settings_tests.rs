//! Settings renderer tests, driven under `egui::Context::run` with a fixed
//! window size. Nothing here reads or writes the real config file.

use super::finder::{finder_rect, finder_value, FINDER_EMPTY};
use super::*;

/// One frame of the title bar at a fixed 980×640 window, returning the
/// rectangles of the view switch and the bell.
fn title_bar_frame(page: &Page, view: SettingsView, unread: usize) -> (Rect, Rect) {
    let ctx = egui::Context::default();
    setup_custom_fonts(&ctx);
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(980.0, 640.0),
        )),
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let _ = SettingsApp::draw_title_bar(ui, page, view, unread, false);
        });
    });
    (
        slots::VIEW_SWITCH_RECT.get(&ctx).expect("switch recorded"),
        slots::BELL_RECT.get(&ctx).expect("bell recorded"),
    )
}

#[test]
fn all_routes_and_brand_switch_and_badge_rects_stay_put() {
    let (switch, bell) = title_bar_frame(&PAGES[0], SettingsView::New, 3);
    let near =
        |a: Rect, b: Rect| (a.min - b.min).length() <= 1.0 && (a.max - b.max).length() <= 1.0;
    for page in PAGES.iter().chain(NEW_PAGES) {
        for view in [
            SettingsView::Old,
            SettingsView::New,
            SettingsView::Experimental,
        ] {
            for unread in [0, 3] {
                let (s, b) = title_bar_frame(page, view, unread);
                assert!(near(s, switch), "switch moved on {}", page.title);
                assert!(near(b, bell), "bell moved on {}", page.title);
            }
        }
    }
    // The switch and bell never overlap each other.
    assert!(!switch.intersects(bell));
}

#[test]
fn all_routes_and_brand_logo_uses_original_bytes() {
    let shipped = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/icon.png")).unwrap();
    assert_eq!(include_bytes!("../../assets/icon.png").as_slice(), shipped);
}

#[test]
fn all_routes_and_brand_every_new_section_has_an_old_home() {
    let cfg = AppConfig::default();
    let mut all_on = cfg.clone();
    all_on.overlay_enabled = true;
    all_on.flash.enabled = true;
    for (p, page) in NEW_PAGES.iter().enumerate() {
        for s in 0..page.sections.len() {
            assert!(
                map_place(SettingsView::New, SettingsView::Old, p, s, &all_on).is_some(),
                "{} / {} has no Old View home",
                page.title,
                page.sections[s].title
            );
        }
    }
}

#[test]
fn all_routes_and_brand_alternating_views_keeps_the_place() {
    let cfg = AppConfig::default();
    let layout = NEW_PAGES.iter().position(|p| p.title == "Layout").unwrap();
    let size = NEW_PAGES[layout]
        .sections
        .iter()
        .position(|s| s.title == "Size")
        .unwrap();
    let mut place = (SettingsView::New, layout, size);
    for _ in 0..10 {
        let to = match place.0 {
            SettingsView::New | SettingsView::Experimental => SettingsView::Old,
            SettingsView::Old => SettingsView::New,
        };
        let (p, s) = map_place(place.0, to, place.1, place.2, &cfg).unwrap();
        place = (to, p, s);
    }
    assert_eq!(place, (SettingsView::New, layout, size));
}

#[test]
fn all_routes_and_brand_tab_memory_is_per_view() {
    assert_ne!(
        tab_memory(SettingsView::Old, 0),
        tab_memory(SettingsView::New, 0)
    );
}

#[test]
fn finder_and_history_new_view_search_finds_and_omits() {
    let mut cfg = AppConfig::default();
    let hits = search_in(SettingsView::New, "pomodoro", &cfg);
    assert!(!hits.is_empty());
    assert!(hits.iter().all(|(p, _)| NEW_PAGES[*p].title == "Widgets"));

    cfg.overlay_enabled = false;
    for query in ["marquee", "banner", "scroll"] {
        for (p, _) in search_in(SettingsView::New, query, &cfg) {
            assert_ne!(NEW_PAGES[p].feature, Feature::Banner, "{query}");
        }
    }
    assert!(search_in(SettingsView::New, "zzzz-no-such-setting", &cfg).is_empty());
}

#[test]
fn moving_text_edits_save_and_preview_with_banner_off() {
    for (view, _) in VIEW_OPTIONS {
        let ctx = egui::Context::default();
        let mut cfg = AppConfig::default();
        cfg.settings_window.view = view;
        cfg.overlay_enabled = false;
        cfg.notch.slides = vec![SlideKind::Marquee, SlideKind::Clock];
        cfg.text = "Existing message".into();
        cfg.marquee.scroll = false;
        let cfg = Arc::new(RwLock::new(cfg));
        let mut app = SettingsApp::with_context(&ctx, cfg.clone(), false);
        app.active = pages_for(view)
            .iter()
            .position(|p| p.title == "Widgets")
            .unwrap();
        widget_list::open(&ctx, SlideKind::Marquee, true);
        let mut saved = vec![];
        let id = egui::Id::new("moving_text_message");
        let mut frame = |time, events| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::from(WINDOW_SIZE),
                    )),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |c| {
                    app.render_settings(c, |config| {
                        saved.push(config.text.clone());
                        Ok(())
                    })
                },
            )
        };
        frame(0., vec![]);
        frame(0.4, vec![]);
        frame(0.8, vec![]);
        assert!(ctx.read_response(id).is_some(), "{view:?}");
        ctx.memory_mut(|m| m.request_focus(id));
        frame(1., vec![egui::Event::Text(" नमस्ते".into())]);
        let message = cfg.read().text.clone();
        assert!(
            message.contains("Existing message") && message.contains("नमस्ते"),
            "{view:?} {message}"
        );
        assert_eq!(saved, [message]);
        assert!(!cfg.read().overlay_enabled);
        assert!(!cfg.read().marquee.scroll);
        assert_eq!(slots::DECK_PREVIEW.get(&ctx), Some(SlideKind::Marquee));
    }
}

#[test]
fn independent_theme_opaque_palettes_use_the_spec_colours() {
    let hex = |v: u32| Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
    let accent = [0.463, 0.580, 0.980, 1.0];
    let dark = theme::Palette::opaque(false, accent);
    assert_eq!(dark.bg, hex(0x18191f));
    assert_eq!(dark.card, hex(0x24252d));
    assert_eq!(dark.surface, hex(0x303139));
    assert_eq!(dark.text_primary, hex(0xf4f4f7));
    assert_eq!(dark.text_secondary, hex(0xacadb9));
    let light = theme::Palette::opaque(true, accent);
    assert_eq!(light.bg, hex(0xf7f8fb));
    assert_eq!(light.card, hex(0xffffff));
    assert_eq!(light.surface, hex(0xe6e8ef));
    assert_eq!(light.text_primary, hex(0x1a1c26));
    assert_eq!(light.text_secondary, hex(0x565967));
    // Every opaque colour is fully opaque.
    for c in [dark.bg, dark.card, light.bg, light.card, light.popup] {
        assert_eq!(c.a(), 255);
    }
}

#[test]
fn independent_theme_glass_and_notch_survive_opaque_round_trip() {
    let mut cfg = AppConfig::default();
    cfg.settings_window.glass = 0.47;
    cfg.notch.accent = [0.1, 0.9, 0.2, 1.0];
    for theme_choice in [
        SettingsTheme::Dark,
        SettingsTheme::Light,
        SettingsTheme::GlassTint,
    ] {
        cfg.settings_window.theme = theme_choice;
        let json = serde_json::to_string(&cfg).unwrap();
        let (back, _) = AppConfig::from_saved_json(&json).unwrap();
        assert_eq!(back.settings_window.theme, theme_choice);
        assert!((back.settings_window.glass - 0.47).abs() < 1e-6);
        assert_eq!(back.notch.accent, [0.1, 0.9, 0.2, 1.0]);
    }
}

#[test]
fn release_read_state_card_targets_land_in_both_views() {
    let cfg = AppConfig::default();
    for card in announcements::RELEASES {
        for view in [
            SettingsView::Old,
            SettingsView::New,
            SettingsView::Experimental,
        ] {
            let dest = navigation::resolve(view, card.target, &cfg).unwrap();
            assert!(navigation::locate(view, &dest).is_some(), "{}", card.id);
        }
    }
    let spacing = announcements::RELEASES
        .iter()
        .find(|c| c.target.0 == "notch.size.padding_vertical")
        .unwrap();
    let dest = navigation::resolve(SettingsView::New, spacing.target, &cfg).unwrap();
    let (p, _) = navigation::locate(SettingsView::New, &dest).unwrap();
    assert_eq!(
        (NEW_PAGES[p].id, dest.section),
        (PageId::Layout, SectionId::Size)
    );

    // Activating it marks only that card read.
    let mut read = Vec::new();
    announcements::mark_read(&mut read, spacing.id);
    assert_eq!(
        announcements::unread_count(announcements::RELEASES, &read),
        announcements::RELEASES.len() - 1
    );
}

#[test]
fn release_read_state_disabled_feature_card_opens_its_switch_without_enabling() {
    let mut cfg = AppConfig::default();
    cfg.notch.enabled = false;
    let card = announcements::RELEASES
        .iter()
        .find(|c| c.id == "0.7.0-shapes")
        .unwrap();
    let dest = navigation::resolve(SettingsView::New, card.target, &cfg).unwrap();
    let (p, _) = navigation::locate(SettingsView::New, &dest).unwrap();
    assert_eq!(NEW_PAGES[p].id, PageId::Preferences);
    assert_eq!(dest.section, SectionId::Features);
    assert!(!cfg.notch.enabled);
}

#[test]
fn soft_feedback_frame_cue_plays_the_strongest_once() {
    let ctx = egui::Context::default();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        sound::offer(ctx, sound::Cue::Slider(0.3));
        sound::offer(ctx, sound::Cue::Click);
        sound::offer(ctx, sound::Cue::On);
        sound::offer(ctx, sound::Cue::Click);
        assert_eq!(sound::take(ctx), Some(sound::Cue::On));
        assert_eq!(sound::take(ctx), None);
    });
}

#[test]
fn interrupted_feedback_keyboard_and_reduced_motion_settle_at_once() {
    let ctx = egui::Context::default();
    let key = egui::Event::Key {
        key: egui::Key::Tab,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let id = egui::Id::new("probe");
    // Settle at 0 first.
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        motion::begin_frame(ctx, false, false);
        motion::animate(ctx, id, 0.0, 0.2, motion::GLIDE, true);
    });
    let _ = ctx.run(
        egui::RawInput {
            events: vec![key],
            ..Default::default()
        },
        |ctx| {
            motion::begin_frame(ctx, false, false);
            let v = motion::animate(ctx, id, 10.0, 0.2, motion::GLIDE, true);
            assert_eq!(v, 10.0, "keyboard input travels nowhere");
        },
    );
    let reduced = egui::Context::default();
    let _ = reduced.run(egui::RawInput::default(), |ctx| {
        motion::begin_frame(ctx, true, false);
        motion::animate(ctx, id, 0.0, 0.2, motion::GLIDE, true);
    });
    let _ = reduced.run(egui::RawInput::default(), |ctx| {
        motion::begin_frame(ctx, true, false);
        assert_eq!(motion::animate(ctx, id, 5.0, 0.2, motion::GLIDE, true), 5.0);
    });
}

// -- bounded picker ------------------------------------------------------

mod picker {
    use super::*;

    pub const OPTIONS: usize = 40;

    pub fn label(i: usize) -> String {
        format!("Font {i:02}")
    }

    pub struct Rig {
        pub ctx: egui::Context,
        pub time: f64,
        pub value: usize,
        pub behind_clicks: usize,
        pub picks: usize,
        pub trigger: Rect,
        pub trigger_id: egui::Id,
        pub behind: Rect,
    }

    impl Rig {
        pub fn new() -> Self {
            let ctx = egui::Context::default();
            setup_custom_fonts(&ctx);
            let mut rig = Rig {
                ctx,
                time: 0.0,
                value: 3,
                behind_clicks: 0,
                picks: 0,
                trigger: Rect::NOTHING,
                trigger_id: egui::Id::NULL,
                behind: Rect::NOTHING,
            };
            rig.frame(vec![]);
            rig
        }

        pub fn frame(&mut self, events: Vec<egui::Event>) {
            self.time += 0.05;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(720.0, 480.0),
                )),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let (mut value, mut behind, mut picks) = (self.value, 0, 0);
            let mut trigger = None;
            let mut behind_rect = Rect::NOTHING;
            let _ = self.ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let b = ui.button("Behind");
                    behind_rect = b.rect;
                    if b.clicked() {
                        behind += 1;
                    }
                    let r = controls::combo("font")
                        .selected_text(label(value))
                        .show_ui(ui, |ui| {
                            for i in 0..OPTIONS {
                                if controls::pick(ui, &mut value, i, label(i)).clicked() {
                                    picks += 1;
                                }
                            }
                        });
                    trigger = Some((r.rect, r.id));
                });
            });
            self.value = value;
            self.behind_clicks += behind;
            self.picks += picks;
            let (rect, id) = trigger.unwrap();
            self.trigger = rect;
            self.trigger_id = id;
            self.behind = behind_rect;
        }

        pub fn click(&mut self, at: egui::Pos2) {
            let button = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            self.frame(vec![egui::Event::PointerMoved(at), button(true)]);
            self.frame(vec![button(false)]);
            // Let the menu settle.
            for _ in 0..6 {
                self.frame(vec![]);
            }
        }

        pub fn key(&mut self, key: egui::Key) {
            self.frame(vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }]);
            self.frame(vec![]);
        }

        pub fn open(&mut self) {
            self.click(self.trigger.center());
            assert!(controls::menu_open(&self.ctx), "menu opens on click");
        }

        pub fn focused(&self) -> Option<egui::Id> {
            self.ctx.memory(|m| m.focused())
        }
    }
}

#[test]
fn bounded_picker_menu_stays_inset_at_all_four_corners() {
    let bounds =
        Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(720.0, 480.0)).shrink(controls::MENU_INSET);
    let size = Vec2::new(controls::DROPDOWN_WIDTH, controls::CONTROL_HEIGHT);
    let long = 40.0 * controls::MENU_ROW;
    let corners = [
        egui::pos2(bounds.left(), bounds.top()),
        egui::pos2(bounds.right() - size.x, bounds.top()),
        egui::pos2(bounds.left(), bounds.bottom() - size.y),
        egui::pos2(bounds.right() - size.x, bounds.bottom() - size.y),
    ];
    for (i, min) in corners.into_iter().enumerate() {
        let trigger = Rect::from_min_size(min, size);
        let (menu, above) = controls::place_menu(trigger, bounds, size.x, long);
        assert!(bounds.contains_rect(menu), "corner {i}: {menu:?}");
        assert!(menu.height() <= controls::MENU_MAX_HEIGHT);
        assert!(!menu.intersects(trigger), "corner {i} covers its trigger");
        // Top triggers open below, bottom triggers flip above.
        assert_eq!(above, i >= 2, "corner {i}");
    }
    // A narrow window shrinks the menu instead of pushing it out.
    let tiny = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(130.0, 120.0));
    let (menu, _) = controls::place_menu(
        Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::new(120.0, 30.0)),
        tiny,
        controls::MENU_MIN_WIDTH,
        long,
    );
    assert!(tiny.contains_rect(menu));
}

#[test]
fn bounded_picker_keys_and_type_prefix_move_the_highlight() {
    let labels: Vec<String> = ["Geist", "Georgia", "Inter", "Segoe UI", "Selawik"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let mut nav = controls::MenuNav::default();
    assert!(nav.key(egui::Key::ArrowDown, labels.len()));
    assert_eq!(nav.highlight, Some(0));
    nav.key(egui::Key::End, labels.len());
    assert_eq!(nav.highlight, Some(4));
    nav.key(egui::Key::ArrowDown, labels.len());
    assert_eq!(nav.highlight, Some(4), "stops at the end");
    nav.key(egui::Key::Home, labels.len());
    assert_eq!(nav.highlight, Some(0));
    // "s", "e", "l" inside 650ms find Selawik; a pause starts over.
    nav.typed("s", 1.0, &labels);
    assert_eq!(nav.highlight, Some(3));
    nav.typed("e", 1.3, &labels);
    nav.typed("l", 1.6, &labels);
    assert_eq!(nav.highlight, Some(4));
    assert!(nav.typing(1.9));
    nav.typed("g", 2.4, &labels);
    assert_eq!(nav.highlight, Some(0), "prefix restarted after 650ms");
    assert!(!nav.typing(3.1));
}

#[test]
fn bounded_picker_highlight_never_writes_and_enter_commits_once() {
    let mut rig = picker::Rig::new();
    rig.open();
    assert_eq!(
        controls::menu_highlight(&rig.ctx),
        Some(3),
        "starts on the current value"
    );
    for _ in 0..4 {
        rig.key(egui::Key::ArrowDown);
    }
    rig.key(egui::Key::End);
    assert_eq!(
        controls::menu_highlight(&rig.ctx),
        Some(picker::OPTIONS - 1)
    );
    assert_eq!(rig.value, 3, "highlight alone never writes");
    assert_eq!(rig.picks, 0);
    rig.key(egui::Key::Enter);
    assert_eq!(rig.value, picker::OPTIONS - 1);
    assert_eq!(rig.picks, 1, "Enter commits once");
    assert!(!controls::menu_open(&rig.ctx));
    assert_eq!(
        rig.focused(),
        Some(rig.trigger_id),
        "focus returns to the trigger"
    );
    for _ in 0..4 {
        rig.frame(vec![]);
    }
    assert_eq!(rig.picks, 1, "no repeat commit on later frames");
}

#[test]
fn bounded_picker_escape_restores_focus_without_committing() {
    let mut rig = picker::Rig::new();
    rig.open();
    rig.key(egui::Key::ArrowDown);
    rig.key(egui::Key::Escape);
    assert!(!controls::menu_open(&rig.ctx));
    assert_eq!(rig.value, 3);
    assert_eq!(rig.picks, 0);
    assert_eq!(rig.focused(), Some(rig.trigger_id));
}

#[test]
fn bounded_picker_tab_dismisses_without_committing() {
    let mut rig = picker::Rig::new();
    rig.open();
    rig.key(egui::Key::ArrowDown);
    rig.key(egui::Key::Tab);
    assert!(!controls::menu_open(&rig.ctx));
    assert_eq!(rig.value, 3);
}

#[test]
fn bounded_picker_outside_press_closes_and_does_not_activate_the_page() {
    let mut rig = picker::Rig::new();
    rig.open();
    let behind = rig.behind.center();
    rig.click(behind);
    assert!(!controls::menu_open(&rig.ctx));
    assert_eq!(rig.behind_clicks, 0, "the press stopped at the menu");
    assert_eq!(rig.value, 3);
    // With the menu closed the same press reaches the page.
    rig.click(behind);
    assert_eq!(rig.behind_clicks, 1);
}

#[test]
fn bounded_picker_click_on_a_row_commits_it() {
    let mut rig = picker::Rig::new();
    rig.open();
    // The first row is right under the menu's top padding.
    let row = egui::pos2(
        rig.trigger.center().x,
        rig.trigger.bottom()
            + controls::MENU_GAP
            + controls::MENU_PADDING
            + controls::MENU_ROW * 0.5,
    );
    rig.click(row);
    assert!(!controls::menu_open(&rig.ctx));
    assert_eq!(rig.picks, 1);
    assert_ne!(
        rig.value, 3,
        "a visible row other than the current one was picked"
    );
}

// -- finder and history --------------------------------------------------

fn finder_frame(
    ctx: &egui::Context,
    finder: &mut Finder,
    cfg: &AppConfig,
    events: Vec<egui::Event>,
    size: Vec2,
) -> FinderAction {
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
        events,
        ..Default::default()
    };
    let mut action = FinderAction::None;
    let _ = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |_| {});
        action = draw_finder(ctx, finder, cfg, SettingsView::New);
    });
    action
}

fn key_event(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

#[test]
fn finder_and_history_finder_fits_the_minimum_window() {
    for size in [
        Vec2::new(720.0, 480.0),
        Vec2::new(400.0, 300.0),
        Vec2::new(1140.0, 820.0),
    ] {
        let screen = Rect::from_min_size(egui::Pos2::ZERO, size);
        let r = finder_rect(screen);
        assert!(
            screen.shrink(controls::MENU_INSET).contains_rect(r),
            "{size:?}"
        );
        assert!(r.width() <= 480.0);
        assert!((r.center().x - screen.center().x).abs() < 0.5, "centred");
    }
}

#[test]
fn finder_and_history_pomodoro_enter_jumps_to_widgets() {
    let ctx = egui::Context::default();
    setup_custom_fonts(&ctx);
    let cfg = AppConfig::default();
    let mut finder = Finder {
        query: "pomodoro".into(),
        ..Default::default()
    };
    let size = Vec2::new(720.0, 480.0);
    assert_eq!(
        finder_frame(&ctx, &mut finder, &cfg, vec![], size),
        FinderAction::None
    );
    let action = finder_frame(
        &ctx,
        &mut finder,
        &cfg,
        vec![key_event(egui::Key::Enter)],
        size,
    );
    let FinderAction::Go(p, s) = action else {
        panic!("Enter should jump, got {action:?}");
    };
    assert_eq!(NEW_PAGES[p].title, "Widgets");
    assert!(
        NEW_PAGES[p].sections[s].keywords.contains("pomodoro")
            || NEW_PAGES[p].sections[s]
                .title
                .to_lowercase()
                .contains("timer")
    );
}

#[test]
fn finder_and_history_arrows_move_and_escape_closes() {
    let ctx = egui::Context::default();
    setup_custom_fonts(&ctx);
    let cfg = AppConfig::default();
    let mut finder = Finder {
        query: "colour".into(),
        ..Default::default()
    };
    let size = Vec2::new(720.0, 480.0);
    let hits = search_in(SettingsView::New, "colour", &cfg);
    assert!(hits.len() >= 2, "need two hits to move between");
    finder_frame(&ctx, &mut finder, &cfg, vec![], size);
    finder_frame(
        &ctx,
        &mut finder,
        &cfg,
        vec![key_event(egui::Key::ArrowDown)],
        size,
    );
    assert_eq!(finder.highlight, 1);
    let action = finder_frame(
        &ctx,
        &mut finder,
        &cfg,
        vec![key_event(egui::Key::Enter)],
        size,
    );
    assert_eq!(action, FinderAction::Go(hits[1].0, hits[1].1));
    let action = finder_frame(
        &ctx,
        &mut finder,
        &cfg,
        vec![key_event(egui::Key::Escape)],
        size,
    );
    assert_eq!(action, FinderAction::Close);
}

#[test]
fn finder_and_history_absent_term_shows_the_exact_empty_copy() {
    assert_eq!(FINDER_EMPTY, "No settings found. Try “shape” or “hover”.");
    let cfg = AppConfig::default();
    assert!(search_in(SettingsView::New, "qwertyuiop", &cfg).is_empty());
    let ctx = egui::Context::default();
    setup_custom_fonts(&ctx);
    let mut finder = Finder {
        query: "qwertyuiop".into(),
        ..Default::default()
    };
    // Enter on no results does nothing.
    let size = Vec2::new(720.0, 480.0);
    assert_eq!(
        finder_frame(
            &ctx,
            &mut finder,
            &cfg,
            vec![key_event(egui::Key::Enter)],
            size
        ),
        FinderAction::None
    );
}

#[test]
fn finder_and_history_one_drag_undoes_once_and_redo_restores() {
    let mut cfg = AppConfig::default();
    let mut history = history::History::default();
    let start = cfg.notch.collapsed_width;
    // Five frames of one drag.
    for step in 1..=5 {
        let before = serde_json::to_value(&cfg).unwrap();
        cfg.notch.collapsed_width = start + step * 4;
        let after = serde_json::to_value(&cfg).unwrap();
        history.record(&before, &after, Some(7));
    }
    assert_eq!(history.len(), (1, 0));
    assert!(apply_history(&mut cfg, &mut history, false));
    assert_eq!(cfg.notch.collapsed_width, start);
    assert!(apply_history(&mut cfg, &mut history, true));
    assert_eq!(cfg.notch.collapsed_width, start + 20);
    // A new edit clears redo.
    assert!(apply_history(&mut cfg, &mut history, false));
    let before = serde_json::to_value(&cfg).unwrap();
    cfg.notch.offset_y += 3;
    history.record(&before, &serde_json::to_value(&cfg).unwrap(), None);
    assert_eq!(history.len().1, 0);
}

#[test]
fn finder_and_history_external_edit_survives_undo() {
    let mut cfg = AppConfig::default();
    let mut history = history::History::default();
    let start = cfg.notch.collapsed_width;
    let before = serde_json::to_value(&cfg).unwrap();
    cfg.notch.collapsed_width = start + 10;
    history.record(&before, &serde_json::to_value(&cfg).unwrap(), None);
    // Something else changes the same field.
    cfg.notch.collapsed_width = start + 99;
    assert!(
        !apply_history(&mut cfg, &mut history, false),
        "stale change refused"
    );
    assert_eq!(cfg.notch.collapsed_width, start + 99);
    assert_eq!(history.len(), (0, 0), "the stale change is dropped");
}

#[test]
fn finder_and_history_dependent_fields_undo_together_and_exclusions_stay() {
    let mut cfg = AppConfig::default();
    let mut history = history::History::default();
    let before = serde_json::to_value(&cfg).unwrap();
    cfg.notch.collapsed_width += 8;
    cfg.notch.offset_y += 2;
    cfg.settings_window
        .read_announcement_ids
        .push("0.7.0-shapes".into());
    cfg.settings_window.view = SettingsView::Old;
    cfg.launch_on_startup = !cfg.launch_on_startup;
    cfg.wallpaper.path = "C:/private/a.png".into();
    history.record(&before, &serde_json::to_value(&cfg).unwrap(), None);
    let untouched = cfg.clone();
    assert!(apply_history(&mut cfg, &mut history, false));
    let fresh = AppConfig::default();
    assert_eq!(cfg.notch.collapsed_width, fresh.notch.collapsed_width);
    assert_eq!(cfg.notch.offset_y, fresh.notch.offset_y);
    assert_eq!(
        cfg.settings_window.read_announcement_ids,
        untouched.settings_window.read_announcement_ids
    );
    assert_eq!(cfg.settings_window.view, SettingsView::Old);
    assert_eq!(cfg.launch_on_startup, untouched.launch_on_startup);
    assert_eq!(cfg.wallpaper.path, untouched.wallpaper.path);
}

#[test]
fn finder_and_history_undoing_the_pin_moves_the_window_too() {
    let ctx = egui::Context::default();
    let mut start = AppConfig::default();
    start.settings_window.pinned = true;
    let cfg = Arc::new(RwLock::new(start.clone()));
    let mut app = SettingsApp::with_context(&ctx, cfg.clone(), true);
    // The switch was turned off on an earlier frame.
    let before = serde_json::to_value(&start).unwrap();
    cfg.write().settings_window.pinned = false;
    app.history
        .record(&before, &serde_json::to_value(&*cfg.read()).unwrap(), None);
    let mut frame = |events| {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::from(WINDOW_SIZE),
                )),
                events,
                ..Default::default()
            },
            |c| app.render_settings(c, |_| Ok(())),
        )
    };
    let levels = |out: &egui::FullOutput| -> Vec<egui::WindowLevel> {
        out.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .iter()
            .filter_map(|c| match c {
                egui::ViewportCommand::WindowLevel(level) => Some(*level),
                _ => None,
            })
            .collect()
    };
    assert_eq!(levels(&frame(vec![])), [egui::WindowLevel::Normal]);
    let undo = frame(vec![egui::Event::Key {
        key: egui::Key::Z,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    }]);
    assert!(cfg.read().settings_window.pinned);
    assert_eq!(levels(&undo), [egui::WindowLevel::AlwaysOnTop]);
    assert!(levels(&frame(vec![])).is_empty(), "applied once");
}

#[test]
fn rescue_turn_off_under_the_title_bar_is_one_click_and_undoable() {
    let ctx = egui::Context::default();
    let mut start = AppConfig::default();
    start.notch.click_through = true;
    let cfg = Arc::new(RwLock::new(start));
    let mut app = SettingsApp::with_context(&ctx, cfg.clone(), true);
    let saves = std::cell::Cell::new(0);
    let mut frame = |events| {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::from(WINDOW_SIZE),
                )),
                events,
                ..Default::default()
            },
            |c| {
                app.render_settings(c, |_| {
                    saves.set(saves.get() + 1);
                    Ok(())
                })
            },
        )
    };
    let out = frame(vec![]);
    let at = out
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == "Turn off" => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
        .expect("Turn off is shown while clicks pass through");
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    frame(vec![egui::Event::PointerMoved(at), button(true)]);
    frame(vec![button(false)]);
    assert!(!cfg.read().notch.click_through);
    frame(vec![egui::Event::Key {
        key: egui::Key::Z,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    }]);
    assert!(cfg.read().notch.click_through, "undo brings it back");
    assert_eq!(saves.get(), 2, "the click and the undo are each saved");
}

#[test]
fn finder_and_history_keeps_at_most_fifty() {
    let mut cfg = AppConfig::default();
    let mut history = history::History::default();
    for _ in 0..60 {
        let before = serde_json::to_value(&cfg).unwrap();
        cfg.notch.offset_y += 1;
        history.record(&before, &serde_json::to_value(&cfg).unwrap(), None);
    }
    assert_eq!(history.len().0, history::LIMIT);
}

// -- separate samples ----------------------------------------------------

fn strip_frame(ctx: &egui::Context, cfg: &AppConfig, time: f64, events: Vec<egui::Event>) {
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(720.0, 60.0),
        )),
        time: Some(time),
        events,
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| SettingsApp::draw_preview_bar(ui, cfg));
    });
}

#[test]
fn separate_samples_reminder_counts_from_the_last_press_and_writes_nothing() {
    let ctx = egui::Context::default();
    setup_custom_fonts(&ctx);
    let mut cfg = AppConfig {
        overlay_enabled: true,
        text: "Changed message".into(),
        ..Default::default()
    };
    cfg.flash.enabled = true;
    let saved = serde_json::to_value(&cfg).unwrap();

    strip_frame(&ctx, &cfg, 0.0, vec![]);
    let _ = ctx.run(
        egui::RawInput {
            time: Some(0.0),
            ..Default::default()
        },
        trigger_reminder,
    );
    strip_frame(&ctx, &cfg, 2.0, vec![]);
    let _ = ctx.run(
        egui::RawInput {
            time: Some(2.0),
            ..Default::default()
        },
        trigger_reminder,
    );
    strip_frame(&ctx, &cfg, 3.0, vec![]);
    assert!(reminder_left(&ctx).is_some(), "still showing at 3s");
    strip_frame(&ctx, &cfg, 5.0, vec![]);
    assert!(reminder_left(&ctx).is_none(), "gone at 5s");
    assert_eq!(
        serde_json::to_value(&cfg).unwrap(),
        saved,
        "schedule and config untouched"
    );
}

// -- layout and recovery -------------------------------------------------

#[test]
fn layout_and_recovery_missing_monitor_neither_panics_nor_writes() {
    let ctx = egui::Context::default();
    setup_custom_fonts(&ctx);
    let mut cfg = AppConfig::default();
    cfg.notch.monitor_index = 99;
    cfg.flash.monitor_index = 99;
    let saved = serde_json::to_value(&cfg).unwrap();
    let mut changed = false;
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            SettingsApp::sec_notch_place(ui, &mut cfg, &mut changed);
        });
    });
    assert!(!changed);
    assert_eq!(serde_json::to_value(&cfg).unwrap(), saved);
}

#[test]
fn layout_and_recovery_zero_vertical_offset_is_kept_as_the_fused_edge() {
    let mut cfg = AppConfig::default();
    cfg.notch.offset_y = 0;
    let (round, _) = AppConfig::from_saved_json(&serde_json::to_string(&cfg).unwrap()).unwrap();
    assert_eq!(
        round.notch.offset_y, 0,
        "zero survives a save, so the edge stays fused"
    );
}

// -- deck and replacement ------------------------------------------------

fn deck_row(
    ctx: &egui::Context,
    kind: SlideKind,
    on: &mut Vec<SlideKind>,
    showing: bool,
) -> (Rect, f32) {
    let mut out = (Rect::NOTHING, 0.0);
    let _ = ctx.run(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(720.0, 200.0),
            )),
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let count = on.len();
                let row = SettingsApp::feature_row(
                    ui,
                    kind,
                    on,
                    count,
                    false,
                    showing,
                    None::<fn(&mut egui::Ui)>,
                );
                out = (row.rect, row.switch_left);
            });
        },
    );
    out
}

#[test]
fn deck_and_replacement_toggling_moves_nothing_more_than_a_point() {
    let ctx = egui::Context::default();
    setup_custom_fonts(&ctx);
    let mut on = vec![SlideKind::Clock, SlideKind::Media];
    let (on_rect, on_switch) = deck_row(&ctx, SlideKind::Media, &mut on, false);
    let mut off = vec![SlideKind::Clock];
    let (off_rect, off_switch) = deck_row(&ctx, SlideKind::Media, &mut off, false);
    let (showing_rect, showing_switch) = deck_row(&ctx, SlideKind::Media, &mut on, true);
    for (rect, switch) in [(off_rect, off_switch), (showing_rect, showing_switch)] {
        assert!((rect.height() - on_rect.height()).abs() <= 1.0);
        assert!((switch - on_switch).abs() <= 1.0, "switch column stays put");
    }
    assert!(on_rect.height() >= control_pages::DECK_ROW_HEIGHT);
}

#[test]
fn deck_and_replacement_preview_follows_enabled_order_and_remembers_by_kind() {
    use control_pages::deck_preview;
    let order = [SlideKind::Clock, SlideKind::Media, SlideKind::Timer];
    assert_eq!(
        deck_preview(None, &order, &[SlideKind::Timer, SlideKind::Media]),
        Some(SlideKind::Media)
    );
    assert_eq!(
        deck_preview(
            Some(SlideKind::Timer),
            &order,
            &[SlideKind::Timer, SlideKind::Media]
        ),
        Some(SlideKind::Timer)
    );
    // The chosen one switched off: back to the first that is on.
    assert_eq!(
        deck_preview(Some(SlideKind::Timer), &order, &[SlideKind::Clock]),
        Some(SlideKind::Clock)
    );
    assert_eq!(deck_preview(None, &order, &[]), None);
}

#[test]
fn deck_and_replacement_order_and_options_survive_reload() {
    let mut cfg = AppConfig::default();
    let mut order = cfg.notch.deck_order();
    order.reverse();
    let on = |k: SlideKind| k != SlideKind::Clock;
    cfg.notch.set_deck(order.clone(), on);
    cfg.notch.media.live_wave = !cfg.notch.media.live_wave;
    let (back, _) = AppConfig::from_saved_json(&serde_json::to_string(&cfg).unwrap()).unwrap();
    assert_eq!(back.notch.deck_order(), cfg.notch.deck_order());
    assert_eq!(back.notch.slides, cfg.notch.slides);
    assert_eq!(back.notch.media.live_wave, cfg.notch.media.live_wave);
}

// -- stage and shape presets ---------------------------------------------

#[test]
fn stage_retargets_six_tiles_then_eleven_and_the_choice_never_hides() {
    assert_eq!(shape_tile_list(false, ShapePreset::Classic).len(), 6);
    assert_eq!(
        &shape_tile_list(false, ShapePreset::Classic)[..],
        &ShapePreset::PICKS[..6]
    );
    assert_eq!(shape_tile_list(true, ShapePreset::Classic).len(), 11);
    // "Show fewer" with a later shape chosen keeps that shape on screen.
    let folded = shape_tile_list(false, ShapePreset::Bevel);
    assert_eq!(folded.len(), 7);
    assert!(folded.contains(&ShapePreset::Bevel));
    // Custom has no tile and adds none.
    assert_eq!(shape_tile_list(false, ShapePreset::Custom).len(), 6);
}

#[test]
fn stage_retargets_hover_previews_a_copy_and_writes_nothing() {
    let ctx = egui::Context::default();
    setup_custom_fonts(&ctx);
    let mut cfg = AppConfig::default();
    cfg.settings_window.view = SettingsView::New;
    let saved = serde_json::to_value(&cfg).unwrap();
    let mut changed = false;
    for _ in 0..3 {
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(900.0, 900.0),
                )),
                ..Default::default()
            },
            |ctx| {
                slots::SHAPE_HOVER.set(ctx, ShapePreset::Tab);
                egui::CentralPanel::default().show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        SettingsApp::sec_notch_shape(ui, &mut cfg, &mut changed);
                    });
                });
            },
        );
    }
    assert!(!changed);
    assert_eq!(serde_json::to_value(&cfg).unwrap(), saved);
}

#[test]
fn shape_sliders_edit_only_the_selected_state_and_details_are_visible() {
    let ctx = egui::Context::default();
    setup_custom_fonts(&ctx);
    theme::apply_style(&ctx, theme::Palette::opaque(false, [0.5, 0.4, 0.9, 1.]));
    let mut cfg = AppConfig::default();
    cfg.settings_window.view = SettingsView::New;
    cfg.notch.shape.corner_radius = 1.;
    cfg.notch.shape.corner_radius_open = 2.;
    for expanded in [false, true] {
        set_expanded(&ctx, expanded);
        let before = cfg.notch.shape;
        let mut changed = false;
        let mut render = |events| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(900., 1100.),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        SettingsApp::sec_notch_shape(ui, &mut cfg, &mut changed);
                    });
                },
            )
        };
        let frame = render(vec![]);
        let shadow = frame
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "Shadow" => {
                    Some(t.visual_bounding_rect().center().y)
                }
                _ => None,
            })
            .unwrap();
        let rules: Vec<_> = frame
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::LineSegment { points, .. } if points[1].x - points[0].x > 800. => {
                    Some(points[0].y)
                }
                _ => None,
            })
            .collect();
        let bottom = rules[rules.len() - 1];
        let top = rules[rules.len() - 2];
        assert!(
            (shadow - (top + bottom) / 2.).abs() <= 1.5,
            "Shadow {shadow} between {top} and {bottom}"
        );
        let reset = frame
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Rect(r) if r.rect.top() > bottom && r.rect.width() > 90. => {
                    Some(r.rect)
                }
                _ => None,
            })
            .expect("Reset to Classic");
        assert!((reset.top() - bottom - ROW_PAD_Y).abs() < 1.);
        let visible: Vec<_> = frame
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some(t.galley.text()),
                _ => None,
            })
            .collect();
        assert!(!visible.contains(&"More shape options"));
        for label in [
            "Corner style",
            "Brackets",
            "Bevel",
            "Tab",
            "Outline strength",
            "Sheen",
            "Shadow",
        ] {
            assert!(visible.contains(&label), "missing {label}");
        }
        let labels: Vec<_> = frame
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "Corner radius" => {
                    Some(t.visual_bounding_rect())
                }
                _ => None,
            })
            .collect();
        assert_eq!(labels.len(), 1);
        let pos = egui::pos2(640., labels[0].center().y);
        for pressed in [true, false] {
            render(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
        assert!(changed);
        assert_eq!(
            cfg.notch.shape.corner_radius != before.corner_radius,
            !expanded
        );
        assert_eq!(
            cfg.notch.shape.corner_radius_open != before.corner_radius_open,
            expanded
        );
    }
}

#[test]
fn stage_retargets_every_preset_commit_is_one_transaction() {
    for preset in ShapePreset::PICKS {
        let mut cfg = AppConfig::default();
        let mut history = history::History::default();
        let before = serde_json::to_value(&cfg).unwrap();
        cfg.notch.shape.apply_preset(preset);
        let after = serde_json::to_value(&cfg).unwrap();
        // A click is one gesture: recorded once, even over several frames.
        history.record(&before, &after, Some(1));
        history.record(&after, &after, Some(1));
        let expected = usize::from(before != after);
        assert_eq!(history.len().0, expected, "{preset:?}");
    }
}

// -- the stage -----------------------------------------------------------

/// One frame of the stage alone at a 720×480 window.
fn stage_frame(
    ctx: &egui::Context,
    cfg: &AppConfig,
    time: f64,
    events: Vec<egui::Event>,
) -> notch_preview::StageAction {
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(720.0, 480.0),
        )),
        time: Some(time),
        events,
        ..Default::default()
    };
    let mut action = notch_preview::StageAction::None;
    let on = [SlideKind::Clock, SlideKind::Media];
    let _ = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            action = notch_preview::stage(
                ui,
                notch_preview::StageInput {
                    cfg,
                    widget: Some(SlideKind::Media),
                    on: &on,
                    banner: None,
                    blocked: false,
                },
                notch_preview::compact_height(ui.available_height()),
            );
        });
    });
    action
}

/// How open the stage's notch is.
fn expand_now(ctx: &egui::Context) -> f32 {
    notch_preview::stage_expand(ctx).expect("stage drawn")
}

/// Frames at 60 Hz from `from` for `secs`; returns the time reached.
fn run_stage(ctx: &egui::Context, cfg: &AppConfig, from: f64, secs: f64) -> f64 {
    let frames = (secs * 60.0).round() as usize;
    let mut time = from;
    for _ in 0..frames {
        time += 1.0 / 60.0;
        stage_frame(ctx, cfg, time, vec![]);
    }
    time
}

fn body_size(ctx: &egui::Context) -> Vec2 {
    slots::PREVIEW_RECTS.get(ctx).expect("stage drawn").1.size()
}

fn close_to(a: Vec2, b: Vec2) -> bool {
    (a - b).length() < 0.05
}

fn set_expanded(ctx: &egui::Context, expanded: bool) {
    let mut state = notch_preview::stage_state(ctx);
    state.expanded = expanded;
    notch_preview::set_stage_state(ctx, state);
}

/// The scale that fits `size` (plus the shoulders either side) into the
/// stage's room, never enlarging.
fn stage_fit(ctx: &egui::Context, cfg: &AppConfig, size: (f32, f32), t: f32) -> f32 {
    let (frame, _) = slots::PREVIEW_RECTS.get(ctx).expect("stage drawn");
    let room = Vec2::new(frame.width() - 32.0, frame.height() - 48.0 - 8.0);
    let flare = cfg.notch.shape.shoulder_at(t);
    (room.x / (size.0 + 2.0 * flare))
        .min(room.y / size.1)
        .min(1.0)
}

#[test]
fn stage_opens_and_closes_on_the_notch_springs_to_its_real_sizes() {
    use crate::notch::frame;
    let ctx = egui::Context::default();
    setup_custom_fonts(&ctx);
    let cfg = AppConfig::default();
    let saved = serde_json::to_value(&cfg).unwrap();

    // The first frame shows the notch at rest, not growing in.
    stage_frame(&ctx, &cfg, 0.0, vec![]);
    assert_eq!(expand_now(&ctx), 0.0, "rests closed");
    let (w, h) = frame::slide_collapsed_size(&cfg, SlideKind::Media);
    assert!(
        close_to(body_size(&ctx), Vec2::new(w, h)),
        "the resting pill at its own size: {:?}",
        body_size(&ctx)
    );

    set_expanded(&ctx, true);
    let time = run_stage(&ctx, &cfg, 1.0, 0.05);
    let mid = expand_now(&ctx);
    assert!(mid > 0.0 && mid < 1.0, "on its way: {mid}");
    let time = run_stage(&ctx, &cfg, time, 1.5);
    assert_eq!(expand_now(&ctx), 1.0, "open");
    let open = frame::slide_expanded_size(&cfg, SlideKind::Media);
    let scale = stage_fit(&ctx, &cfg, open, 1.0);
    assert!(
        close_to(body_size(&ctx), Vec2::new(open.0, open.1) * scale),
        "the panel at its own proportions: {:?}",
        body_size(&ctx)
    );

    set_expanded(&ctx, false);
    run_stage(&ctx, &cfg, time, 1.5);
    assert_eq!(expand_now(&ctx), 0.0, "resting again");
    assert!(close_to(body_size(&ctx), Vec2::new(w, h)));

    assert_eq!(
        serde_json::to_value(&cfg).unwrap(),
        saved,
        "no config writes"
    );
}

#[test]
fn stage_grows_from_rest_to_open_without_bulging() {
    let ctx = egui::Context::default();
    setup_custom_fonts(&ctx);
    let cfg = AppConfig::default();
    stage_frame(&ctx, &cfg, 0.0, vec![]);
    let rest = body_size(&ctx);

    set_expanded(&ctx, true);
    let mut sizes = vec![rest];
    let mut time = 1.0;
    for _ in 0..90 {
        time = run_stage(&ctx, &cfg, time, 1.0 / 60.0);
        sizes.push(body_size(&ctx));
    }
    assert_eq!(expand_now(&ctx), 1.0, "open");
    let open = body_size(&ctx);
    // On the way the notch never shows wider or taller than both ends.
    for size in &sizes {
        assert!(
            size.x <= rest.x.max(open.x) + 0.5 && size.y <= rest.y.max(open.y) + 0.5,
            "bulged to {size:?} between {rest:?} and {open:?}"
        );
    }
}

#[test]
fn stage_reverses_mid_flight_without_a_jump() {
    let ctx = egui::Context::default();
    setup_custom_fonts(&ctx);
    let cfg = AppConfig::default();
    stage_frame(&ctx, &cfg, 0.0, vec![]);
    set_expanded(&ctx, true);
    let time = run_stage(&ctx, &cfg, 1.0, 0.1);
    let mid = expand_now(&ctx);
    assert!(mid > 0.0 && mid < 1.0, "mid-flight: {mid}");

    set_expanded(&ctx, false);
    let time = run_stage(&ctx, &cfg, time, 1.0 / 60.0);
    let turned = expand_now(&ctx);
    assert!((turned - mid).abs() < 0.1, "no jump: {mid} → {turned}");
    run_stage(&ctx, &cfg, time, 1.5);
    assert_eq!(expand_now(&ctx), 0.0);
}

#[test]
fn stage_never_enlarges_the_notch_and_keeps_its_proportions() {
    use crate::notch::frame;
    let ctx = egui::Context::default();
    setup_custom_fonts(&ctx);
    let mut cfg = AppConfig::default();
    // A panel too tall for the stage: it shrinks as a whole.
    cfg.notch.media.panel_height = 600;
    stage_frame(&ctx, &cfg, 0.0, vec![]);
    let (w, h) = frame::slide_collapsed_size(&cfg, SlideKind::Media);
    assert!(close_to(body_size(&ctx), Vec2::new(w, h)), "rest at 1:1");

    set_expanded(&ctx, true);
    run_stage(&ctx, &cfg, 1.0, 1.5);
    let open = frame::slide_expanded_size(&cfg, SlideKind::Media);
    let size = body_size(&ctx);
    assert!(size.y < open.1, "fits the stage: {size:?}");
    assert!(
        (size.x / size.y - open.0 / open.1).abs() < 0.01,
        "same proportions: {size:?} vs {open:?}"
    );
}

#[test]
fn stage_cycle_wraps_over_enabled_widgets_only() {
    use notch_preview::cycle;
    let on = [SlideKind::Clock, SlideKind::Media, SlideKind::Timer];
    assert_eq!(
        cycle(&on, Some(SlideKind::Timer), true),
        Some(SlideKind::Clock)
    );
    assert_eq!(
        cycle(&on, Some(SlideKind::Clock), false),
        Some(SlideKind::Timer)
    );
    assert_eq!(
        cycle(&on, Some(SlideKind::Clock), true),
        Some(SlideKind::Media)
    );
    // A widget that is off is never landed on; from it, start at the first.
    assert_eq!(
        cycle(&on, Some(SlideKind::Calendar), true),
        Some(SlideKind::Clock)
    );
    assert_eq!(cycle(&[], Some(SlideKind::Clock), true), None);
}

#[test]
fn stage_hover_waits_for_the_delay_and_leaving_cancels() {
    let mut state = notch_preview::StageState::default();
    assert!(state.hover(true, 10.0, 0.3).is_some());
    assert!(!state.open(), "not before the delay");
    assert!(state.hover(true, 10.2, 0.3).is_some());
    assert_eq!(state.hover(true, 10.3, 0.3), None);
    assert!(state.open(), "open after the delay");
    state.hover(false, 10.4, 0.3);
    assert!(!state.open(), "leave closes");
    // A new hover waits the full delay again.
    assert!(state.hover(true, 11.0, 0.3).is_some());
    state.hover(false, 11.1, 0.3);
    assert!(state.hover(true, 11.2, 0.3).is_some());
    assert!(!state.open());
}

#[test]
fn stage_compact_leaves_two_editor_rows_at_the_minimum_window() {
    // 720×480 window, less the title bar and page header.
    for available in [300.0_f32, 360.0, 400.0, 900.0] {
        let h = notch_preview::compact_height(available);
        assert!(h >= 96.0, "{available}: {h}");
        if available >= 256.0 {
            assert!(available - h >= 160.0, "{available}: {h}");
        }
        assert!(h <= 238.0, "{available}: {h}");
    }
}

#[test]
fn stage_shrink_leaves_the_large_preview() {
    let ctx = egui::Context::default();
    let mut state = notch_preview::stage_state(&ctx);
    state.enlarged = true;
    notch_preview::set_stage_state(&ctx, state);
    assert!(notch_preview::shrink(&ctx));
    assert!(!notch_preview::stage_state(&ctx).enlarged);
    assert!(!notch_preview::shrink(&ctx), "already small");
}

#[test]
fn consent_order_sample_alert_counts_from_the_last_press_and_posts_nothing() {
    let ctx = egui::Context::default();
    setup_custom_fonts(&ctx);
    let cfg = AppConfig::default();
    let saved = serde_json::to_value(&cfg).unwrap();
    let press = |time: f64| {
        let _ = ctx.run(
            egui::RawInput {
                time: Some(time),
                ..Default::default()
            },
            |ctx| notch_preview::trigger_alert(ctx, 3.0),
        );
    };
    press(0.0);
    stage_frame(&ctx, &cfg, 2.0, vec![]);
    press(2.0);
    stage_frame(&ctx, &cfg, 4.0, vec![]);
    assert!(
        notch_preview::alert_left(&ctx).is_some(),
        "3 s from the last press"
    );
    stage_frame(&ctx, &cfg, 5.1, vec![]);
    assert!(notch_preview::alert_left(&ctx).is_none());
    assert_eq!(serde_json::to_value(&cfg).unwrap(), saved);
}

#[test]
fn stage_alert_is_the_real_alert_pill_and_never_reaches_the_desktop() {
    use crate::notch::frame;
    let ctx = egui::Context::default();
    setup_custom_fonts(&ctx);
    let cfg = AppConfig::default();
    stage_frame(&ctx, &cfg, 0.0, vec![]);
    // Pressed with the stage open: it comes back to rest to show the alert.
    set_expanded(&ctx, true);
    let time = run_stage(&ctx, &cfg, 0.0, 1.0);
    let _ = ctx.run(
        egui::RawInput {
            time: Some(time),
            ..Default::default()
        },
        |ctx| notch_preview::trigger_alert(ctx, 4.0),
    );
    assert!(!notch_preview::stage_state(&ctx).expanded);
    let time = run_stage(&ctx, &cfg, time, 1.5);
    let (w, h) = frame::TOAST_SIZE;
    assert!(
        close_to(body_size(&ctx), Vec2::new(w, h)),
        "the alert pill: {:?}",
        body_size(&ctx)
    );
    assert!(crate::notch::notify::global_store()
        .read()
        .active_toast
        .is_none());
    // Once it has run its time the pill goes back to the widget.
    run_stage(&ctx, &cfg, time, 4.0);
    let rest = frame::slide_collapsed_size(&cfg, SlideKind::Media);
    assert!(close_to(body_size(&ctx), Vec2::new(rest.0, rest.1)));
}

// -- replacement and finder values ----------------------------------------

#[test]
fn deck_and_replacement_wallpaper_pick_keeps_the_old_until_the_new_opens() {
    use wallpaper::{replacement, Pick};
    let opens = |p: &str| p.ends_with(".png");
    assert!(matches!(replacement(None, opens), Pick::Kept));
    assert!(matches!(
        replacement(Some("broken.heic".into()), opens),
        Pick::Failed
    ));
    // A after B: the last pick that opens is the one kept.
    let mut path = String::from("old.png");
    for pick in ["a.png", "b.png", "bad.txt"] {
        if let Pick::Replaced(p) = replacement(Some(pick.into()), opens) {
            path = p;
        }
    }
    assert_eq!(path, "b.png");
}

#[test]
fn finder_and_history_rows_show_values_but_never_private_text() {
    let mut cfg = AppConfig {
        overlay_enabled: true,
        text: "PRIVATE-MESSAGE".into(),
        ..Default::default()
    };
    cfg.wallpaper.path = "C:/Users/someone/PRIVATE.png".into();
    let mut values = 0;
    for view in [
        SettingsView::Old,
        SettingsView::New,
        SettingsView::Experimental,
    ] {
        for page in pages_for(view) {
            for section in page.sections {
                if let Some(v) = finder_value(section, &cfg) {
                    values += 1;
                    assert!(
                        !v.contains("PRIVATE"),
                        "{} › {}: {v}",
                        page.title,
                        section.title
                    );
                    assert!(!v.contains(":/"), "{} › {}: {v}", page.title, section.title);
                }
            }
        }
    }
    assert!(values > 0, "some rows show a value");
}

#[test]
fn separate_samples_flash_preview_requests_once_per_press() {
    let ctx = egui::Context::default();
    setup_custom_fonts(&ctx);
    let presses = std::cell::Cell::new(0);
    let area = std::cell::Cell::new(Rect::NOTHING);
    let frame = |time: f64, events: Vec<egui::Event>| {
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(720.0, 480.0),
                )),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let top = ui.cursor().min;
                    if SettingsApp::sec_flash_preview(ui) {
                        presses.set(presses.get() + 1);
                    }
                    area.set(Rect::from_min_max(top, top + Vec2::new(40.0, 14.0)));
                });
            },
        );
    };
    frame(0.0, vec![]);
    frame(0.1, vec![]);
    assert_eq!(presses.get(), 0, "drawing requests nothing");
    let at = area.get().center();
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    frame(0.2, vec![egui::Event::PointerMoved(at), button(true)]);
    frame(0.3, vec![button(false)]);
    frame(0.4, vec![]);
    assert_eq!(presses.get(), 1, "one press, one flash");
}

#[test]
fn setting_rows_center_labels_and_controls_between_dividers() {
    let ctx = egui::Context::default();
    setup_custom_fonts(&ctx);
    for light in [false, true] {
        let palette = theme::Palette::opaque(light, [0.5, 0.4, 0.9, 1.]);
        theme::set(palette);
        theme::apply_style(&ctx, palette);
        let mut edges = vec![];
        let mut centers = vec![];
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.set_width(540.);
                edges.push(ui.cursor().top());
                SettingsApp::card_begin(ui, ui.cursor().left(), ui.cursor().left() + 540.);
                SettingsApp::row_inline(ui, "Interaction sounds", |ui| {
                    centers.push(ui.toggle(&mut true, "").rect.center().y);
                });
                edges.push(ui.cursor().top());
                SettingsApp::row_select(ui, "Theme", Some("Changes this window only."), |ui| {
                    centers.push(
                        controls::combo("test-theme")
                            .selected_text("Dark")
                            .show_ui(ui, |_| {})
                            .rect
                            .center()
                            .y,
                    );
                });
                edges.push(ui.cursor().top());
                SettingsApp::row_inline(ui, "Updates", |ui| {
                    centers.push(controls::small_button(ui, "Open").rect.center().y);
                });
                SettingsApp::card_end(ui);
                edges.push(ui.cursor().top());
            });
        });
        let text = |label: &str| {
            out.shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => {
                        Some(t.visual_bounding_rect())
                    }
                    _ => None,
                })
                .unwrap()
        };
        let labels = [
            text("Interaction sounds"),
            text("Theme").union(text("Changes this window only.")),
            text("Updates"),
        ];
        for (i, label) in labels.iter().enumerate() {
            let mid = (edges[i] + edges[i + 1]) / 2.;
            assert!(
                (centers[i] - mid).abs() <= 1. && (label.center().y - mid).abs() <= 1.5,
                "row {i} midpoint {mid}, control {}, text {label:?}",
                centers[i]
            );
        }
    }
}

#[test]
fn previews_stop_when_settings_is_hidden_and_resume_on_show() {
    let ctx = egui::Context::default();
    let mut cfg = AppConfig::default();
    cfg.settings_window.view = SettingsView::New;
    cfg.control_center = true;
    let mut app = SettingsApp::with_context(&ctx, Arc::new(RwLock::new(cfg)), true);
    for page in [PageId::Appearance, PageId::ControlCenter] {
        app.active = NEW_PAGES.iter().position(|p| p.id == page).unwrap();
        for (visible, minimized) in [(true, false), (false, false), (true, true), (true, false)] {
            app.on_screen = visible;
            slots::PREVIEW_RECTS.take(&ctx);
            let mut input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::from(WINDOW_SIZE),
                )),
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&input.viewport_id)
                .unwrap()
                .minimized = Some(minimized);
            let _ = ctx.run(input, |c| {
                app.render_settings(c, |_| panic!("unexpected save"))
            });
            assert_eq!(
                slots::PREVIEW_RECTS.get(&ctx).is_some(),
                visible && !minimized
            );
        }
    }
    feature_preview::release();
    notch_preview::release_stage();
}

#[test]
fn editor_fits_the_narrowest_content_column() {
    let ctx = egui::Context::default();
    let mut cfg = AppConfig::default();
    cfg.notch.click_through = true;
    cfg.notch.offset_x = 84;
    cfg.overlay_enabled = true;
    cfg.flash.enabled = true;
    cfg.dock.enabled = true;
    cfg.control_center = true;
    cfg.window_swipe = true;
    cfg.settings_window.window_swipe_seen = true;
    cfg.settings_window.dock_features_seen = true;
    let cfg = Arc::new(RwLock::new(cfg));
    let mut app = SettingsApp::with_context(&ctx, cfg.clone(), true);
    let mut errors = vec![];
    for view in [
        SettingsView::Old,
        SettingsView::New,
        SettingsView::Experimental,
    ] {
        cfg.write().settings_window.view = view;
        for (index, page) in pages_for(view).iter().enumerate() {
            app.active = index;
            for tab in 0..page.tabs.len().max(1) {
                ctx.data_mut(|d| d.insert_temp(tab_memory(view, index), tab));
                for (w, theme) in [
                    (720., SettingsTheme::Light),
                    (900., SettingsTheme::Light),
                    (1140., SettingsTheme::Light),
                    (720., SettingsTheme::GlassTint),
                    (900., SettingsTheme::Dark),
                    (1140., SettingsTheme::Dark),
                    (1440., SettingsTheme::Dark),
                ] {
                    cfg.write().settings_window.theme = theme;
                    slots::PREVIEW_RECTS.take(&ctx);
                    let out = ctx.run(
                        egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(
                                egui::Pos2::ZERO,
                                Vec2::new(w, 480.),
                            )),
                            ..Default::default()
                        },
                        |c| app.render_settings(c, |_| panic!("passive render attempted to save")),
                    );
                    if view != SettingsView::Old && index != prefs_page(view) {
                        let (frame, body) =
                            slots::PREVIEW_RECTS.get(&ctx).expect("preview rendered");
                        assert_eq!(
                            frame.width() < w * 0.65,
                            view == SettingsView::Experimental && w >= 1140.
                        );
                        assert!(
                            (frame.center().x - body.center().x).abs() < 0.01,
                            "{} tab {tab}",
                            page.title
                        );
                    }
                    let fit = slots::PAGE_FIT.get(&ctx).unwrap();
                    assert!(
                        fit.bar_gap >= 5.0,
                        "expanded scrollbar overlaps {view:?} {} tab {tab} at {w}",
                        page.title
                    );
                    let overflow = fit.overflow;
                    if overflow > 1. {
                        errors.push(format!(
                            "{view:?} {} tab {tab} at {w}: {overflow}",
                            page.title
                        ));
                    }
                    let texts: Vec<_> = out
                        .shapes
                        .iter()
                        .filter_map(|s| match &s.shape {
                            egui::Shape::Text(t) => {
                                Some((t.galley.text(), t.visual_bounding_rect()))
                            }
                            _ => None,
                        })
                        .collect();
                    let title = texts
                        .iter()
                        .find(|(text, r)| *text == page.title && r.top() < 50.)
                        .unwrap()
                        .1;
                    let selector = slots::VIEW_SWITCH_RECT.get(&ctx).unwrap();
                    let bar = slots::TITLE_BAR_RECT.get(&ctx).unwrap();
                    // Click-through is on: on notch pages its way back sits on its own line
                    // under the title bar, never crowding the bar itself.
                    let rescue: Vec<_> = texts
                        .iter()
                        .filter(|(text, _)| {
                            *text == "Clicks pass through the notch"
                                || *text == "Turn off"
                                || (*text == "Reset controls" && page.title != "Behaviour")
                        })
                        .collect();
                    // Pages about anything else do not carry it.
                    if page.feature == Feature::Notch {
                        assert!(rescue.len() >= 2, "{view:?} {} at {w}", page.title);
                    } else {
                        assert!(rescue.is_empty(), "{view:?} {} at {w}", page.title);
                    }
                    for (text, r) in rescue {
                        assert!(r.top() >= bar.bottom(), "{text} overlaps the title bar");
                        assert!(r.right() <= w, "{text} runs off the window at {w}");
                    }
                    // The accent swatches never run under their label: they
                    // sit beside it, or on a line of their own under it.
                    for label in ["Notch accent colour", "Settings accent colour"] {
                        let Some((_, label_rect)) = texts.iter().find(|(t, _)| *t == label) else {
                            continue;
                        };
                        let first_dot = out
                            .shapes
                            .iter()
                            .filter_map(|s| match &s.shape {
                                egui::Shape::Circle(c)
                                    if (7.0..=11.5).contains(&c.radius)
                                        && (c.center.y - label_rect.center().y).abs() < 12. =>
                                {
                                    Some(c.center.x - c.radius)
                                }
                                _ => None,
                            })
                            .reduce(f32::min);
                        if let Some(left) = first_dot {
                            assert!(
                                label_rect.right() + 8. <= left,
                                "{view:?} {} tab {tab} at {w}: swatches cover {label}",
                                page.title
                            );
                        }
                    }

                    assert_eq!(selector.center(), bar.center());
                    if view == SettingsView::New && index != prefs_page(view) {
                        let (preview, _) = slots::PREVIEW_RECTS.get(&ctx).unwrap();
                        assert!((selector.center().x - preview.center().x).abs() < 0.1);
                    }
                    assert!(title.right() + 40. < selector.left());
                }
            }
        }
    }
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn split_preview_grows_reverses_and_keeps_pods_off_the_pill() {
    use crate::notch::frame;
    let ctx = egui::Context::default();
    setup_custom_fonts(&ctx);
    let mut cfg = AppConfig::default();
    cfg.notch.split.left = Some(SlideKind::Clock);
    cfg.notch.split.right = Some(SlideKind::Usage);
    let width = |time, cfg: &AppConfig| {
        stage_frame(&ctx, cfg, time, vec![]);
        let (frame, body) = slots::PREVIEW_RECTS.get(&ctx).unwrap();
        assert!((frame.center().x - body.center().x).abs() < 0.01);
        body.width()
    };
    // Width in the pill's own heights, unchanged by the stage's fit.
    let shape = |time, cfg: &AppConfig| {
        stage_frame(&ctx, cfg, time, vec![]);
        let size = body_size(&ctx);
        size.x / size.y
    };
    let rest = frame::slide_collapsed_size(&cfg, SlideKind::Media).0;
    assert!((width(0., &cfg) - rest).abs() < 0.05);

    cfg.notch.split.enabled = true;
    let time = run_stage(&ctx, &cfg, 1.0, 0.1);
    let mid = width(time, &cfg);
    assert!(mid > rest, "growing: {mid}");
    cfg.notch.split.enabled = false;
    let time = run_stage(&ctx, &cfg, time, 1.0 / 60.0);
    let turned = width(time, &cfg);
    assert!((turned - mid).abs() < 12.0, "no jump: {mid} → {turned}");
    let time = run_stage(&ctx, &cfg, time, 1.5);
    assert!((width(time, &cfg) - rest).abs() < 0.05, "back to the pill");

    cfg.notch.split.enabled = true;
    let time = run_stage(&ctx, &cfg, time, 1.5);
    let split = width(time, &cfg);
    assert!(split > rest + 50.0, "both segments in: {split}");
    // Pods sit beside the pill, never in it. The stage may shrink the
    // whole notch to fit them, keeping the pill's proportions.
    let pill = shape(time, &cfg);
    cfg.notch.pods.enabled = true;
    let time = run_stage(&ctx, &cfg, time, 1.5);
    let with_pods = shape(time, &cfg);
    assert!((with_pods - pill).abs() < 0.01, "{pill} vs {with_pods}");
}

#[test]
fn preview_stays_centered_despite_desktop_placement() {
    let ctx = egui::Context::default();
    setup_custom_fonts(&ctx);
    let mut cfg = AppConfig::default();
    cfg.notch.offset_x = 84;
    cfg.notch.offset_y = 9;
    cfg.notch.align = crate::config::NotchAlign::Right;
    for (i, open) in [false, true, true, false, false].into_iter().enumerate() {
        set_expanded(&ctx, open);
        stage_frame(&ctx, &cfg, i as f64, vec![]);
        let (frame, body) = slots::PREVIEW_RECTS.get(&ctx).unwrap();
        assert!((frame.center().x - body.center().x).abs() < 0.01);
        assert!(frame.contains_rect(body));
    }
}
#[test]
fn opening_size_matches_demo_and_fits_small_work_areas() {
    assert_eq!(fit_window([1920., 1040.]), [1140., 820.]);
    assert_eq!(fit_window([1280., 720.]), [1140., 676.]);
    assert_eq!(fit_window([1000., 600.]), [960., 564.]);
}

#[test]
fn title_icons_switch_all_three_layouts_and_preserve_click_through() {
    let ctx = egui::Context::default();
    let mut config = AppConfig::default();
    config.notch.click_through = true;
    let cfg = Arc::new(RwLock::new(config));
    let mut app = SettingsApp::with_context(&ctx, cfg.clone(), false);
    app.active = 0;
    let mut saved = Vec::new();
    let mut render = |events| {
        let out = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::from(WINDOW_SIZE),
                )),
                events,
                ..Default::default()
            },
            |c| {
                app.render_settings(c, |v| {
                    saved.push(v.settings_window.view);
                    Ok(())
                })
            },
        );
        out.shapes.into_iter().find_map(|shape| match shape.shape {
            egui::Shape::Callback(cb) => Some(cb.rect),
            _ => None,
        })
    };
    assert!(render(vec![]).is_none());
    let header = || {
        let brand = slots::BRAND_RECT.get(&ctx).unwrap();
        let switch = slots::VIEW_SWITCH_RECT.get(&ctx).unwrap();
        let bell = slots::BELL_RECT.get(&ctx).unwrap();
        (brand.center().y, switch, bell)
    };
    let initial = header();
    assert_eq!(initial.1.center().x, (WINDOW_SIZE[0] + SIDEBAR_WIDTH) / 2.);
    assert_eq!(initial.0, initial.1.center().y);
    for i in [2, 0, 1] {
        let group = slots::VIEW_SWITCH_RECT.get(&ctx).unwrap();
        let pos = group.left_center() + Vec2::new(group.width() * (i as f32 + 0.5) / 3., 0.);
        for pressed in [true, false] {
            let wave = render(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
            if !pressed {
                let area = wave.expect("capture on the switching click");
                assert!(area.top() > group.bottom());
                assert_eq!(area.width(), WINDOW_SIZE[0]);
            }
        }
        assert!(render(vec![]).is_some(), "paint over the destination");
        let current = header();
        assert_eq!(current.0, initial.0);
        assert_eq!(current.1.center().y, initial.1.center().y);
        assert_eq!(current.2, initial.2);
        assert_eq!(cfg.read().settings_window.view, VIEW_OPTIONS[i].0);
        assert!(cfg.read().notch.click_through);
    }
    assert_eq!(
        saved,
        [
            SettingsView::Experimental,
            SettingsView::Old,
            SettingsView::New
        ]
    );
}

#[test]
fn title_control_maximizes_and_restores_without_editing_settings() {
    let ctx = egui::Context::default();
    let cfg = Arc::new(RwLock::new(AppConfig::default()));
    let mut app = SettingsApp::with_context(&ctx, cfg.clone(), false);
    let pinned = cfg.read().settings_window.pinned;
    // Second button from the right, between minimize and close.
    let pos = egui::pos2(1140. - 30. - 36. - 17., 38.);
    for maximized in [false, true] {
        for step in 0..3 {
            let mut input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::from(WINDOW_SIZE),
                )),
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .maximized = Some(maximized);
            input.events.push(egui::Event::PointerMoved(pos));
            if step != 0 {
                input.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: step == 1,
                    modifiers: Default::default(),
                });
            }
            let out = ctx.run(input, |c| {
                app.render_settings(c, |_| panic!("window controls should not save"))
            });
            if step == 2 {
                let commands = &out.viewport_output[&egui::ViewportId::ROOT].commands;
                assert!(commands.iter().any(|cmd|matches!(cmd,egui::ViewportCommand::Maximized(next) if *next!=maximized)),"{commands:?}");
            }
        }
        assert_eq!(cfg.read().settings_window.pinned, pinned);
    }
}

#[test]
fn github_card_opens_only_the_venu_repository_in_both_sidebar_sizes() {
    for compact in [false, true] {
        let ctx = egui::Context::default();
        setup_custom_fonts(&ctx);
        let mut opened = Vec::new();
        for click in [None, Some(true), Some(false)] {
            let pos = egui::pos2(28., 28.);
            let mut input = egui::RawInput::default();
            input.events.push(egui::Event::PointerMoved(pos));
            if let Some(pressed) = click {
                input.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                });
            }
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.set_width(if compact { 44. } else { 192. });
                    SettingsApp::github_card(ui, compact);
                });
            });
            if let Some(url) = out.platform_output.open_url {
                opened.push(url.url);
            }
        }
        assert_eq!(
            opened,
            ["https://github.com/imnakul/venu---Dynamic-Notch-for-Windows"]
        );
    }
}

#[test]
fn control_center_scrolls_from_preview_to_last_control_and_back() {
    for (view, width, height) in [
        (SettingsView::New, 1140., 820.),
        (SettingsView::Old, 720., 480.),
        (SettingsView::Experimental, 900., 600.),
    ] {
        let ctx = egui::Context::default();
        let mut cfg = AppConfig::default();
        cfg.settings_window.view = view;
        cfg.control_center = true;
        cfg.notch.click_through = true;
        let mut app = SettingsApp::with_context(&ctx, Arc::new(RwLock::new(cfg)), true);
        app.active = pages_for(view)
            .iter()
            .position(|p| p.id == PageId::ControlCenter)
            .unwrap();
        let mut time = 0.;
        let mut render = |events| {
            time += 0.1;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(width, height),
                )),
                time: Some(time),
                events,
                ..Default::default()
            };
            let out = ctx.run(input, |c| {
                app.render_settings(c, |_| panic!("scroll should not save"))
            });
            let stage = slots::PREVIEW_RECTS.get(&ctx).unwrap().0;
            let title = slots::TITLE_BAR_RECT.get(&ctx).unwrap();
            (stage, title, out)
        };
        let (start, title, _) = render(vec![]);
        let wheel = |pos, y| {
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: Vec2::new(0., y),
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        };
        for _ in 0..5 {
            render(wheel(start.center(), -400.));
        }
        let (bottom, bar, out) = render(vec![]);
        assert!(
            bottom.top() < start.top() - 10.,
            "wheel over the preview must move the page in {view:?}"
        );
        assert_eq!(bar, title);
        assert!((bottom.height() - start.height()).abs() < 0.1);
        let label = |s: &str| {
            out.shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(t) if t.galley.text().contains(s) => {
                        let rect = t.visual_bounding_rect();
                        assert!(
                            shape.clip_rect.contains_rect(rect),
                            "{s} is clipped in {view:?}"
                        );
                        Some(rect)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing {s} in {view:?}"))
        };
        let last = label("This preview uses sample data");
        assert!(last.bottom() < height);
        let tab = label("Controls");
        assert!(tab.top() >= bottom.bottom());
        // The preview tools must still answer at their scrolled positions.
        let mut click = |pos| {
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            render(vec![egui::Event::PointerMoved(pos)]);
            render(vec![button(true)]);
            render(vec![button(false)]);
            render(vec![]).0
        };
        click(label("Tray").center());
        assert_eq!(
            ctx.data(|d| d.get_temp::<usize>(egui::Id::new("cc_stage"))),
            Some(1)
        );
        let large = click(bottom.right_bottom() - Vec2::splat(31.));
        assert!(notch_preview::stage_state(&ctx).enlarged);
        assert!(large.height() > start.height());
        let restored = click(large.right_bottom() - Vec2::splat(31.));
        assert!(!notch_preview::stage_state(&ctx).enlarged);
        assert!(
            (restored.top() - bottom.top()).abs() < 1.,
            "{view:?} start {start:?} bottom {bottom:?} restored {restored:?}"
        );
        for _ in 0..5 {
            render(wheel(last.center(), 400.));
        }
        let (back, bar, _) = render(vec![]);
        assert_eq!(bar, title);
        assert!((back.top() - start.top()).abs() < 1.);
        // A physical wheel detent over the calendar should advance the sample
        // list only. Once the last pair is visible, scroll the settings page.
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("cc_stage"), 2usize));
        for _ in 0..8 {
            render(vec![]);
        }
        let detent = |y| {
            vec![
                egui::Event::PointerMoved(start.center()),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: Vec2::new(0., y),
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        };
        for _ in 0..3 {
            render(detent(-1.));
            for _ in 0..4 {
                assert!(
                    (render(vec![]).0.top() - start.top()).abs() < 1.,
                    "page moved with the sample list in {view:?}"
                );
            }
        }
        render(detent(-1.));
        assert!(
            render(vec![]).0.top() < start.top() - 1.,
            "page stuck at list boundary in {view:?}"
        );
        for _ in 0..4 {
            render(detent(1.));
        }
        for _ in 0..6 {
            render(vec![]);
        }
        assert!(
            (render(vec![]).0.top() - start.top()).abs() < 1.,
            "cannot scroll back over the preview in {view:?}"
        );
        feature_preview::release();
    }
}

#[test]
fn notifications_scroll_to_final_actions_and_keep_sidebar_footer() {
    let ctx = egui::Context::default();
    let mut cfg = AppConfig::default();
    cfg.settings_window.view = SettingsView::New;
    cfg.settings_window.theme = SettingsTheme::Light;
    cfg.notch.notifications.enabled = true;
    let mut app = SettingsApp::with_context(&ctx, Arc::new(RwLock::new(cfg)), false);
    app.active = NEW_PAGES
        .iter()
        .position(|p| p.title == "Notifications")
        .unwrap();
    // The actions sit at the end of the last tab, Integration.
    let integration = NEW_PAGES[app.active]
        .tabs
        .iter()
        .position(|(label, _)| *label == "Integration")
        .unwrap();
    ctx.data_mut(|d| d.insert_temp(tab_memory(SettingsView::New, app.active), integration));
    for (width, height) in [(1140., 820.), (720., 480.)] {
        for step in 0..10 {
            let mut input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(width, height),
                )),
                time: Some(if width > 900. { 0. } else { 4. } + step as f64 * 0.1),
                ..Default::default()
            };
            input.events.push(egui::Event::PointerMoved(egui::pos2(
                width * 0.6,
                height - 60.,
            )));
            if step > 0 {
                input.events.push(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: Vec2::new(0., -2500.),
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let out = ctx.run(input, |c| {
                app.render_settings(c, |_| panic!("scroll should not save"))
            });
            if step != 9 {
                continue;
            }
            let find = |label: &str| {
                out.shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(t) if t.galley.text() == label => {
                            Some((t.visual_bounding_rect(), s.clip_rect))
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("missing {label}"))
            };
            for label in ["Send a test notification", "Clear all notifications"] {
                let (r, clip) = find(label);
                assert!(
                    clip.contains_rect(r) && r.bottom() <= height - 28.,
                    "{label} {r:?} {clip:?}"
                );
            }
            assert!(ctx.fonts(|f| f.has_glyph(&egui::FontId::proportional(15.), '♥')));
            let heart = find("♥").0;
            if width > 900. {
                let greeting = find("Jai Shree Krishna").0;
                let version = find(concat!("v", env!("CARGO_PKG_VERSION"))).0;
                assert!(
                    version.right() < greeting.left()
                        && greeting.right() < heart.left()
                        && heart.right() < SIDEBAR_WIDTH
                );
            }
        }
    }
}

#[test]
fn new_view_pages_show_one_section_per_tab_like_appearance() {
    for page in NEW_PAGES {
        // Widgets is a list of widgets, not a set of sections.
        if page.title == "Widgets" {
            assert!(page.tabs.is_empty());
            continue;
        }
        assert_eq!(page.tabs.len(), page.sections.len(), "{}", page.title);
        for (i, (label, first)) in page.tabs.iter().enumerate() {
            assert_eq!(*first, i, "{} › {label}", page.title);
            // Appearance names its last tab for its contents, the rest
            // repeat their section's title.
            if !page.own_cards {
                assert_eq!(*label, page.sections[i].title, "{}", page.title);
            }
        }
    }
}

#[test]
fn the_new_badge_goes_once_the_view_has_been_switched() {
    let ctx = egui::Context::default();
    let mut cfg = AppConfig::default();
    assert!(!cfg.settings_window.view_switch_tried);
    let mut app = SettingsApp::with_context(&ctx, Arc::new(RwLock::new(cfg.clone())), false);
    assert!(!app.switch_view(&ctx, &mut cfg, SettingsView::New));
    assert!(!cfg.settings_window.view_switch_tried);
    assert!(app.switch_view(&ctx, &mut cfg, SettingsView::Old));
    assert!(cfg.settings_window.view_switch_tried);
}

/// The rounded panels a frame painted behind groups of settings on the page.
fn card_panels(app: &mut SettingsApp, ctx: &egui::Context) -> usize {
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(1140., 820.),
        )),
        ..Default::default()
    };
    let out = ctx.run(input, |c| app.render_settings(c, |_| Ok(())));
    let card = theme::card();
    out.shapes
        .iter()
        // The rail has a panel of its own; only the page counts.
        .filter(|s| {
            matches!(&s.shape, egui::Shape::Rect(r)
                if r.fill == card
                    && r.rounding == Rounding::same(crate::design::CONTROL)
                    && r.rect.left() > SIDEBAR_WIDTH)
        })
        .count()
}

#[test]
fn new_view_draws_settings_flat_and_old_view_keeps_its_cards() {
    for view in [SettingsView::New, SettingsView::Old] {
        let ctx = egui::Context::default();
        let mut cfg = AppConfig::default();
        cfg.settings_window.view = view;
        cfg.notch.notifications.enabled = true;
        let mut app = SettingsApp::with_context(&ctx, Arc::new(RwLock::new(cfg)), false);
        for title in ["Layout", "Behaviour", "Notifications", "Preferences"] {
            let Some(p) = pages_for(view).iter().position(|p| p.title == title) else {
                continue;
            };
            app.active = p;
            for tab in 0..pages_for(view)[p].tabs.len().max(1) {
                ctx.data_mut(|d| d.insert_temp(tab_memory(view, p), tab));
                let panels = card_panels(&mut app, &ctx);
                if view == SettingsView::New {
                    assert_eq!(panels, 0, "{title} tab {tab}");
                } else {
                    assert!(panels > 0, "Old View {title} lost its cards");
                }
            }
        }
    }
}

#[test]
fn whats_new_scrollbar_sits_beside_the_cards_not_on_them() {
    let ctx = egui::Context::default();
    setup_custom_fonts(&ctx);
    let cfg = Arc::new(RwLock::new(AppConfig::default()));
    let mut app = SettingsApp::with_context(&ctx, cfg.clone(), false);
    let mut time = 0.0;
    let mut shapes = Vec::new();
    for i in 0..40 {
        time += 0.05;
        // Hover the cards' right edge so the floating bar shows.
        let events = if i > 20 {
            vec![egui::Event::PointerMoved(egui::pos2(
                WINDOW_SIZE[0] - 40.0,
                300.0,
            ))]
        } else {
            vec![]
        };
        let out = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(WINDOW_SIZE[0], 520.0),
                )),
                time: Some(time),
                events,
                ..Default::default()
            },
            |c| {
                let mut guard = cfg.write();
                let _ = app.draw_news(c, &mut guard);
            },
        );
        shapes = out.shapes;
    }
    let panel = ctx
        .memory(|m| m.area_rect(egui::Id::new("whats_new")))
        .expect("panel shown");
    let mut rects = Vec::new();
    fn walk(shape: &egui::Shape, out: &mut Vec<egui::epaint::RectShape>) {
        match shape {
            egui::Shape::Rect(r) => out.push(*r),
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    for clipped in &shapes {
        walk(&clipped.shape, &mut rects);
    }
    let card_right = rects
        .iter()
        .filter(|r| r.fill == theme::card() && panel.contains_rect(r.rect))
        .map(|r| r.rect.right())
        .fold(f32::NAN, f32::max);
    assert!(card_right.is_finite(), "cards drawn");
    let bar = rects
        .iter()
        .filter(|r| {
            r.rect.width() <= 10.0
                && r.rect.height() > 20.0
                && r.rect.left() > panel.center().x
                && panel.contains_rect(r.rect)
        })
        .map(|r| r.rect)
        .reduce(|a, b| a.union(b))
        .expect("scrollbar drawn");
    assert!(
        bar.left() >= card_right + 6.0,
        "a clear gap between the cards ({card_right}) and the bar ({bar:?})"
    );
    assert!(
        bar.right() <= panel.right() - 2.0,
        "the bar stays inside the panel"
    );
}

/// Every text drawn by one frame of `draw` in a plain window.
fn texts_of(cfg: &mut AppConfig, draw: fn(&mut egui::Ui, &mut PageCtx<'_>)) -> Vec<String> {
    let ctx = egui::Context::default();
    setup_custom_fonts(&ctx);
    let mut changed = false;
    let mut preview = wallpaper::PreviewCache::default();
    let mut action = None;
    let mut recording = None;
    let mut texts = Vec::new();
    for _ in 0..2 {
        let out = ctx.run(egui::RawInput::default(), |c| {
            egui::CentralPanel::default().show(c, |ui| {
                draw(
                    ui,
                    &mut PageCtx {
                        cfg,
                        changed: &mut changed,
                        preview: &mut preview,
                        native_notification_action: &mut action,
                        recording_hotkey: &mut recording,
                    },
                );
            });
        });
        texts = out
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect();
    }
    assert!(!changed, "drawing alone never edits the config");
    texts
}

#[test]
fn frame_rate_section_matches_the_screen_and_offers_custom_and_battery() {
    let mut cfg = AppConfig::default();
    let texts = texts_of(&mut cfg, SettingsApp::tab_settings_animation);
    let has = |needle: &str| texts.iter().any(|t| t.contains(needle));
    assert!(has("Frame rate") && has("Save battery"), "{texts:?}");
    assert!(has("Match screen ("), "the default names the screen's rate");
    assert!(!has("Custom rate"), "no slider until Custom is picked");

    cfg.frame_rate.mode = crate::config::FrameRateMode::Custom;
    let texts = texts_of(&mut cfg, SettingsApp::tab_settings_animation);
    assert!(texts.iter().any(|t| t == "Custom rate"), "{texts:?}");
    assert!(texts.iter().any(|t| t.contains(" fps")), "{texts:?}");
}

#[test]
fn frame_rate_section_is_found_by_fps_and_shows_the_live_rate() {
    let cfg = AppConfig::default();
    for view in [SettingsView::Old, SettingsView::New] {
        let pages = pages_for(view);
        for query in ["fps", "refresh rate", "battery", "smooth"] {
            let hits = finder::search_in(view, query, &cfg);
            assert!(
                hits.iter()
                    .any(|&(p, s)| pages[p].sections[s].id == SectionId::Animation),
                "{view:?} {query}"
            );
        }
    }
    let section = sections::PREFERENCES
        .iter()
        .find(|s| s.id == SectionId::Animation)
        .unwrap();
    let value = finder_value(section, &cfg).unwrap();
    assert!(value.ends_with(" fps"), "{value}");
}

/// Every text drawn by one section in New View at `width`, with where it sits.
fn new_view_texts_at(
    cfg: &mut AppConfig,
    width: f32,
    draw: fn(&mut egui::Ui, &mut PageCtx<'_>),
) -> Vec<(String, Rect)> {
    let ctx = egui::Context::default();
    setup_custom_fonts(&ctx);
    let mut changed = false;
    let mut preview = wallpaper::PreviewCache::default();
    let mut action = None;
    let mut recording = None;
    let mut texts = Vec::new();
    NEW_VIEW.with(|v| v.set(true));
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(width, 900.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |c| {
            egui::CentralPanel::default().show(c, |ui| {
                draw(
                    ui,
                    &mut PageCtx {
                        cfg,
                        changed: &mut changed,
                        preview: &mut preview,
                        native_notification_action: &mut action,
                        recording_hotkey: &mut recording,
                    },
                );
            });
        });
        texts = out
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.text().to_owned(),
                    t.galley.rect.translate(t.pos.to_vec2()),
                )),
                _ => None,
            })
            .collect();
    }
    NEW_VIEW.with(|v| v.set(false));
    assert!(!changed, "drawing alone never edits the config");
    texts
}

fn text_rect(texts: &[(String, Rect)], needle: &str) -> Rect {
    texts
        .iter()
        .find(|(t, _)| t == needle)
        .unwrap_or_else(|| panic!("{needle:?} not drawn in {texts:?}"))
        .1
}

#[test]
fn glass_strength_slider_shares_its_label_line_in_new_view() {
    let mut cfg = AppConfig::default();
    cfg.settings_window.theme = SettingsTheme::GlassTint;
    cfg.settings_window.glass = 0.93;
    let help = "Lower lets more of your desktop show through this window.";

    // The width of the Preferences page in the reported screenshot.
    let texts = new_view_texts_at(&mut cfg, 860.0, SettingsApp::tab_settings_appearance);
    let label = text_rect(&texts, "Glass strength");
    let help_at = text_rect(&texts, help);
    let value = text_rect(&texts, "93%");
    assert!(
        value.center().y > label.top() && value.center().y < help_at.bottom(),
        "the value sits beside the label and help, not under them: \
         label {label:?}, help {help_at:?}, value {value:?}"
    );
    assert!(value.left() > help_at.right(), "value right of the help");

    // Too narrow for both, the slider takes a line of its own again.
    let texts = new_view_texts_at(&mut cfg, 520.0, SettingsApp::tab_settings_appearance);
    let help_at = text_rect(&texts, help);
    let value = text_rect(&texts, "93%");
    assert!(value.top() > help_at.bottom(), "stacked under the help");
}

#[test]
fn custom_frame_rate_slider_shares_its_label_line_in_new_view() {
    let mut cfg = AppConfig::default();
    cfg.frame_rate.mode = crate::config::FrameRateMode::Custom;
    let texts = new_view_texts_at(&mut cfg, 860.0, SettingsApp::tab_settings_animation);
    let label = text_rect(&texts, "Custom rate");
    let value = texts
        .iter()
        .find(|(t, _)| t.ends_with(" fps") && t.chars().next().is_some_and(|c| c.is_ascii_digit()))
        .expect("the rate's value box")
        .1;
    assert!(
        (value.center().y - label.center().y).abs() < 40.0,
        "label {label:?}, value {value:?}"
    );
}

/// The notch is a window of this process with "Venu" in its title. Only the
/// handle eframe gives Settings may ever be taken for the Settings window —
/// a decoy like this one once got the Settings glass and a frame.
#[test]
fn settings_window_is_never_guessed_from_other_venu_windows() {
    use windows::core::w;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP,
    };
    let decoy = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            w!("Venu Notch"),
            WS_POPUP,
            0,
            0,
            10,
            10,
            None,
            None,
            None,
            None,
        )
    }
    .expect("decoy window");
    let found = find_settings_hwnd();
    unsafe {
        let _ = DestroyWindow(decoy);
    }
    assert_eq!(found, None, "nothing recorded yet, so nothing is found");
}

#[test]
fn general_tab_shows_the_update_row_for_each_state() {
    use crate::updates::{self, Asset, InstallKind, Offer, Status};
    let current = updates::current_version();
    let offer = |asset: bool| Offer {
        version: "9.9.9".into(),
        page: updates::RELEASES_PAGE.into(),
        asset: asset.then(|| Asset {
            name: "venu-9.9.9.exe".into(),
            url: "x".into(),
            size: 1,
            sha256: [0; 32],
        }),
    };
    let draw = |status: Status, kind: InstallKind| {
        updates::set_for_test(status, Some(kind));
        let mut cfg = AppConfig::default();
        let texts = new_view_texts_at(&mut cfg, 860.0, SettingsApp::tab_settings_general);
        updates::set_for_test(Status::Idle, None);
        texts
    };
    let has = |texts: &[(String, Rect)], needle: &str| texts.iter().any(|(t, _)| t == needle);

    let idle = draw(Status::Idle, InstallKind::Portable);
    text_rect(&idle, &format!("You have Venu {current}."));
    text_rect(&idle, "Check for updates");
    text_rect(&idle, "Check automatically");

    let checking = draw(Status::Checking, InstallKind::Portable);
    text_rect(&checking, "Checking…");
    assert!(!has(&checking, "Check for updates"));

    let latest = draw(Status::UpToDate, InstallKind::Installer);
    text_rect(&latest, &format!("Venu {current} is the latest version."));

    // Tests run from Cargo's target folder, which never replaces itself, so
    // an installable offer still points at GitHub here.
    let available = draw(Status::Available(offer(true)), InstallKind::Portable);
    text_rect(&available, "Get 9.9.9");
    text_rect(&available, "Venu 9.9.9 is out. Get it from GitHub.");
    let no_asset = draw(Status::Available(offer(false)), InstallKind::Installer);
    text_rect(&no_asset, "Get 9.9.9");

    let downloading = draw(Status::Downloading(offer(true), 42), InstallKind::Portable);
    text_rect(&downloading, "Downloading… 42%");

    let failed = draw(
        Status::Failed {
            message: updates::MSG_OFFLINE.into(),
            offer: None,
        },
        InstallKind::Portable,
    );
    text_rect(&failed, "Try again");
    text_rect(&failed, updates::MSG_OFFLINE);

    let store = draw(Status::Idle, InstallKind::Store);
    text_rect(&store, "Venu updates through the Microsoft Store.");
    assert!(!has(&store, "Check for updates"));
    assert!(!has(&store, "Check automatically"));
}

#[test]
fn dock_alone_keeps_on_screen_heading() {
    let ctx = egui::Context::default();
    let mut cfg = AppConfig::default();
    cfg.notch.enabled = false;
    cfg.overlay_enabled = false;
    cfg.flash.enabled = false;
    cfg.dock.enabled = true;
    let cfg = Arc::new(RwLock::new(cfg));
    let mut app = SettingsApp::with_context(&ctx, cfg.clone(), false);
    cfg.write().settings_window.view = SettingsView::New;
    let output = ctx.run(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1180., 820.),
            )),
            ..Default::default()
        },
        |c| app.render_settings(c, |_| panic!("navigation should not save")),
    );
    let labels: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    assert!(labels.contains(&"On screen") && labels.contains(&"Dock"));
}

#[test]
fn window_swipe_stands_alone_in_sidebar_and_search() {
    let mut cfg = AppConfig::default();
    cfg.notch.enabled = false;
    cfg.dock.enabled = false;
    cfg.overlay_enabled = false;
    cfg.flash.enabled = false;
    cfg.window_swipe = true;
    for view in [
        SettingsView::Old,
        SettingsView::New,
        SettingsView::Experimental,
    ] {
        let index = page_index(view, PageId::WindowSwipe).unwrap();
        let swipe = &pages_for(view)[index];
        assert!(swipe.feature.enabled(&cfg));
        assert_eq!(
            finder::search_in(view, "swipe sensitivity", &cfg),
            vec![(index, 0)]
        );
        cfg.window_swipe = false;
        assert!(!swipe.feature.enabled(&cfg));
        assert!(finder::search_in(view, "swipe sensitivity", &cfg).is_empty());
        cfg.window_swipe = true;
    }
}

#[test]
fn swipe_badge_is_new_even_after_dock_features_were_seen() {
    let mut cfg = AppConfig::default();
    cfg.settings_window.dock_features_seen = true;
    assert!(SettingsApp::show_feature_badges(
        &egui::Context::default(),
        &cfg
    ));
    let labels = texts_of(&mut cfg, SettingsApp::tab_settings_features);
    assert_eq!(labels.iter().filter(|s| *s == "New").count(), 1);
    cfg.settings_window.window_swipe_seen = true;
    assert!(!SettingsApp::show_feature_badges(
        &egui::Context::default(),
        &cfg
    ));
}

#[test]
fn window_swipe_recording_ignores_slider_clicks_and_keeps_keyboard_selection() {
    let ctx = egui::Context::default();
    setup_custom_fonts(&ctx);
    let mut cfg = AppConfig {
        window_swipe: true,
        ..Default::default()
    };
    let mut preview = wallpaper::PreviewCache::default();
    let mut action = None;
    let mut changed = false;
    let mut recording = Some(SettingsApp::SWIPE_KEY);
    let mut draw = |events: Vec<egui::Event>, recording: &mut Option<usize>| {
        let _ = ctx.run(
            egui::RawInput {
                events,
                focused: true,
                ..Default::default()
            },
            |c| {
                egui::CentralPanel::default().show(c, |ui| {
                    ui.button("Menu trigger").request_focus();
                    SettingsApp::window_swipe_controls(
                        ui,
                        &mut PageCtx {
                            cfg: &mut cfg,
                            changed: &mut changed,
                            preview: &mut preview,
                            native_notification_action: &mut action,
                            recording_hotkey: recording,
                        },
                    );
                });
            },
        );
        cfg.swipe_key.clone()
    };
    let key = |key| egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    assert_eq!(draw(vec![key(egui::Key::F8)], &mut recording), "F8");
    assert_eq!(recording, None);
    recording = Some(SettingsApp::SWIPE_KEY);
    let press = egui::Event::PointerButton {
        pos: egui::pos2(600., 300.),
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    };
    assert_eq!(
        draw(vec![press, key(egui::Key::Num5)], &mut recording),
        "F8"
    );
    // A stray click stops listening but leaves the custom key row open.
    assert_eq!(recording, Some(SettingsApp::SWIPE_KEY_READY));
    assert_eq!(draw(vec![key(egui::Key::Num5)], &mut recording), "F8");
    let side = |button| egui::Event::PointerButton {
        pos: egui::pos2(600., 300.),
        button,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    };
    for (button, name) in [
        (egui::PointerButton::Extra1, "Mouse Back"),
        (egui::PointerButton::Extra2, "Mouse Forward"),
    ] {
        recording = Some(SettingsApp::SWIPE_KEY);
        assert_eq!(draw(vec![side(button)], &mut recording), name);
        assert_eq!(recording, None);
    }
    recording = Some(SettingsApp::SWIPE_KEY);
    draw(vec![key(egui::Key::Escape)], &mut recording);
    assert_eq!(recording, None);
}

#[test]
fn custom_key_row_replaces_the_dropdown_until_cancelled() {
    let ctx = egui::Context::default();
    setup_custom_fonts(&ctx);
    let mut cfg = AppConfig {
        window_swipe: true,
        ..Default::default()
    };
    let mut preview = wallpaper::PreviewCache::default();
    let mut action = None;
    let mut changed = false;
    let mut draw = |events: Vec<egui::Event>, recording: &mut Option<usize>| {
        let out = ctx.run(
            egui::RawInput {
                events,
                focused: true,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(720., 800.),
                )),
                ..Default::default()
            },
            |c| {
                egui::CentralPanel::default().show(c, |ui| {
                    SettingsApp::window_swipe_controls(
                        ui,
                        &mut PageCtx {
                            cfg: &mut cfg,
                            changed: &mut changed,
                            preview: &mut preview,
                            native_notification_action: &mut action,
                            recording_hotkey: recording,
                        },
                    );
                });
            },
        );
        out.shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => {
                    Some((t.galley.text().to_owned(), t.pos + t.galley.size() / 2.))
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let mut recording = Some(SettingsApp::SWIPE_KEY_READY);
    let mut click = |label: &str, recording: &mut Option<usize>| {
        draw(vec![], recording);
        let shown = draw(vec![], recording);
        assert!(!shown.iter().any(|(t, _)| t == "Alt"), "dropdown is hidden");
        let pos = shown.iter().find(|(t, _)| t == label).unwrap().1;
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        draw(vec![egui::Event::PointerMoved(pos)], recording);
        draw(vec![button(true)], recording);
        draw(vec![button(false)], recording);
    };
    click("Click to set", &mut recording);
    assert_eq!(recording, Some(SettingsApp::SWIPE_KEY));
    click("Press a key…", &mut recording);
    assert_eq!(recording, Some(SettingsApp::SWIPE_KEY_READY));
    click("Click to set", &mut recording);
    click("Cancel", &mut recording);
    assert_eq!(recording, None);
    assert!(draw(vec![], &mut recording).iter().any(|(t, _)| t == "Alt"));
    assert!(!changed);
}

#[test]
fn window_swipe_shortcut_is_independent_of_dock_and_notch() {
    let mut cfg = AppConfig::default();
    cfg.notch.enabled = false;
    cfg.dock.enabled = false;
    let page = SettingsApp::tab_settings_features;
    let off = texts_of(&mut cfg, page);
    assert!(off.iter().any(|t| t == "Switch Windows"));
    assert!(!off.iter().any(|t| t == "Mouse gesture" || t == "Hold key"));
    cfg.window_swipe = true;
    let enabled = texts_of(&mut cfg, page);
    assert!(enabled.iter().any(|t| t == "Switch Windows"));
    assert!(!enabled
        .iter()
        .any(|t| matches!(t.as_str(), "Mouse gesture" | "Hold key" | "Sensitivity")));
    let page = SettingsApp::window_swipe_controls;
    let labels = texts_of(&mut cfg, page);
    assert!(labels.iter().any(|t| t == "Sensitivity"));
    assert!(labels.iter().any(|t| t == "Alt"));
    assert!(labels.iter().any(|t| t == "Swipe mouse"));
    for expected in ["Show activation hint", "Background", "Frosted glass"] {
        assert!(labels.iter().any(|t| t == expected), "{expected}");
    }
    cfg.swipe_trigger = crate::swipe::Trigger::Scroll;
    cfg.swipe_key = "F8".into();
    let on = texts_of(&mut cfg, page);
    assert!(on.iter().any(|t| t == "Sensitivity"));
    assert!(on.iter().any(|t| t == "Scroll mouse"));
    assert!(on.iter().any(|t| t == "F8"));
    assert!(on.iter().any(|t| t.contains("type this key")));
    assert!(!cfg.notch.enabled && !cfg.dock.enabled);
}

#[test]
fn dock_lock_is_also_available_on_the_pins_page() {
    let mut cfg = AppConfig::default();
    let locked = texts_of(&mut cfg, SettingsApp::dock_pins);
    assert!(locked.iter().any(|t| t == "Lock Dock"));
    cfg.dock.locked = false;
    let unlocked = texts_of(&mut cfg, SettingsApp::dock_pins);
    assert!(unlocked.iter().any(|t| t.contains("Drag within")));
}

#[test]
fn dock_sliders_use_switch_label_height() {
    let mut cfg = AppConfig::default();
    let rows = new_view_texts_at(&mut cfg, 860., SettingsApp::dock_appearance);
    let reference = text_rect(&rows, "Genie").height();
    for name in [
        "Icon size",
        "Glass opacity",
        "Roundedness",
        "Window previews",
    ] {
        assert_eq!(text_rect(&rows, name).height(), reference, "{name}");
    }
}

#[test]
fn installation_news_and_feature_badges_are_independent_of_card_reads() {
    let ctx = egui::Context::default();
    let mut data = AppConfig::default();
    data.settings_window.view_switch_tried = true;
    data.settings_window
        .read_announcement_ids
        .push("future-id".into());
    let cfg = Arc::new(RwLock::new(data));
    let mut app = SettingsApp::with_context(&ctx, cfg.clone(), true);
    app.news_open = cfg.read().settings_window.news_due();
    assert!(app.news_open);
    let mut time = 0.;
    let mut frame = |app: &mut SettingsApp| {
        time += 0.1;
        let out = ctx.run(
            egui::RawInput {
                time: Some(time),
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1140., 820.),
                )),
                ..Default::default()
            },
            |c| app.render_settings(c, |_| Ok(())),
        );
        out.shapes
            .into_iter()
            .filter_map(|shape| match shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_string()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    frame(&mut app);
    let labels = frame(&mut app);
    assert!(labels.iter().any(|s| s == "Mark all as read"));
    assert!(!cfg.read().settings_window.news_due());
    assert!(!cfg.read().settings_window.dock_features_seen);
    app.news_open = false;
    app.active = prefs_page(SettingsView::New);
    frame(&mut app);
    let count = |labels: Vec<String>| labels.iter().filter(|s| *s == "New").count();
    assert_eq!(count(frame(&mut app)), 2, "rail and Features tab");
    app.go_to(
        &ctx,
        &cfg.read(),
        navigation::ControlId("settings.features.control_center"),
    );
    for _ in 0..5 {
        frame(&mut app);
    }
    let switches = frame(&mut app);
    assert!(switches.iter().any(|s| s == "Control Center"));
    assert_eq!(
        count(switches),
        5,
        "all five badges stay in place during the first visit"
    );
    assert!(cfg.read().settings_window.dock_features_seen);
    app.active = 0;
    frame(&mut app);
    app.go_to(
        &ctx,
        &cfg.read(),
        navigation::ControlId("settings.features.dock"),
    );
    frame(&mut app);
    assert_eq!(count(frame(&mut app)), 0);
    let (mut loaded, _) =
        AppConfig::from_saved_json(&serde_json::to_string(&*cfg.read()).unwrap()).unwrap();
    assert_eq!(loaded.settings_window.read_announcement_ids, ["future-id"]);
    assert!(!loaded.settings_window.news_due());
    assert!(loaded.settings_window.dock_features_seen);
    assert!(loaded.settings_window.window_swipe_seen);
    loaded.settings_window.last_news_version = "previous".into();
    assert!(loaded.settings_window.news_due());
}
