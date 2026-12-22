//! Where each setting lives in each Settings layout.
//!
//! A [`ControlId`] names one logical setting by a stable dotted name. It does
//! not change with wording, position or layout, so a search result, a
//! release card or a switch between Old View and New View can always find
//! the same setting again.

use super::{pages_for, Feature, SectionId};
use crate::config::{AppConfig, SettingsView, SlideKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ControlId(pub &'static str);

/// A place in one layout: the section a control is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Destination {
    pub section: SectionId,
    pub control: ControlId,
}

/// One logical setting and the section that owns it in each layout.
pub struct Binding {
    pub id: ControlId,
    /// The owning section in Old View.
    pub old: SectionId,
    /// The owning section in New View.
    pub new: SectionId,
}

/// A setting whose section moved between layouts.
const fn b(id: &'static str, old: SectionId, new: SectionId) -> Binding {
    Binding {
        id: ControlId(id),
        old,
        new,
    }
}

/// A setting in a section both layouts share.
const fn both(id: &'static str, section: SectionId) -> Binding {
    b(id, section, section)
}

use SectionId as S;

const WIDGETS: SectionId = S::YourWidgets;

/// Every logical setting, with its owner in both layouts. Both layouts edit
/// the same field through the same section body.
pub const BINDINGS: &[Binding] = &[
    // Notch look
    b("notch.surface.finish", S::NotchStyle, S::Surface),
    b("notch.surface.accent", S::NotchStyle, S::Surface),
    b("notch.surface.panel", S::NotchStyle, S::Surface),
    b("notch.type.font", S::NotchStyle, S::Typography),
    b("notch.type.clock_24h", S::NotchStyle, S::Typography),
    both("notch.shape.preset", S::Shape),
    both("notch.shape.corners", S::Shape),
    both("notch.shape.outline", S::Shape),
    both("notch.layout.split", S::SplitLayout),
    both("notch.layout.pods", S::SplitLayout),
    both("notch.effects.border", S::Effects),
    // Notch size and place
    both("notch.size.collapsed_width", S::Size),
    both("notch.size.collapsed_height", S::Size),
    both("notch.size.padding_vertical", S::Size),
    both("notch.size.padding_horizontal", S::Size),
    both("notch.size.expanded_width", S::Size),
    both("notch.size.expanded_height", S::Size),
    both("notch.position.monitor", S::Position),
    both("notch.position.align", S::Position),
    both("notch.position.offset_x", S::Position),
    // New View keeps the float gap beside the shape it changes.
    b("notch.position.offset_y", S::Position, S::Shape),
    // Notch behaviour
    both("notch.behaviour.keep_above", S::NotchBehaviour),
    both("notch.behaviour.resting_face", S::NotchBehaviour),
    both("notch.controls.opening", S::Controls),
    both("notch.controls.closing", S::Controls),
    // Drawn once, under Close › After, where it applies. Kept after the
    // Controls rows so a layout switch lands on Open first.
    both("notch.behaviour.collapse_delay", S::Controls),
    both("notch.controls.click_through", S::Controls),
    both("notch.controls.menu_pages", S::Controls),
    both("notch.controls.shortcuts", S::Controls),
    // Widgets
    both("widgets.order", WIDGETS),
    both("widgets.status.enabled", WIDGETS),
    both("widgets.clock.enabled", WIDGETS),
    both("widgets.marquee.enabled", WIDGETS),
    both("widgets.wallpaper.enabled", WIDGETS),
    both("widgets.media.enabled", WIDGETS),
    both("widgets.notifications.enabled", WIDGETS),
    both("widgets.usage.enabled", WIDGETS),
    both("widgets.stats.enabled", WIDGETS),
    both("widgets.timer.enabled", WIDGETS),
    both("widgets.calendar.enabled", WIDGETS),
    both("widgets.controls.enabled", WIDGETS),
    both("widgets.shelf.enabled", WIDGETS),
    both("widgets.clipboard.enabled", WIDGETS),
    both("widgets.status.options", S::Widget(SlideKind::Status)),
    both("widgets.media.options", S::Widget(SlideKind::Media)),
    both("widgets.shelf.options", S::Widget(SlideKind::Shelf)),
    both("widgets.clipboard.options", S::Widget(SlideKind::Clipboard)),
    both("widgets.wallpaper.options", S::Widget(SlideKind::Wallpaper)),
    both("widgets.marquee.options", S::Widget(SlideKind::Marquee)),
    both("widgets.usage.options", S::Widget(SlideKind::Usage)),
    both("widgets.stats.options", S::Widget(SlideKind::Stats)),
    both("widgets.timer.options", S::Widget(SlideKind::Timer)),
    both("widgets.calendar.options", S::Widget(SlideKind::Calendar)),
    // Notifications
    both("notifications.general", S::NotifyGeneral),
    both("notifications.windows", S::NotifyGeneral),
    both("notifications.apps", S::NotifyApps),
    both("notifications.alerts", S::NotifyAlerts),
    both("notifications.integration", S::NotifyIntegration),
    // Banner
    both("banner.edges", S::BannerEdges),
    both("banner.message", S::BannerMessage),
    both("banner.style", S::BannerStyle),
    both("banner.motion", S::BannerMotion),
    // Flash
    both("flash.schedule", S::FlashSchedule),
    both("flash.content", S::FlashContent),
    both("flash.style", S::FlashStyle),
    both("flash.animation", S::FlashAnimation),
    // Preferences
    both("settings.features.notch", S::Features),
    both("settings.features.banner", S::Features),
    both("settings.features.flash", S::Features),
    both("settings.features.dock", S::Features),
    both("settings.features.control_center", S::Features),
    both("settings.features.window_swipe", S::Features),
    both("dock.appearance", S::DockAppearance),
    both("dock.pins", S::DockPins),
    both("control_center.preview", S::ControlCenter),
    both("window_swipe.controls", S::WindowSwipe),
    both("settings.theme", S::Theme),
    both("settings.accent", S::Theme),
    both("settings.glass", S::Theme),
    both("settings.view", S::General),
    both("settings.pinned", S::General),
    both("settings.startup", S::General),
    both("settings.sounds", S::General),
    both("settings.reduce_motion", S::General),
    both("settings.whats_new", S::General),
    both("settings.updates", S::General),
    both("settings.update_auto", S::General),
    both("settings.frame_rate", S::Animation),
    both("settings.save_battery", S::Animation),
    both("settings.storage", S::Storage),
];

pub fn binding(id: ControlId) -> Option<&'static Binding> {
    BINDINGS.iter().find(|b| b.id == id)
}

