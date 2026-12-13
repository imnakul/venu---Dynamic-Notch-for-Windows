//! Where each setting lives in each Settings layout.
//!
//! A [`ControlId`] names one logical setting by a stable dotted name. It does
//! not change with wording, position or layout, so a search result, a
//! release card or a switch between Old View and New View can always find
//! the same setting again.

use super::{pages_for, Feature, Page};
use crate::config::{AppConfig, SettingsView};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ControlId(pub &'static str);

/// A place in one layout: the page and section a control is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Destination {
    pub page: &'static str,
    pub section: &'static str,
    pub control: ControlId,
}

/// One logical setting and the section that owns it in each layout.
pub struct Binding {
    pub id: ControlId,
    /// (page, section) in Old View.
    pub old: (&'static str, &'static str),
    /// (page, section) in New View.
    pub new: (&'static str, &'static str),
}

const fn b(
    id: &'static str,
    old: (&'static str, &'static str),
    new: (&'static str, &'static str),
) -> Binding {
    Binding {
        id: ControlId(id),
        old,
        new,
    }
}

const AP: &str = "Appearance";
const LA: &str = "Layout";
const BE: &str = "Behaviour";
const WI: &str = "Widgets";
const NO: &str = "Notifications";
const BA: &str = "Banner";
const FL: &str = "Flash";
const OLD_PREFS: &str = "Settings";
const NEW_PREFS: &str = "Preferences";

