//! Release cards for “What’s new”.
//!
//! The cards are compiled in: no network, no links, no images fetched. Each
//! one points at a setting by [`ControlId`], and read state is kept by card ID
//! so a copy change never marks a card unread again.

use super::navigation::{self, ControlId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Announcement {
    pub id: &'static str,
    pub version: &'static str,
    pub date: &'static str,
    pub title: &'static str,
    pub body: &'static str,
    pub action: &'static str,
    pub target: ControlId,
}

/// Published cards, newest first. IDs never change once shipped.
pub const RELEASES: &[Announcement] = &[
    Announcement {
        id: "clearer-panels",
        version: "0.11.1",
        date: "29 Dec 2026",
        title: "One matching look",
        body: "The Dock, Control Center and menus now follow your notch’s accent and font, and small text in the notch is easier to read. Every Settings page now shares one tidy layout too.",
        action: "Choose an accent",
        target: ControlId("notch.surface.accent"),
    },
    Announcement {
        id: "lighter-background",
        version: "0.11.1",
        date: "29 Dec 2026",
        title: "Easier on your PC",
        body: "Venu no longer keeps your processor busy after you close Settings, and moving text in the banner and notch takes far less work.",
        action: "See the banner",
        target: ControlId("settings.features.banner"),
    },
    Announcement {
        id: "window-swipe-side-buttons",
        version: "0.11.0",
        date: "24 Dec 2026",
        title: "Switch windows with a side mouse button",
        body: "Choose Custom key under Hold key, click the button, then press Back or Forward on your mouse. Hold it to browse windows. A quick tap still goes back or forward.",
        action: "Choose a hold key",
        target: ControlId("window_swipe.controls"),
    },
    Announcement {
        id: "glass-in-screenshots",
        version: "0.11.0",
        date: "24 Dec 2026",
        title: "Venu now shows up in screenshots",
        body: "On Windows 11, the Dock, Control Center, notch, menus and flash appear in screenshots, recordings and screen sharing, glass included. The Dock also stays put when a capture ends.",
        action: "Adjust the Dock’s glass",
        target: ControlId("dock.appearance"),
    },
    Announcement {
        id: "app-usage-live",
        version: "0.11.0",
        date: "24 Dec 2026",
        title: "See an app’s live CPU, RAM and GPU",
        body: "Right-click a running app in the Dock or Control Center. The figures update every second and include the app’s helper processes. Icons also leave the Dock as soon as their window closes.",
        action: "Open Dock settings",
        target: ControlId("dock.appearance"),
    },
    Announcement {
        id: "glass-dock",
        version: "0.10.0",
        date: "22 Dec 2026",
        title: "Keep your apps on the Dock",
        body: "Turn on the Dock to replace the Windows taskbar. It follows your Windows pins and keeps your folders and separators. Right-click to unlock and reorder apps. Try window previews, Genie, and a separate clock panel.",
        action: "Open Dock settings",
        target: ControlId("dock.appearance"),
    },
    Announcement {
        id: "control-center",
        version: "0.10.0",
        date: "22 Dec 2026",
        title: "Open Control Center with or without the Dock",
        body: "Open Control Center from Venu’s tray menu or the Dock clock for quick controls, tray apps and notifications. Scroll through sample lists in Settings. Right-click a running app in either menu to see CPU and RAM usage. End task stops it immediately and can discard unsaved changes.",
        action: "Preview Control Center",
        target: ControlId("control_center.preview"),
    },
    Announcement {
        id: "window-swipe",
        version: "0.10.0",
        date: "22 Dec 2026",
        title: "Swipe or scroll through recent windows",
        body: "Enable Switch Windows under Preferences › Features. Hold your chosen key and move the mouse or scroll to browse previews. Release to switch or press Esc to cancel. Try it in Settings and adjust sensitivity, the background and the optional hint.",
        action: "Set up Switch Windows",
        target: ControlId("window_swipe.controls"),
    },
    Announcement {
        id: "ai-usage-local",
        version: "0.10.0",
        date: "22 Dec 2026",
        title: "See Claude Code and Codex usage without hooks",
        body: "Turn on local reading to see token counts in the notch. Expand it for 24-hour and seven-day totals, reported limits and reset times. Add a separate history folder for a second profile per tool.",
        action: "Open AI usage",
        target: ControlId("widgets.usage.options"),
    },
    Announcement {
        id: "update-check",
        version: "0.9.0",
        date: "14 Dec 2026",
        title: "Updates in one click",
        body: "Venu now looks for new versions once a day and installs them when you press Update. Find it in Preferences › General.",
        action: "Open update settings",
        target: ControlId("settings.updates"),
    },
    Announcement {
        id: "smooth-frame-rate",
        version: "0.9.0",
        date: "14 Dec 2026",
        title: "Smoother on fast screens",
        body: "Animation now matches your screen's refresh rate, up to 240 fps. Pick your own rate, or turn on Save battery to hold it at 60.",
        action: "Open animation settings",
        target: ControlId("settings.frame_rate"),
    },
    Announcement {
        id: "settings-new-view",
        version: "0.8.0",
        date: "14 Dec 2026",
        title: "Three ways to view Settings",
        body: "The New badge marks the view switcher above your settings. In New View every page has tabs, like Appearance. Experimental puts the preview beside the controls on wide windows. Preferences now sits with the pages, under a thin line, and Star on GitHub opens Venu’s project page from the bottom of the sidebar.",
        action: "Explore Settings",
        target: ControlId("settings.view"),
    },
    Announcement {
        id: "settings-stage",
        version: "0.8.0",
        date: "14 Dec 2026",
        title: "See your notch on a desktop",
        body: "The preview is drawn by the notch itself, so every widget, shape and movement matches your desktop, with your real song and stats. Split widgets, activity pods and border effects show there too. Even spacing keeps labels aligned with controls.",
        action: "Open the preview",
        target: ControlId("notch.shape.preset"),
    },
    Announcement {
        id: "settings-theme",
        version: "0.8.0",
        date: "14 Dec 2026",
        title: "Light, dark or glass Settings",
        body: "Choose Glass + tint, Dark or Light for the Settings window. The notch keeps its own colours.",
        action: "Choose a theme",
        target: ControlId("settings.theme"),
    },
    Announcement {
        id: "settings-sounds-motion",
        version: "0.8.0",
        date: "14 Dec 2026",
        title: "Soft sounds and calmer motion",
        body: "Turn on short, quiet sounds as you change settings, or Reduce motion to swap movement for quick fades.",
        action: "Open preferences",
        target: ControlId("settings.sounds"),
    },
    Announcement {
        id: "settings-click-through-way-out",
        version: "0.8.0",
        date: "14 Dec 2026",
        title: "A way back from click-through",
        body: "While clicks pass through the notch, a line under the title bar turns it off or resets your controls in one click, on every page. Both can be undone.",
        action: "Open controls",
        target: ControlId("notch.controls.click_through"),
    },
    Announcement {
        id: "widgets-moving-text-message",
        version: "0.8.0",
        date: "14 Dec 2026",
        title: "Edit your notch message in Widgets",
        body: "Type directly in Moving text without turning on Banner. Both use the same message.",
        action: "Edit message",
        target: ControlId("widgets.marquee.options"),
    },
    Announcement {
        id: "0.7.0-shapes",
        version: "0.7.0",
        date: "28 Nov 2026",
        title: "Seven new notch shapes",
        body: "Try Squircle, Tech or Bevel and fine-tune the corners to fit your desktop.",
        action: "Explore shapes",
        target: ControlId("notch.shape.preset"),
    },
    Announcement {
        id: "0.7.0-spacing",
        version: "0.7.0",
        date: "28 Nov 2026",
        title: "Give your widgets more room",
        body: "Adjust the space above and below the resting notch.",
        action: "Adjust spacing",
        target: ControlId("notch.size.padding_vertical"),
    },
    Announcement {
        id: "0.6.1-widgets",
        version: "0.6.1",
        date: "27 Oct 2026",
        title: "Choose your widgets",
        body: "Decide what appears as you scroll through the notch.",
        action: "Choose widgets",
        target: ControlId("widgets.media.enabled"),
    },
];

/// Cards waiting for a release. Never shown; version and date are filled in
/// when the release ships (see AGENTS.md).
pub const UNRELEASED: &[Announcement] = &[];

/// How many of `cards` are not in `read`.
pub fn unread_count(cards: &[Announcement], read: &[String]) -> usize {
    cards
        .iter()
        .filter(|c| !read.iter().any(|r| r == c.id))
        .count()
}

pub fn is_read(card: &Announcement, read: &[String]) -> bool {
    read.iter().any(|r| r == card.id)
}

/// Record `id` as read, once. Unknown IDs already in `read` are kept.
/// Returns whether anything changed.
pub fn mark_read(read: &mut Vec<String>, id: &str) -> bool {
    if read.iter().any(|r| r == id) {
        return false;
    }
    read.push(id.to_owned());
    true
}

/// Record every card in `cards` as read. Returns whether anything changed.
pub fn mark_all_read(read: &mut Vec<String>, cards: &[Announcement]) -> bool {
    let mut changed = false;
    for c in cards {
        changed |= mark_read(read, c.id);
    }
    changed
}

/// Why a catalogue is not fit to ship, if it is not.
pub fn validate(published: &[Announcement], pending: &[Announcement]) -> Result<(), String> {
    let mut ids = std::collections::HashSet::new();
    for c in published.iter().chain(pending) {
        if !ids.insert(c.id) {
            return Err(format!("duplicate card id {}", c.id));
        }
        if navigation::binding(c.target).is_none() {
            return Err(format!(
                "card {} targets unknown control {}",
                c.id, c.target.0
            ));
        }
        if c.title.is_empty() || c.body.is_empty() || c.action.is_empty() {
            return Err(format!("card {} is missing copy", c.id));
        }
    }
    for c in published {
        if c.version.is_empty() || c.date.is_empty() {
            return Err(format!("published card {} has no version or date", c.id));
        }
    }
    for c in pending {
        if !c.version.is_empty() || !c.date.is_empty() {
            return Err(format!("pending card {} guesses a version or date", c.id));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_catalog_production_data_is_valid() {
        validate(RELEASES, UNRELEASED).unwrap();
        assert_eq!(RELEASES[0].version, env!("CARGO_PKG_VERSION"));
        assert_eq!(RELEASES.len(), 20);
        assert!(RELEASES
            .iter()
            .all(|c| !UNRELEASED.iter().any(|u| u.id == c.id)));
    }

    #[test]
    fn release_catalog_rejects_duplicates_bad_targets_and_guessed_dates() {
        let dup = [RELEASES[0], RELEASES[0]];
        assert!(validate(&dup, &[]).is_err());
        let mut bad = RELEASES[0];
        bad.target = ControlId("nowhere.at.all");
        assert!(validate(&[bad], &[]).is_err());
        let mut guessed = RELEASES[0];
        guessed.date = "";
        guessed.version = "0.9.0";
        assert!(validate(&[], &[guessed]).is_err());
        let mut undated = RELEASES[1];
        undated.date = "";
        assert!(validate(&[undated], &[]).is_err());
    }

    #[test]
    fn release_read_state_counts_marks_once_and_keeps_unknown_ids() {
        let mut read = vec!["from-a-newer-venu".to_owned()];
        let n = RELEASES.len();
        assert_eq!(unread_count(RELEASES, &read), n);
        assert!(mark_read(&mut read, "0.7.0-spacing"));
        assert!(!mark_read(&mut read, "0.7.0-spacing"));
        assert_eq!(unread_count(RELEASES, &read), n - 1);
        assert!(mark_all_read(&mut read, RELEASES));
        assert_eq!(unread_count(RELEASES, &read), 0);
        assert!(read.contains(&"from-a-newer-venu".to_owned()));
        assert_eq!(read.len(), n + 1, "each id appended at most once");

        // A newer release with one new id yields exactly one unread.
        let newer = Announcement {
            id: "0.10.0-new",
            ..RELEASES[0]
        };
        let catalogue = [newer, RELEASES[0], RELEASES[1], RELEASES[2]];
        assert_eq!(unread_count(&catalogue, &read), 1);
    }

    #[test]
    fn release_read_state_copy_changes_keep_read_state() {
        let mut read = Vec::new();
        mark_read(&mut read, RELEASES[0].id);
        let reworded = Announcement {
            title: "Different words",
            body: "Other copy.",
            ..RELEASES[0]
        };
        assert!(is_read(&reworded, &read));
    }
}