fn owner(view: SettingsView, b: &Binding) -> SectionId {
    match view {
        SettingsView::Old => b.old,
        SettingsView::New | SettingsView::Experimental => b.new,
    }
}

/// The page and section indices of a destination in `view`'s table.
pub fn locate(view: SettingsView, dest: &Destination) -> Option<(usize, usize)> {
    pages_for(view).iter().enumerate().find_map(|(p, page)| {
        let s = page.sections.iter().position(|s| s.id == dest.section)?;
        Some((p, s))
    })
}

/// The switch that turns a feature on, for a destination whose feature is
/// off.
fn feature_switch(feature: Feature) -> ControlId {
    match feature {
        Feature::Notch => ControlId("settings.features.notch"),
        Feature::Banner => ControlId("settings.features.banner"),
        Feature::Dock => ControlId("settings.features.dock"),
        Feature::ControlCenter => ControlId("settings.features.control_center"),
        Feature::WindowSwipe => ControlId("settings.features.window_swipe"),
        Feature::Flash => ControlId("settings.features.flash"),
        Feature::Settings => ControlId("settings.view"),
    }
}

/// Where `target` is drawn in `view`. A control whose feature is switched off
/// resolves to that feature's switch in Preferences (never enabling it).
/// `None` for an unknown control.
pub fn resolve(view: SettingsView, target: ControlId, cfg: &AppConfig) -> Option<Destination> {
    let section = owner(view, binding(target)?);
    let here = Destination {
        section,
        control: target,
    };
    let (p, _) = locate(view, &here)?;
    let feature = pages_for(view)[p].feature;
    if feature.enabled(cfg) {
        return Some(here);
    }
    let switch = feature_switch(feature);
    Some(Destination {
        section: owner(view, binding(switch)?),
        control: switch,
    })
}