/// Every logical setting, with its owner in both layouts. Both layouts edit
/// the same field through the same section body.
pub const BINDINGS: &[Binding] = &[
    // Notch look
    b("notch.surface.finish", (AP, "Style"), (AP, "Surface")),
    b("notch.surface.accent", (AP, "Style"), (AP, "Surface")),
    b("notch.surface.panel", (AP, "Style"), (AP, "Surface")),
    b("notch.type.font", (AP, "Style"), (AP, "Typography")),
    b("notch.type.clock_24h", (AP, "Style"), (AP, "Typography")),
    b(
        "notch.behaviour.collapse_delay",
        (AP, "Style"),
        (BE, "Timing"),
    ),
    b("notch.shape.preset", (AP, "Shape"), (AP, "Shape")),
    b("notch.shape.corners", (AP, "Shape"), (AP, "Shape")),
    b("notch.shape.outline", (AP, "Shape"), (AP, "Shape")),
    b("notch.layout.split", (AP, "Layout"), (LA, "Split layout")),
    b("notch.layout.pods", (AP, "Layout"), (LA, "Split layout")),
    b(
        "notch.effects.border",
        (AP, "Border effects"),
        (AP, "Effects"),
    ),
    // Notch size and place
    b("notch.size.collapsed_width", (AP, "Size"), (LA, "Size")),
    b("notch.size.collapsed_height", (AP, "Size"), (LA, "Size")),
    b("notch.size.padding_vertical", (AP, "Size"), (LA, "Size")),
    b("notch.size.padding_horizontal", (AP, "Size"), (LA, "Size")),
    b("notch.size.expanded_width", (AP, "Size"), (LA, "Size")),
    b("notch.size.expanded_height", (AP, "Size"), (LA, "Size")),
    b("notch.position.monitor", (AP, "Position"), (LA, "Position")),
    b("notch.position.align", (AP, "Position"), (LA, "Position")),
    b(
        "notch.position.offset_x",
        (AP, "Position"),
        (LA, "Position"),
    ),
    b(
        "notch.position.offset_y",
        (AP, "Position"),
        (LA, "Position"),
    ),
    // Notch behaviour
    b(
        "notch.behaviour.keep_above",
        (AP, "Behaviour"),
        (BE, "Behaviour"),
    ),
    b(
        "notch.behaviour.resting_face",
        (AP, "Behaviour"),
        (BE, "Behaviour"),
    ),
    b("notch.controls.opening", (AP, "Controls"), (BE, "Controls")),
    b("notch.controls.closing", (AP, "Controls"), (BE, "Controls")),
    b(
        "notch.controls.click_through",
        (AP, "Controls"),
        (BE, "Controls"),
    ),
    b(
        "notch.controls.menu_pages",
        (AP, "Controls"),
        (BE, "Controls"),
    ),
    b(
        "notch.controls.shortcuts",
        (AP, "Controls"),
        (BE, "Controls"),
    ),
    // Widgets
    b("widgets.order", (WI, "Your widgets"), (WI, "Your widgets")),
    b(
        "widgets.status.enabled",
        (WI, "Your widgets"),
        (WI, "Your widgets"),
    ),
    b(
        "widgets.clock.enabled",
        (WI, "Your widgets"),
        (WI, "Your widgets"),
    ),
    b(
        "widgets.marquee.enabled",
        (WI, "Your widgets"),
        (WI, "Your widgets"),
    ),
    b(
        "widgets.wallpaper.enabled",
        (WI, "Your widgets"),
        (WI, "Your widgets"),
    ),
    b(
        "widgets.media.enabled",
        (WI, "Your widgets"),
        (WI, "Your widgets"),
    ),
    b(
        "widgets.notifications.enabled",
        (WI, "Your widgets"),
        (WI, "Your widgets"),
    ),
    b(
        "widgets.usage.enabled",
        (WI, "Your widgets"),
        (WI, "Your widgets"),
    ),
    b(
        "widgets.stats.enabled",
        (WI, "Your widgets"),
        (WI, "Your widgets"),
    ),
    b(
        "widgets.timer.enabled",
        (WI, "Your widgets"),
        (WI, "Your widgets"),
    ),
    b(
        "widgets.calendar.enabled",
        (WI, "Your widgets"),
        (WI, "Your widgets"),
    ),
    b(
        "widgets.controls.enabled",
        (WI, "Your widgets"),
        (WI, "Your widgets"),
    ),
    b(
        "widgets.shelf.enabled",
        (WI, "Your widgets"),
        (WI, "Your widgets"),
    ),
    b(
        "widgets.clipboard.enabled",
        (WI, "Your widgets"),
        (WI, "Your widgets"),
    ),
    b("widgets.status.options", (WI, "Status"), (WI, "Status")),
    b(
        "widgets.media.options",
        (WI, "Now Playing"),
        (WI, "Now Playing"),
    ),
    b("widgets.shelf.options", (WI, "Shelf"), (WI, "Shelf")),
    b(
        "widgets.clipboard.options",
        (WI, "Clipboard"),
        (WI, "Clipboard"),
    ),
    b(
        "widgets.wallpaper.options",
        (WI, "Wallpaper"),
        (WI, "Wallpaper"),
    ),
    b(
        "widgets.marquee.options",
        (WI, "Moving text"),
        (WI, "Moving text"),
    ),
    b("widgets.stats.options", (WI, "Stats"), (WI, "Stats")),
    b(
        "widgets.timer.options",
        (WI, "Focus Timer"),
        (WI, "Focus Timer"),
    ),
    b(
        "widgets.calendar.options",
        (WI, "Calendar"),
        (WI, "Calendar"),
    ),
    // Notifications
    b("notifications.general", (NO, "General"), (NO, "General")),
    b("notifications.windows", (NO, "General"), (NO, "General")),
    b("notifications.apps", (NO, "Apps"), (NO, "Apps")),
    b("notifications.alerts", (NO, "Alerts"), (NO, "Alerts")),
    b(
        "notifications.integration",
        (NO, "Integration"),
        (NO, "Integration"),
    ),
    // Banner
    b("banner.edges", (BA, "Edges"), (BA, "Edges")),
    b("banner.message", (BA, "Message"), (BA, "Message")),
    b("banner.style", (BA, "Style"), (BA, "Style")),
    b("banner.motion", (BA, "Motion"), (BA, "Motion")),
    // Flash
    b("flash.schedule", (FL, "Schedule"), (FL, "Schedule")),
    b("flash.content", (FL, "Content"), (FL, "Content")),
    b("flash.style", (FL, "Style"), (FL, "Style")),
    b("flash.animation", (FL, "Animation"), (FL, "Animation")),
    // Preferences
    b(
        "settings.features.notch",
        (OLD_PREFS, "Features"),
        (NEW_PREFS, "Features"),
    ),
    b(
        "settings.features.banner",
        (OLD_PREFS, "Features"),
        (NEW_PREFS, "Features"),
    ),
    b(
        "settings.features.flash",
        (OLD_PREFS, "Features"),
        (NEW_PREFS, "Features"),
    ),
    b("settings.theme", (OLD_PREFS, "Theme"), (NEW_PREFS, "Theme")),
    b(
        "settings.accent",
        (OLD_PREFS, "Theme"),
        (NEW_PREFS, "Theme"),
    ),
    b("settings.glass", (OLD_PREFS, "Theme"), (NEW_PREFS, "Theme")),
    b(
        "settings.view",
        (OLD_PREFS, "General"),
        (NEW_PREFS, "General"),
    ),
    b(
        "settings.pinned",
        (OLD_PREFS, "General"),
        (NEW_PREFS, "General"),
    ),
    b(
        "settings.startup",
        (OLD_PREFS, "General"),
        (NEW_PREFS, "General"),
    ),
    b(
        "settings.sounds",
        (OLD_PREFS, "General"),
        (NEW_PREFS, "General"),
    ),
    b(
        "settings.reduce_motion",
        (OLD_PREFS, "General"),
        (NEW_PREFS, "General"),
    ),
    b(
        "settings.whats_new",
        (OLD_PREFS, "General"),
        (NEW_PREFS, "General"),
    ),
    b(
        "settings.storage",
        (OLD_PREFS, "Storage"),
        (NEW_PREFS, "Storage"),
    ),
];