/// The first control drawn in section `section` of page `page` in `view`,
/// used to carry the current place across a layout switch.
pub fn control_at(view: SettingsView, page: usize, section: usize) -> Option<ControlId> {
    let id = pages_for(view).get(page)?.sections.get(section)?.id;
    BINDINGS.iter().find(|b| owner(view, b) == id).map(|b| b.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every (page, section) in Old View at snapshot 4c24dc1, captured from
    /// the shipped page table, not generated from it. A section missing here
    /// or from [`BINDINGS`] fails the routes test.
    const SNAPSHOT_SECTIONS: &[(&str, &str)] = &[
        ("Appearance", "Style"),
        ("Appearance", "Shape"),
        ("Appearance", "Layout"),
        ("Appearance", "Border effects"),
        ("Appearance", "Size"),
        ("Appearance", "Position"),
        ("Appearance", "Behaviour"),
        ("Appearance", "Controls"),
        ("Widgets", "Your widgets"),
        ("Widgets", "Status"),
        ("Widgets", "Now playing"),
        ("Widgets", "Shelf"),
        ("Widgets", "Clipboard"),
        ("Widgets", "Wallpaper"),
        ("Widgets", "Moving text"),
        ("Widgets", "AI usage"),
        ("Widgets", "Stats"),
        ("Widgets", "Focus timer"),
        ("Widgets", "Calendar"),
        ("Notifications", "General"),
        ("Notifications", "Apps"),
        ("Notifications", "Alerts"),
        ("Notifications", "Integration"),
        ("Banner", "Edges"),
        ("Banner", "Message"),
        ("Banner", "Style"),
        ("Banner", "Motion"),
        ("Flash", "Schedule"),
        ("Flash", "Content"),
        ("Flash", "Style"),
        ("Flash", "Animation"),
        ("Dock", "Appearance"),
        ("Dock", "Pinned items"),
        ("Control Center", "Preview"),
        ("Switch Windows", "Controls"),
        ("Settings", "Features"),
        ("Settings", "Theme"),
        ("Settings", "General"),
        ("Settings", "Animation"),
        ("Settings", "Storage"),
    ];

    fn all_on() -> AppConfig {
        let mut cfg = AppConfig::default();
        cfg.notch.enabled = true;
        cfg.overlay_enabled = true;
        cfg.flash.enabled = true;
        cfg.dock.enabled = true;
        cfg.control_center = true;
        cfg.window_swipe = true;
        cfg
    }

    #[test]
    fn all_routes_and_brand_snapshot_sections_keep_their_old_place() {
        let old = pages_for(SettingsView::Old);
        let live: Vec<(&str, &str)> = old
            .iter()
            .flat_map(|p| p.sections.iter().map(move |s| (p.title, s.title)))
            .collect();
        assert_eq!(live, SNAPSHOT_SECTIONS, "Old View keeps the native groups");
        for p in old {
            for s in p.sections {
                assert!(
                    BINDINGS.iter().any(|b| b.old == s.id),
                    "no logical setting maps {}/{}",
                    p.title,
                    s.title
                );
            }
        }
    }

    #[test]
    fn all_routes_and_brand_every_binding_resolves_in_both_views() {
        let cfg = all_on();
        let mut seen = std::collections::HashSet::new();
        for b in BINDINGS {
            assert!(seen.insert(b.id.0), "duplicate id {}", b.id.0);
            for view in [
                SettingsView::Old,
                SettingsView::New,
                SettingsView::Experimental,
            ] {
                let dest = resolve(view, b.id, &cfg).expect("resolves");
                assert_eq!(dest.control, b.id);
                assert!(
                    locate(view, &dest).is_some(),
                    "{} has no section in {view:?}: {dest:?}",
                    b.id.0
                );
            }
        }
        // Every New View section owns at least one setting.
        for p in pages_for(SettingsView::New) {
            for s in p.sections {
                assert!(
                    BINDINGS.iter().any(|b| b.new == s.id),
                    "New View section {}/{} owns nothing",
                    p.title,
                    s.title
                );
            }
        }
    }

    #[test]
    fn all_routes_and_brand_hidden_targets_fall_back_to_the_feature_switch() {
        let mut cfg = all_on();
        cfg.dock.enabled = false;
        cfg.window_swipe = false;
        cfg.overlay_enabled = false;
        cfg.notch.enabled = false;
        for view in [
            SettingsView::Old,
            SettingsView::New,
            SettingsView::Experimental,
        ] {
            let dock = resolve(view, ControlId("dock.appearance"), &cfg).unwrap();
            assert_eq!(dock.control, ControlId("settings.features.dock"));
            let swipe = resolve(view, ControlId("window_swipe.controls"), &cfg).unwrap();
            assert_eq!(swipe.control, ControlId("settings.features.window_swipe"));
            let dest = resolve(view, ControlId("banner.message"), &cfg).unwrap();
            assert_eq!(dest.control, ControlId("settings.features.banner"));
            assert_eq!(dest.section, SectionId::Features);
            let dest = resolve(view, ControlId("notch.size.padding_vertical"), &cfg).unwrap();
            assert_eq!(dest.control, ControlId("settings.features.notch"));
            assert!(locate(view, &dest).is_some());
        }
        assert!(!cfg.overlay_enabled, "resolving never enables a feature");
        assert!(resolve(SettingsView::New, ControlId("no.such"), &cfg).is_none());
    }

    #[test]
    fn all_routes_and_brand_place_survives_alternating_views() {
        let cfg = all_on();
        let start = resolve(
            SettingsView::Old,
            ControlId("notch.size.padding_vertical"),
            &cfg,
        )
        .unwrap();
        let (mut p, mut s) = locate(SettingsView::Old, &start).unwrap();
        let mut view = SettingsView::Old;
        for _ in 0..10 {
            let id = control_at(view, p, s).unwrap();
            view = match view {
                SettingsView::Old => SettingsView::New,
                SettingsView::New | SettingsView::Experimental => SettingsView::Old,
            };
            let dest = resolve(view, id, &cfg).unwrap();
            (p, s) = locate(view, &dest).unwrap();
        }
        let back = &pages_for(view)[p];
        assert_eq!((back.title, back.sections[s].title), ("Appearance", "Size"));
    }

    #[test]
    fn collapse_delay_has_one_home_and_controls_open_first() {
        let cfg = all_on();
        let (p, page) = pages_for(SettingsView::New)
            .iter()
            .enumerate()
            .find(|(_, page)| page.title == "Behaviour")
            .unwrap();
        let titles: Vec<_> = page.sections.iter().map(|s| s.title).collect();
        // The page title is not repeated as its first section's heading, and
        // the delay is not drawn a second time under its own section.
        assert_eq!(titles, ["General", "Controls"]);

        let dest = resolve(
            SettingsView::New,
            ControlId("notch.behaviour.collapse_delay"),
            &cfg,
        )
        .unwrap();
        assert_eq!(dest.section, SectionId::Controls);
        assert_eq!(locate(SettingsView::New, &dest), Some((p, 1)));
        // Switching views from Controls still lands on Old View's Controls.
        assert_eq!(
            control_at(SettingsView::New, p, 1),
            Some(ControlId("notch.controls.opening"))
        );
        // Old View has one home for it too: Controls, not Style.
        let old = resolve(
            SettingsView::Old,
            ControlId("notch.behaviour.collapse_delay"),
            &cfg,
        )
        .unwrap();
        assert_eq!(old.section, SectionId::Controls);
    }

    #[test]
    fn float_gap_lives_in_shape_in_new_view_and_position_in_old() {
        let cfg = all_on();
        let gap = ControlId("notch.position.offset_y");
        let new = resolve(SettingsView::New, gap, &cfg).unwrap();
        assert_eq!(new.section, SectionId::Shape);
        let old = resolve(SettingsView::Old, gap, &cfg).unwrap();
        assert_eq!(old.section, SectionId::Position);
    }
}