pub fn binding(id: ControlId) -> Option<&'static Binding> {
    BINDINGS.iter().find(|b| b.id == id)
}

fn owner(view: SettingsView, b: &Binding) -> (&'static str, &'static str) {
    match view {
        SettingsView::Old => b.old,
        SettingsView::New | SettingsView::Experimental => b.new,
    }
}

/// The page and section indices of a destination in `view`'s table.
pub fn locate(view: SettingsView, dest: &Destination) -> Option<(usize, usize)> {
    let pages = pages_for(view);
    let p = pages.iter().position(|p| p.title == dest.page)?;
    let s = pages[p]
        .sections
        .iter()
        .position(|s| s.title == dest.section)?;
    Some((p, s))
}

fn page<'a>(pages: &'a [Page], title: &str) -> Option<&'a Page> {
    pages.iter().find(|p| p.title == title)
}

/// The switch that turns a feature on, for a destination whose feature is
/// off.
fn feature_switch(feature: Feature) -> ControlId {
    match feature {
        Feature::Notch => ControlId("settings.features.notch"),
        Feature::Banner => ControlId("settings.features.banner"),
        Feature::Flash => ControlId("settings.features.flash"),
        Feature::Settings => ControlId("settings.view"),
    }
}

/// Where `target` is drawn in `view`. A control whose feature is switched off
/// resolves to that feature's switch in Preferences (never enabling it).
/// `None` for an unknown control.
pub fn resolve(view: SettingsView, target: ControlId, cfg: &AppConfig) -> Option<Destination> {
    let b = binding(target)?;
    let (page_title, section) = owner(view, b);
    let pages = pages_for(view);
    let page = page(pages, page_title)?;
    if page.feature.enabled(cfg) {
        return Some(Destination {
            page: page.title,
            section,
            control: target,
        });
    }
    let switch = feature_switch(page.feature);
    let (prefs, features) = owner(view, binding(switch)?);
    Some(Destination {
        page: prefs,
        section: features,
        control: switch,
    })
}

/// The first control drawn in section `section` of page `page` in `view`,
/// used to carry the current place across a layout switch.
pub fn control_at(view: SettingsView, page: usize, section: usize) -> Option<ControlId> {
    let pages = pages_for(view);
    let p = pages.get(page)?;
    let s = p.sections.get(section)?;
    BINDINGS
        .iter()
        .find(|b| owner(view, b) == (p.title, s.title))
        .map(|b| b.id)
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
        ("Widgets", "Now Playing"),
        ("Widgets", "Shelf"),
        ("Widgets", "Clipboard"),
        ("Widgets", "Wallpaper"),
        ("Widgets", "Moving text"),
        ("Widgets", "Stats"),
        ("Widgets", "Focus Timer"),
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
        ("Settings", "Features"),
        ("Settings", "Theme"),
        ("Settings", "General"),
        ("Settings", "Storage"),
    ];

    fn all_on() -> AppConfig {
        let mut cfg = AppConfig::default();
        cfg.notch.enabled = true;
        cfg.overlay_enabled = true;
        cfg.flash.enabled = true;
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
        for pair in SNAPSHOT_SECTIONS {
            assert!(
                BINDINGS.iter().any(|b| b.old == *pair),
                "no logical setting maps {pair:?}"
            );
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
                    BINDINGS.iter().any(|b| b.new == (p.title, s.title)),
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
        cfg.overlay_enabled = false;
        cfg.notch.enabled = false;
        for view in [
            SettingsView::Old,
            SettingsView::New,
            SettingsView::Experimental,
        ] {
            let dest = resolve(view, ControlId("banner.message"), &cfg).unwrap();
            assert_eq!(dest.control, ControlId("settings.features.banner"));
            assert_eq!(dest.section, "Features");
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
}
