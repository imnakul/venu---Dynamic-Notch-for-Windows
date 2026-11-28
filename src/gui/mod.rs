use eframe::egui::{
    self, Align, Align2, Color32, Frame, Layout, Margin, Rect, RichText, Rounding, Sense, Stroke,
    Vec2,
};
use parking_lot::RwLock;
use std::sync::Arc;

use crate::config::{
    AppConfig, BorderEffect, BorderEffectConfig, CornerStyle, EffectScope, FlashAnim,
    FlashBackground, FlashContent, FlashLayout, NotchAlign, NotchConfig, NotchTheme, ShapeConfig,
    ShapePreset, SlideKind, StatusItem,
};

mod color_picker;
mod control_pages;
mod controls;
mod effect_preview;
mod filedlg;
mod font_setup;
mod glass;
mod notch_preview;
mod theme;
mod wallpaper;

static SETTINGS_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
static EGUI_CTX: parking_lot::RwLock<Option<egui::Context>> = parking_lot::RwLock::new(None);

pub fn get_egui_context() -> Option<egui::Context> {
    EGUI_CTX.read().clone()
}

unsafe extern "system" fn enum_windows_callback(
    hwnd: windows::Win32::Foundation::HWND,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::BOOL {
    let mut pid = 0u32;
    windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == std::process::id() {
        let mut buffer = [0u16; 512];
        let len = windows::Win32::UI::WindowsAndMessaging::GetWindowTextW(hwnd, &mut buffer);
        if len > 0 {
            let text = String::from_utf16_lossy(&buffer[..len as usize]);
            if (text.contains("Venu") || text.contains("MovingText")) && !text.contains("Tray") {
                let out_ptr = lparam.0 as *mut isize;
                *out_ptr = hwnd.0 as isize;
                return windows::Win32::Foundation::BOOL(0);
            }
        }
    }
    windows::Win32::Foundation::BOOL(1)
}

pub unsafe fn find_settings_hwnd() -> Option<windows::Win32::Foundation::HWND> {
    let raw = SETTINGS_HWND.load(std::sync::atomic::Ordering::SeqCst);
    if raw != 0 {
        let hwnd = windows::Win32::Foundation::HWND(raw as *mut _);
        if windows::Win32::UI::WindowsAndMessaging::IsWindow(hwnd).as_bool() {
            return Some(hwnd);
        }
    }

    let title = windows::core::HSTRING::from("Venu - Settings");
    if let Ok(hwnd) = windows::Win32::UI::WindowsAndMessaging::FindWindowW(
        None,
        windows::core::PCWSTR(title.as_ptr()),
    ) {
        if !hwnd.is_invalid() && hwnd.0 != std::ptr::null_mut() {
            let mut pid = 0u32;
            windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == std::process::id() {
                SETTINGS_HWND.store(hwnd.0 as isize, std::sync::atomic::Ordering::SeqCst);
                return Some(hwnd);
            }
        }
    }

    let mut found_hwnd_raw: isize = 0;
    let _ = windows::Win32::UI::WindowsAndMessaging::EnumWindows(
        Some(enum_windows_callback),
        windows::Win32::Foundation::LPARAM(&mut found_hwnd_raw as *mut isize as isize),
    );
    if found_hwnd_raw != 0 {
        let hwnd = windows::Win32::Foundation::HWND(found_hwnd_raw as *mut _);
        SETTINGS_HWND.store(found_hwnd_raw, std::sync::atomic::Ordering::SeqCst);
        return Some(hwnd);
    }

    None
}

/// Wake an existing Settings viewport after it has been hidden. Requesting an
/// egui repaint alone does not wake every backend once its only window is
/// hidden, so post the native restore to the known Settings HWND as well; the
/// next eframe update still applies its viewport visibility/focus commands.
pub fn wake_settings_window() -> bool {
    let Some(hwnd) = (unsafe { find_settings_hwnd() }) else {
        return false;
    };

    unsafe {
        windows::Win32::UI::WindowsAndMessaging::ShowWindowAsync(
            hwnd,
            windows::Win32::UI::WindowsAndMessaging::SW_RESTORE,
        )
        .as_bool()
    }
}

pub fn setup_custom_fonts(ctx: &egui::Context) {
    font_setup::setup_custom_fonts(ctx);
}

/// The settings window's fixed size, in points. Big enough that the longest
/// tab needs only a short scroll, small enough to float beside the notch
/// without covering what is being tuned.
pub const WINDOW_SIZE: [f32; 2] = [940.0, 640.0];

/// The smallest the window can be dragged to.
pub const MIN_WINDOW_SIZE: [f32; 2] = [720.0, 480.0];

/// How close to an edge the pointer has to be to resize the window. The
/// window has no system frame, so it draws its own grips.
const RESIZE_GRIP: f32 = 6.0;

/// Narrowest a page lays out at; a narrower window scrolls it sideways.
const PAGE_MIN_WIDTH: f32 = 470.0;
/// Room inside the page on every side, so no setting touches its edges.
const PAGE_PADDING: f32 = 16.0;

const SIDEBAR_WIDTH: f32 = 224.0;
/// How long the notch's pages take to fold open or shut in the rail.
const NAV_TREE_SECS: f32 = 0.18;

/// The label column of a [`SettingsApp::slider_line`]. Fixed, so every slider
/// on a page starts at the same x whatever its label says.
const SLIDER_LABEL_WIDTH: f32 = 84.0;

/// Room left beside a slider for its value readout.
const SLIDER_VALUE_WIDTH: f32 = 84.0;

/// Width of a slider's value box. Fixed, so a page's sliders end on the same
/// edge as its dropdowns and colour buttons.
const SLIDER_VALUE_BOX: f32 = 76.0;

/// Accents offered as one-click swatches. Anything else is one click further,
/// in the full picker beside them.
const ACCENT_PRESETS: [[f32; 4]; 8] = [
    [0.463, 0.580, 0.980, 1.0], // periwinkle, the default
    [0.220, 0.741, 0.973, 1.0], // cyan, the logo's
    [0.204, 0.827, 0.600, 1.0], // mint
    [0.639, 0.902, 0.208, 1.0], // lime
    [0.984, 0.749, 0.141, 1.0], // amber
    [0.976, 0.451, 0.086, 1.0], // orange
    [0.957, 0.247, 0.369, 1.0], // rose
    [0.659, 0.333, 0.969, 1.0], // violet
];

/// On/off switches in place of egui's checkboxes: a pill track that fills
/// with the accent, and a round knob that slides across. Named so a call site
/// reads like the checkbox it replaced.
trait ToggleExt {
    fn toggle(&mut self, on: &mut bool, label: impl Into<egui::WidgetText>) -> egui::Response;
}

impl ToggleExt for egui::Ui {
    fn toggle(&mut self, on: &mut bool, label: impl Into<egui::WidgetText>) -> egui::Response {
        let label: egui::WidgetText = label.into();
        // A switch on its own in a card is a setting row like any other:
        // its name on the left, the switch at the right edge.
        if !label.is_empty() && SettingsApp::toggle_is_row(self) {
            let text = label.text().to_owned();
            SettingsApp::row_begin(self);
            let response = self
                .horizontal(|ui| {
                    ui.label(
                        RichText::new(text)
                            .font(theme::medium(theme::SIZE_LABEL))
                            .color(theme::text_primary()),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.toggle(on, ""))
                        .inner
                })
                .inner;
            SettingsApp::row_end(self, 0.0);
            return response;
        }
        let track = Vec2::new(34.0, 20.0);
        let galley = (!label.is_empty()).then(|| {
            label.into_galley(
                self,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                theme::medium(theme::SIZE_LABEL),
            )
        });
        let text_width = galley.as_ref().map_or(0.0, |g| g.size().x + 10.0);
        let size = Vec2::new(track.x + text_width, track.y.max(20.0));
        let (rect, mut response) = self.allocate_exact_size(size, Sense::click());
        if response.clicked() {
            *on = !*on;
            response.mark_changed();
        }
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::Checkbox, self.is_enabled(), *on, "")
        });

        let t = self.ctx().animate_bool_with_time(response.id, *on, 0.16);
        let hover = response.hovered() && self.is_enabled();
        let fade = if self.is_enabled() { 1.0 } else { 0.4 };
        let track_rect = Rect::from_min_size(
            egui::pos2(rect.left(), rect.center().y - track.y * 0.5),
            track,
        );
        let off = if hover {
            theme::outline_strong()
        } else {
            theme::rail()
        };
        self.painter().rect_filled(
            track_rect,
            Rounding::same(track.y * 0.5),
            lerp_color(off, theme::accent(), t).gamma_multiply(fade),
        );
        // The knob stretches a little while pressed, like a finger on it.
        let press = self.ctx().animate_bool_with_time(
            response.id.with("press"),
            response.is_pointer_button_down_on(),
            0.08,
        );
        let radius = track.y * 0.5 - 2.0;
        let stretch = press * 3.0;
        let x = egui::lerp(
            (track_rect.left() + radius + 2.0)..=(track_rect.right() - radius - 2.0 - stretch),
            t,
        );
        let knob = Rect::from_min_max(
            egui::pos2(x - radius, track_rect.center().y - radius),
            egui::pos2(x + radius + stretch, track_rect.center().y + radius),
        );
        self.painter().rect_filled(
            knob.translate(Vec2::new(0.0, 0.5)).expand(0.5),
            Rounding::same(radius + 0.5),
            Color32::from_black_alpha(60).gamma_multiply(fade),
        );
        self.painter().rect_filled(
            knob,
            Rounding::same(radius),
            Color32::WHITE.gamma_multiply(fade),
        );

        if let Some(galley) = galley {
            let pos = egui::pos2(
                track_rect.right() + 10.0,
                rect.center().y - galley.size().y * 0.5,
            );
            self.painter()
                .galley(pos, galley, theme::text_primary().gamma_multiply(fade));
        }
        response
    }
}

/// Rounding of the window's own corners, which Windows 11 applies; the hairline
/// frame is drawn to match.
const WINDOW_ROUNDING: f32 = 8.0;

/// The three things Venu puts on screen, plus the app's own settings. Every
/// page belongs to one, and a page whose feature is switched off leaves the
/// rail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Feature {
    Notch,
    Banner,
    Flash,
    Settings,
}

impl Feature {
    fn enabled(self, cfg: &AppConfig) -> bool {
        match self {
            Feature::Notch => cfg.notch.enabled,
            Feature::Banner => cfg.overlay_enabled,
            Feature::Flash => cfg.flash.enabled,
            Feature::Settings => true,
        }
    }
}

/// The glyph drawn beside a page in the rail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Icon {
    Notch,
    Monitor,
    Bolt,
    Gear,
}

/// One section of a page: a heading and the controls under it.
struct Section {
    title: &'static str,
    /// What someone might type to find this section, beyond its title: the
    /// names of the controls in it, and what people tend to call them.
    keywords: &'static str,
    draw: fn(&mut egui::Ui, &mut PageCtx<'_>),
    /// Set for a widget's settings: drawn inside that widget's row on
    /// the Widgets page, which opens when clicked, rather than as a
    /// section of its own.
    widget: Option<SlideKind>,
}

/// One page: a single scrolling column of sections.
///
/// A new feature is one entry in [`PAGES`], or one more section on a page,
/// and one function. The rail, search and the transitions pick it up.
struct Page {
    feature: Feature,
    title: &'static str,
    /// One line under the heading, only where the name alone does not say
    /// what the page is.
    blurb: Option<&'static str>,
    /// Tabs that split a long page into parts, one shown at a time: a
    /// label and the index of the part's first section. Empty for a page
    /// shown whole.
    tabs: &'static [(&'static str, usize)],
    sections: &'static [Section],
}

impl Page {
    /// The sections shown under tab `tab`: all of them on a page without
    /// tabs.
    fn part(&self, tab: usize) -> std::ops::Range<usize> {
        if self.tabs.is_empty() {
            return 0..self.sections.len();
        }
        let tab = tab.min(self.tabs.len() - 1);
        let end = self.tabs.get(tab + 1).map_or(self.sections.len(), |t| t.1);
        self.tabs[tab].1..end
    }

    /// The tab a section is shown under.
    fn part_of(&self, section: usize) -> usize {
        self.tabs
            .iter()
            .rposition(|(_, first)| *first <= section)
            .unwrap_or(0)
    }
}

const BANNER_BLURB: &str =
    "A strip of text across the screen, still or scrolling, anywhere you place it.";
const FLASH_BLURB: &str =
    "Text or an image that appears on screen for a few seconds, every so often.";

/// Everything a page is allowed to touch. Passed as one struct so adding a
/// shared resource later does not mean editing every page signature.
struct PageCtx<'a> {
    cfg: &'a mut AppConfig,
    /// Set by any page that edited the config, so the shell knows to save.
    changed: &'a mut bool,
    temp_text: &'a mut String,
    preview: &'a mut wallpaper::PreviewCache,
    native_notification_action: &'a mut Option<NativeNotificationAction>,
    /// Which shortcut is listening for keys, by its index.
    recording_hotkey: &'a mut Option<usize>,
}

#[derive(Clone, Copy)]
enum NativeNotificationAction {
    Connect,
    Disconnect,
}

/// The notch's pages are the first [`NOTCH_PAGES`] entries; they sit under
/// one collapsible row in the rail.
const NOTCH_PAGES: usize = 3;
/// Index of the Settings page, pinned to the bottom of the rail.
const SETTINGS_PAGE: usize = 5;

/// The rail, top to bottom. Order here is order on screen.
const PAGES: &[Page] = &[
    Page {
        feature: Feature::Notch,
        title: "Appearance",
        blurb: None,
        tabs: &[("Look", 0), ("Size & position", 4), ("Behaviour", 6)],
        sections: &[
            Section {
                title: "Style",
                keywords: "theme surface dark light frosted transparent blurred acrylic glass \
                           accent panel colour color font typeface 24-hour clock collapse delay",
                draw: SettingsApp::tab_notch_style,
                widget: None,
            },
            Section {
                title: "Shape",
                keywords: "shape roundness rounded corners radius shoulders curve fused bezel \
                           outline border hairline sheen highlight shadow depth pill soft sharp \
                           classic preset look tech cut chamfer ticks slanted slant trapezoid \
                           squircle hud brackets bevel tab handle",
                draw: SettingsApp::tab_notch_shape,
                widget: None,
            },
            Section {
                title: "Layout",
                keywords: "split pill segments multiple items several faces left right side \
                           satellite pods live activities agent claude codex timer calendar \
                           media now playing beside notch",
                draw: SettingsApp::tab_notch_layout,
                widget: None,
            },
            Section {
                title: "Border effects",
                keywords: "rainbow rgb glass reflection shine sweep breathe glow animation \
                           interval continuous loop duration preview aurora comet neon \
                           heartbeat fire pill only open panel",
                draw: SettingsApp::tab_notch_effects,
                widget: None,
            },
            Section {
                title: "Size",
                keywords: "width height padding spacing collapsed expanded pill panel dimensions",
                draw: SettingsApp::tab_notch_size,
                widget: None,
            },
            Section {
                title: "Position",
                keywords: "monitor display screen align left centre center right offset \
                           placement",
                draw: SettingsApp::tab_notch_position,
                widget: None,
            },
            Section {
                title: "Behaviour",
                keywords: "keep above always on top default collapsed face rest",
                draw: SettingsApp::tab_notch_behaviour,
                widget: None,
            },
            Section {
                title: "Controls",
                keywords: "open close click hover delay accidental fullscreen full screen game \
                           esc escape outside leave automatic click through pass through reset \
                           scroll wheel pages mouse middle click back forward side button ctrl \
                           alt shift trigger keyboard shortcut hotkey global toggle pause right \
                           click context menu",
                draw: SettingsApp::tab_notch_controls,
                widget: None,
            },
        ],
    },
    Page {
        feature: Feature::Notch,
        title: "Widgets",
        blurb: None,
        tabs: &[],
        sections: &[
            Section {
                title: "Your widgets",
                keywords: "widgets features slides order reorder drag arrange show hide on off \
                           add remove deck carousel faces media clock usage stats timer \
                           calendar shelf clipboard quick toggles",
                draw: SettingsApp::tab_notch_features,
                widget: None,
            },
            Section {
                title: "Status",
                keywords: "focus heading one line task list on deck todo checklist",
                draw: SettingsApp::tab_slides_status,
                widget: Some(SlideKind::Status),
            },
            Section {
                title: "Now Playing",
                keywords: "media music player song video youtube spotify wave equaliser \
                           equalizer bars album cover thumbnail timeline size",
                draw: SettingsApp::tab_slides_media,
                widget: Some(SlideKind::Media),
            },
            Section {
                title: "Shelf",
                keywords: "shelf pin files folders apps shortcuts scripts bat screenshots \
                           downloads recent launcher drop copy",
                draw: SettingsApp::tab_slides_shelf,
                widget: Some(SlideKind::Shelf),
            },
            Section {
                title: "Clipboard",
                keywords: "clipboard history copy paste text snippets private",
                draw: SettingsApp::tab_slides_clipboard,
                widget: Some(SlideKind::Clipboard),
            },
            Section {
                title: "Wallpaper",
                keywords: "image picture photo caption crop",
                draw: SettingsApp::tab_slides_wallpaper,
                widget: Some(SlideKind::Wallpaper),
            },
            Section {
                title: "Moving text",
                keywords: "marquee scrolling text size override",
                draw: SettingsApp::tab_slides_marquee,
                widget: Some(SlideKind::Marquee),
            },
            Section {
                title: "Stats",
                keywords: "cpu ram memory gpu power battery system usage monitor",
                draw: SettingsApp::page_app_stats,
                widget: Some(SlideKind::Stats),
            },
            Section {
                title: "Focus Timer",
                keywords: "pomodoro focus timer break rounds countdown",
                draw: SettingsApp::tab_slides_timer,
                widget: Some(SlideKind::Timer),
            },
            Section {
                title: "Calendar",
                keywords: "calendar events meetings ical ics google outlook agenda",
                draw: SettingsApp::tab_slides_calendar,
                widget: Some(SlideKind::Calendar),
            },
        ],
    },
    Page {
        feature: Feature::Notch,
        title: "Notifications",
        blurb: None,
        tabs: &[],
        sections: &[
            Section {
                title: "General",
                keywords: "enable dynamic notifications alerts toast windows",
                draw: SettingsApp::tab_notif_general,
                widget: None,
            },
            Section {
                title: "Apps",
                keywords: "allowed apps whitelist antigravity codex claude cursor terminal \
                           vs code slack discord program colours colors badge",
                draw: SettingsApp::tab_notif_apps,
                widget: None,
            },
            Section {
                title: "Alerts",
                keywords: "toast duration alert border animation glow drain battery charging \
                           low battery charger",
                draw: SettingsApp::tab_notif_alerts,
                widget: None,
            },
            Section {
                title: "Integration",
                keywords: "webhook server port http post test alert clear",
                draw: SettingsApp::tab_notif_integration,
                widget: None,
            },
        ],
    },
    Page {
        feature: Feature::Banner,
        title: "Banner",
        blurb: Some(BANNER_BLURB),
        tabs: &[],
        sections: &[
            Section {
                title: "Edges",
                keywords: "edge marquee edges top right bottom left strip thickness clearance \
                           margins padding",
                draw: SettingsApp::tab_edge_general,
                widget: None,
            },
            Section {
                title: "Message",
                keywords: "text message presets spacing repeat gap",
                draw: SettingsApp::tab_edge_message,
                widget: None,
            },
            Section {
                title: "Style",
                keywords: "font family size bold italic text colour color background",
                draw: SettingsApp::tab_edge_style,
                widget: None,
            },
            Section {
                title: "Motion",
                keywords: "scroll speed reverse direction still always on top click through",
                draw: SettingsApp::tab_edge_motion,
                widget: None,
            },
        ],
    },
    Page {
        feature: Feature::Flash,
        title: "Flash",
        blurb: Some(FLASH_BLURB),
        tabs: &[],
        sections: &[
            Section {
                title: "Schedule",
                keywords: "flashscreen reminders schedule interval every duration preview \
                           monitor always on top click through",
                draw: SettingsApp::tab_flash_general,
                widget: None,
            },
            Section {
                title: "Content",
                keywords: "text image quote what appears message",
                draw: SettingsApp::tab_flash_content,
                widget: None,
            },
            Section {
                title: "Style",
                keywords: "font type size bold italic colour color shine sweep background \
                           backdrop dim",
                draw: SettingsApp::tab_flash_style,
                widget: None,
            },
            Section {
                title: "Animation",
                keywords: "animation enter exit fade zoom slide speed",
                draw: SettingsApp::tab_flash_animation,
                widget: None,
            },
        ],
    },
    Page {
        feature: Feature::Settings,
        title: "Settings",
        blurb: None,
        tabs: &[],
        sections: &[
            Section {
                title: "Features",
                keywords: "enable disable on off notch banner edge marquee flash flashscreen \
                           show hide",
                draw: SettingsApp::tab_settings_features,
                widget: None,
            },
            Section {
                title: "Theme",
                keywords: "accent colour color theme glass blur transparency strength frosted \
                           opacity background",
                draw: SettingsApp::tab_settings_appearance,
                widget: None,
            },
            Section {
                title: "General",
                keywords: "pin always on top float floating window launch on startup sign in \
                           autostart boot",
                draw: SettingsApp::tab_settings_general,
                widget: None,
            },
            Section {
                title: "Storage",
                keywords: "settings file path config json copy",
                draw: SettingsApp::tab_prefs_storage,
                widget: None,
            },
        ],
    },
];

/// Which rows of the Widgets list are open, kept in egui's memory so it
/// survives switching pages but not a restart.
mod widget_list {
    use super::SlideKind;
    use eframe::egui;

    fn open_id() -> egui::Id {
        egui::Id::new("widgets_open")
    }

    fn reveal_id() -> egui::Id {
        egui::Id::new("widgets_reveal")
    }

    pub(super) fn is_open(ctx: &egui::Context, kind: SlideKind) -> bool {
        ctx.data(|d| d.get_temp::<Vec<SlideKind>>(open_id()))
            .is_some_and(|open| open.contains(&kind))
    }

    /// Open a row; with `reveal`, also scroll it into view next time the
    /// list is drawn.
    pub(super) fn open(ctx: &egui::Context, kind: SlideKind, reveal: bool) {
        ctx.data_mut(|d| {
            let open = d.get_temp_mut_or_default::<Vec<SlideKind>>(open_id());
            if !open.contains(&kind) {
                open.push(kind);
            }
            if reveal {
                d.insert_temp(reveal_id(), Some(kind));
            }
        });
    }

    pub(super) fn toggle(ctx: &egui::Context, kind: SlideKind) {
        ctx.data_mut(|d| {
            let open = d.get_temp_mut_or_default::<Vec<SlideKind>>(open_id());
            if let Some(at) = open.iter().position(|k| *k == kind) {
                open.remove(at);
            } else {
                open.push(kind);
            }
        });
    }

    /// Whether `kind` was asked to be brought into view; asking clears it.
    pub(super) fn take_reveal(ctx: &egui::Context, kind: SlideKind) -> bool {
        ctx.data_mut(|d| {
            let slot = d.get_temp_mut_or_default::<Option<SlideKind>>(reveal_id());
            if *slot == Some(kind) {
                *slot = None;
                true
            } else {
                false
            }
        })
    }
}

/// The settings section drawn inside a widget's row, if it has any.
fn widget_settings(kind: SlideKind) -> Option<&'static Section> {
    PAGES
        .iter()
        .flat_map(|p| p.sections.iter())
        .find(|s| s.widget == Some(kind))
}

/// Every section whose title, page or keywords contain all the words of
/// `query`, as `(page, section)` indices, in rail order. Pages of a feature
/// that is switched off are left out: they are not in the rail either.
fn search(query: &str, cfg: &AppConfig) -> Vec<(usize, usize)> {
    let terms: Vec<String> = query.split_whitespace().map(|t| t.to_lowercase()).collect();
    if terms.is_empty() {
        return Vec::new();
    }
    let mut hits = Vec::new();
    for (p, page) in PAGES.iter().enumerate() {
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

thread_local! {
    /// The rail row under the pointer this frame, if any, for the gliding
    /// hover wash.
    static RAIL_HOVER: std::cell::Cell<Option<Rect>> = const { std::cell::Cell::new(None) };
    /// The heading of the section being drawn. A section's own first title
    /// that says the same thing is skipped, so no heading is repeated.
    static HEADING: std::cell::Cell<&'static str> = const { std::cell::Cell::new("") };
    /// The card the settings of the section being drawn sit in, if any.
    static CARD: std::cell::RefCell<Option<Card>> = const { std::cell::RefCell::new(None) };
}

/// Room inside a card: from its edges to the settings on it, and above and
/// below each setting.
const CARD_PAD_X: f32 = 16.0;
const ROW_PAD_Y: f32 = 12.0;

/// A rounded panel behind a group of settings, one setting to a row with a
/// hairline between rows. Its background is painted when the group ends,
/// into a slot kept for it beneath the rows, since its height is only known
/// once they are drawn.
struct Card {
    painter: egui::Painter,
    slot: egui::layers::ShapeIdx,
    left: f32,
    right: f32,
    top: f32,
    /// Rows drawn so far: every one after the first gets a line above it.
    rows: usize,
    /// Where the cursor was when the last row ended. Content after it that
    /// is not a row of its own needs the card's bottom padding added.
    row_end: f32,
    /// How deep inside a row drawing is. A row inside a row (a slider line
    /// in a stacked row, say) is part of its parent, not a row of its own.
    depth: usize,
}

impl SettingsApp {
    fn card_begin(ui: &mut egui::Ui, left: f32, right: f32) {
        let painter = ui.painter().clone();
        let slot = painter.add(egui::Shape::Noop);
        let top = ui.cursor().top();
        // Padding at the top whatever comes first: a row, a note, a list.
        ui.add_space(ROW_PAD_Y);
        CARD.with(|c| {
            *c.borrow_mut() = Some(Card {
                painter,
                slot,
                left,
                right,
                top,
                rows: 0,
                depth: 0,
                row_end: f32::NAN,
            })
        });
    }

    /// Closes the open card, painting its panel. Returns whether one was open.
    fn card_end(ui: &mut egui::Ui) -> bool {
        let Some(card) = CARD.with(|c| c.borrow_mut().take()) else {
            return false;
        };
        if ui.cursor().top() - card.top <= ROW_PAD_Y + 1.0 {
            // Nothing was drawn: take back the top padding.
            ui.add_space(-ROW_PAD_Y);
            return true;
        }
        // A card that ends on loose content rather than a row still gets
        // the padding a row would have left under itself.
        if (ui.cursor().top() - card.row_end).abs() > 0.5 {
            ui.add_space(ROW_PAD_Y - ui.spacing().item_spacing.y);
        }
        let rect = Rect::from_min_max(
            egui::pos2(card.left, card.top),
            egui::pos2(card.right, ui.cursor().top()),
        );
        card.painter.set(card.slot, {
            let mut shape =
                egui::epaint::RectShape::filled(rect, Rounding::same(12.0), theme::card());
            shape.stroke = Stroke::new(1.0, theme::divider());
            shape
        });
        true
    }

    /// Ends one card and starts the next, where a section splits its
    /// settings into groups. `between` is drawn in the gap, or in place
    /// when there is no card. Returns whether there was one.
    fn card_break(ui: &mut egui::Ui, between: impl FnOnce(&mut egui::Ui)) -> bool {
        let Some((left, right, top)) = CARD.with(|c| {
            c.borrow()
                .as_ref()
                .filter(|card| card.depth == 0)
                .map(|card| (card.left, card.right, card.top))
        }) else {
            between(ui);
            return false;
        };
        let empty = ui.cursor().top() - top <= ROW_PAD_Y + 1.0;
        Self::card_end(ui);
        if !empty {
            ui.add_space(18.0);
        }
        between(ui);
        Self::card_begin(ui, left, right);
        true
    }

    /// Starts a row: a line above it unless it is the card's first.
    fn row_begin(ui: &mut egui::Ui) {
        CARD.with(|c| {
            let mut c = c.borrow_mut();
            let Some(card) = c.as_mut() else { return };
            card.depth += 1;
            if card.depth > 1 {
                return;
            }
            if card.rows == 0 && (ui.cursor().top() - card.top) <= ROW_PAD_Y + 0.5 {
                // The card's own top padding is already there.
            } else {
                let y = ui.cursor().top();
                card.painter.hline(
                    card.left + CARD_PAD_X..=card.right - CARD_PAD_X,
                    y,
                    Stroke::new(1.0, theme::divider()),
                );
                ui.add_space(ROW_PAD_Y);
            }
            card.rows += 1;
        });
    }

    /// Ends a row. Outside a card, `loose` is the gap left under it.
    fn row_end(ui: &mut egui::Ui, loose: f32) {
        let gap = CARD.with(|c| match c.borrow_mut().as_mut() {
            Some(card) => {
                card.depth = card.depth.saturating_sub(1);
                if card.depth == 0 {
                    card.row_end = ui.cursor().top() + ROW_PAD_Y;
                }
                (card.depth == 0).then_some(ROW_PAD_Y)
            }
            None => Some(loose),
        });
        if let Some(gap) = gap {
            ui.add_space(gap);
        }
    }

    /// Whether a toggle drawn here should be a row of its own: at the top
    /// of a card, not inside some other row.
    fn toggle_is_row(ui: &egui::Ui) -> bool {
        ui.layout().is_vertical()
            && CARD.with(|c| c.borrow().as_ref().is_some_and(|card| card.depth == 0))
    }
}

pub struct SettingsApp {
    config: Arc<RwLock<AppConfig>>,
    temp_text: String,
    /// Index into [`PAGES`].
    active: usize,
    /// Whether the notch's pages are showing under its row in the rail.
    notch_open: bool,
    /// A section picked from search results, to scroll to on the next frame,
    /// and when it was picked, so its heading can glow for a moment.
    jump: Option<(usize, f64)>,
    /// The section to bring to the top of the page on the next frame.
    scroll_to: Option<usize>,
    /// Runs 0 to 1 while a new page rises into place. Held at 1 the rest of
    /// the time, so a settled window does no animation work at all.
    slide: f32,
    /// The palette in force last frame. The style is only rebuilt when this
    /// changes, which is while the glass slider moves and never otherwise.
    palette: Option<theme::Palette>,
    /// Decoded wallpaper, kept between frames so the preview does not re-read
    /// the file sixty times a second.
    preview: wallpaper::PreviewCache,
    /// Whether the window is on screen. Venu is a tray app: most of the time
    /// this is false, and a hidden window has nothing worth redrawing.
    on_screen: bool,
    /// The search box. Non-empty, the rail lists matching tabs instead.
    query: String,
    /// `None` until the window exists and the blur has been asked for; then
    /// whether Windows agreed to it.
    blurred: Option<bool>,
    logo: Option<egui::TextureHandle>,
    /// A Windows-notification permission action picked on this frame. Run
    /// after the config lock is released: the consent prompt is a WinRT call
    /// that must not happen while the notch thread is waiting on that lock.
    native_notification_action: Option<NativeNotificationAction>,
    /// The shortcut being recorded, if any.
    recording_hotkey: Option<usize>,
}

/// A strong ease-out — the same shape as `cubic-bezier(0.23, 1, 0.32, 1)`.
///
/// Almost all of the distance is covered in the first third of the duration,
/// so the movement reads as a response to the click rather than as a wait.
fn ease_out(t: f32) -> f32 {
    if t >= 1.0 {
        1.0
    } else {
        1.0 - 2f32.powf(-10.0 * t)
    }
}

/// Seconds as a person would say them: "45 s", "5 min", "2 h 30 min".
///
/// The flash interval runs from 5 seconds to 4 hours, and a raw seconds read
/// out ("7200 s") makes the slider's low end unusable.
fn flash_interval_text(v: f64) -> String {
    let s = v.round() as u64;
    if s < 60 {
        format!("{s} s")
    } else if s < 3600 {
        if s % 60 == 0 {
            format!("{} min", s / 60)
        } else {
            format!("{:.1} min", s as f64 / 60.0)
        }
    } else {
        let (h, m) = (s / 3600, (s % 3600) / 60);
        if m == 0 {
            format!("{h} h")
        } else {
            format!("{h} h {m} min")
        }
    }
}

/// The logo for the rail, decoded once at a size that stays crisp at 200%.
fn load_logo(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let image = image::load_from_memory(include_bytes!("../../assets/icon.png")).ok()?;
    let image = image
        .resize_exact(64, 64, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    let pixels = egui::ColorImage::from_rgba_unmultiplied([64, 64], image.as_raw());
    Some(ctx.load_texture("venu_logo", pixels, egui::TextureOptions::LINEAR))
}

impl SettingsApp {
    /// `on_screen` is false when Venu was started into the tray, which is what
    /// the sign-in entry does.
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        config: Arc<RwLock<AppConfig>>,
        on_screen: bool,
    ) -> Self {
        crate::startup_log::record_event("settings_gui_created");
        *EGUI_CTX.write() = Some(cc.egui_ctx.clone());
        setup_custom_fonts(&cc.egui_ctx);

        let mut style = (*cc.egui_ctx.style()).clone();
        // Spacing, padding and type are set with the palette, in
        // theme::apply_style.
        style.spacing.slider_width = 240.0;
        // Nothing here is text to copy, and selectable labels would swallow
        // the drags that move the window by its title bar.
        style.interaction.selectable_labels = false;
        cc.egui_ctx.set_style(style);

        let current_text = config.read().text.clone();
        Self {
            config,
            temp_text: current_text,
            active: 0,
            notch_open: true,
            jump: None,
            scroll_to: None,
            slide: 1.0,
            palette: None,
            preview: wallpaper::PreviewCache::new(),
            on_screen,
            query: String::new(),
            blurred: None,
            logo: load_logo(&cc.egui_ctx),
            native_notification_action: None,
            recording_hotkey: None,
        }
    }

    /// Resize from any edge or corner: the window has no system frame, so
    /// it shows the resize cursor near an edge and hands a press there to
    /// Windows as a resize.
    fn resize_grips(ctx: &egui::Context) {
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

    fn section_title(ui: &mut egui::Ui, title: &str) {
        if HEADING.with(|h| h.get().eq_ignore_ascii_case(title)) {
            return;
        }
        // In a card, a title starts a new group: it ends the card above
        // and sits between the two.
        let draw = |ui: &mut egui::Ui| {
            ui.add_space(4.0);
            ui.label(
                RichText::new(title)
                    .font(theme::semibold(theme::SIZE_HELP))
                    .color(theme::text_tertiary()),
            );
            ui.add_space(2.0);
        };
        Self::card_break(ui, draw);
    }

    fn divider(ui: &mut egui::Ui) {
        // In a card, a divider splits it into two cards instead.
        if Self::card_break(ui, |_| {}) {
            return;
        }
        ui.add_space(6.0);
        let width = ui.available_width();
        let (line, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), Sense::hover());
        ui.painter().hline(
            line.x_range(),
            line.center().y,
            Stroke::new(1.0, theme::divider()),
        );
        ui.add_space(16.0);
    }

    fn row_stacked(
        ui: &mut egui::Ui,
        label: &str,
        help: Option<&str>,
        add_contents: impl FnOnce(&mut egui::Ui),
    ) {
        Self::row_begin(ui);
        ui.label(
            RichText::new(label)
                .font(theme::medium(theme::SIZE_LABEL))
                .color(theme::text_primary()),
        );
        if let Some(h) = help {
            ui.add_space(2.0);
            ui.label(
                RichText::new(h)
                    .size(theme::SIZE_HELP)
                    .color(theme::text_secondary()),
            );
        }
        ui.add_space(8.0);
        ui.scope(|ui| {
            // A slider under a heading runs the full width of the column, so
            // the sliders on a page share both their edges.
            ui.spacing_mut().interact_size.x = SLIDER_VALUE_BOX;
            ui.spacing_mut().slider_width = (ui.available_width() - SLIDER_VALUE_WIDTH).max(160.0);
            add_contents(ui);
        });
        Self::row_end(ui, 18.0);
    }

    /// A round swatch for the accent chooser, ringed when it is the one in use.
    fn accent_dot(ui: &mut egui::Ui, rgba: [f32; 4], picked: bool) -> egui::Response {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
        let color = Color32::from_rgb(
            (rgba[0] * 255.0).round() as u8,
            (rgba[1] * 255.0).round() as u8,
            (rgba[2] * 255.0).round() as u8,
        );
        let ring = ui
            .ctx()
            .animate_bool_with_time(response.id.with("ring"), picked, 0.16);
        let hover =
            ui.ctx()
                .animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.1);
        let center = rect.center();
        // The swatch shrinks inside its ring when picked, so the ring reads as
        // a setting rather than an outline.
        ui.painter()
            .circle_filled(center, 10.0 - 2.5 * ring + hover * 1.0, color);
        if ring > 0.01 {
            ui.painter().circle_stroke(
                center,
                12.0,
                Stroke::new(1.6, Color32::WHITE.gamma_multiply(ring)),
            );
        }
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    }

    /// One labelled slider on its own line: a short label in a fixed column,
    /// then the slider filling the rest. Returns whether the value changed.
    fn slider_line(
        ui: &mut egui::Ui,
        label: &str,
        slider: controls::Slider<'_, impl egui::emath::Numeric>,
    ) -> bool {
        Self::row_begin(ui);
        let changed = ui
            .horizontal(|ui| {
                // The label column lines sliders up; a label too long for it
                // widens its own line rather than running under the slider.
                let galley = ui.painter().layout_no_wrap(
                    label.to_owned(),
                    egui::FontId::proportional(12.0),
                    theme::text_secondary(),
                );
                let width = SLIDER_LABEL_WIDTH.max(galley.size().x + 12.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::hover());
                ui.painter().galley(
                    rect.left_center() - Vec2::new(0.0, galley.size().y / 2.0),
                    galley,
                    theme::text_secondary(),
                );
                ui.spacing_mut().interact_size.x = SLIDER_VALUE_BOX;
                ui.spacing_mut().slider_width =
                    (ui.available_width() - SLIDER_VALUE_WIDTH).max(120.0);
                ui.add(slider).changed()
            })
            .inner;
        Self::row_end(ui, 0.0);
        changed
    }

    /// A label, with optional help under it, and its control on the same
    /// line at the right: for dropdowns, which are too narrow to deserve a
    /// line of their own.
    fn row_select(
        ui: &mut egui::Ui,
        label: &str,
        help: Option<&str>,
        add_contents: impl FnOnce(&mut egui::Ui),
    ) {
        Self::row_begin(ui);
        ui.horizontal(|ui| {
            let text_width = (ui.available_width() - controls::DROPDOWN_WIDTH - 24.0).max(140.0);
            ui.vertical(|ui| {
                ui.set_width(text_width);
                ui.label(
                    RichText::new(label)
                        .font(theme::medium(theme::SIZE_LABEL))
                        .color(theme::text_primary()),
                );
                if let Some(h) = help {
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(h)
                            .size(theme::SIZE_HELP)
                            .color(theme::text_secondary()),
                    );
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), add_contents);
        });
        Self::row_end(ui, 16.0);
    }

    fn row_inline(ui: &mut egui::Ui, label: &str, add_contents: impl FnOnce(&mut egui::Ui)) {
        Self::row_begin(ui);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(label)
                    .font(theme::medium(theme::SIZE_LABEL))
                    .color(theme::text_primary()),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                add_contents(ui);
            });
        });
        Self::row_end(ui, 12.0);
    }

    // -- chrome ----------------------------------------------------------

    /// Logo and name at the top of the rail. Also a handle: the window has no
    /// system title bar, so this and the page header are what move it.
    fn draw_brand(ui: &mut egui::Ui, logo: Option<&egui::TextureHandle>) {
        let (rect, response) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), 36.0),
            Sense::click_and_drag(),
        );
        if response.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }

        let mark = Rect::from_min_size(
            rect.left_center() - Vec2::new(-4.0, 13.0),
            Vec2::splat(26.0),
        );
        if let Some(logo) = logo {
            ui.painter().image(
                logo.id(),
                mark,
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        let text_x = mark.right() + 10.0;
        ui.painter().text(
            egui::pos2(text_x, rect.center().y - 7.0),
            Align2::LEFT_CENTER,
            "Venu",
            egui::FontId::proportional(14.5),
            theme::text_primary(),
        );
        ui.painter().text(
            egui::pos2(text_x, rect.center().y + 9.0),
            Align2::LEFT_CENTER,
            "Settings",
            egui::FontId::proportional(11.0),
            theme::text_tertiary(),
        );
    }

    /// The search box. Typing filters the rail down to the tabs that match.
    fn draw_search(ui: &mut egui::Ui, query: &mut String, id: egui::Id) {
        let height = 32.0;
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
        let focused = ui.memory(|m| m.has_focus(id));
        let ring = ui
            .ctx()
            .animate_bool_with_time(id.with("ring"), focused, 0.14);

        ui.painter().rect(
            rect,
            Rounding::same(8.0),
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

        let field = Rect::from_min_max(
            rect.left_top() + Vec2::new(28.0, 0.0),
            rect.right_bottom() - Vec2::new(if query.is_empty() { 8.0 } else { 28.0 }, 0.0),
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
                .font(egui::FontId::proportional(12.5))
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
    fn rail_row(
        ui: &mut egui::Ui,
        icon: Option<Icon>,
        label: &str,
        detail: Option<&str>,
        selected: bool,
    ) -> (Rect, bool) {
        let width = ui.available_width();
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::click());

        // The hover wash is not painted here: one wash glides between
        // rows, painted by the caller with [`Self::paint_rail_hover`].
        if response.hovered() && !selected {
            RAIL_HOVER.with(|h| h.set(Some(rect)));
        }
        let tone = if selected {
            theme::text_primary()
        } else {
            theme::text_secondary()
        };

        let mut x = rect.left() + 12.0;
        if let Some(icon) = icon {
            let glyph_tone = if selected { theme::accent() } else { tone };
            paint_icon(
                ui.painter(),
                icon,
                egui::pos2(x + 2.0, rect.center().y),
                glyph_tone,
            );
        }
        // A row without an icon is a child row: its label lines up with its
        // parent's, which is what makes the indent read as belonging.
        x += 20.0;
        let galley =
            ui.painter()
                .layout_no_wrap(label.to_owned(), egui::FontId::proportional(13.0), tone);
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

        ui.add_space(1.0);
        (rect, response.clicked())
    }

    /// Paint the rail's selection pill at `target`, gliding from wherever it
    /// was. Only the vertical position moves: rows are all one size.
    fn paint_rail_pill(ui: &egui::Ui, pill: egui::layers::ShapeIdx, target: Rect, key: &str) {
        let y = ui
            .ctx()
            .animate_value_with_time(egui::Id::new(key), target.top(), 0.2);
        let moved = Rect::from_min_size(egui::pos2(target.left(), y), target.size());
        ui.painter().set(
            pill,
            egui::Shape::Vec(vec![
                egui::Shape::rect_filled(moved, Rounding::same(8.0), theme::accent_wash()),
                egui::Shape::rect_filled(
                    Rect::from_min_size(
                        moved.left_top() + Vec2::new(0.0, 8.0),
                        Vec2::new(2.5, moved.height() - 16.0),
                    ),
                    Rounding::same(2.0),
                    theme::accent(),
                ),
            ]),
        );
    }

    /// Paint the rail's hover wash into `shape`: one wash that glides from
    /// row to row as the pointer moves, rather than each row lighting up on
    /// its own. Fades in where the pointer enters and out when it leaves.
    fn paint_rail_hover(ui: &egui::Ui, shape: egui::layers::ShapeIdx, key: &str) {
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
                        Rounding::same(8.0),
                        theme::surface().gamma_multiply(alpha),
                    ),
                );
            }
        }
    }

    /// The navigation rail: the notch as a collapsible row with its pages
    /// under it, then the Banner and Flash. Only features that are switched
    /// on are listed. Settings is drawn on its own, pinned to the bottom.
    fn draw_nav(
        ui: &mut egui::Ui,
        active: usize,
        cfg: &AppConfig,
        notch_open: &mut bool,
    ) -> Option<usize> {
        let hover = ui.painter().add(egui::Shape::Noop);
        let pill = ui.painter().add(egui::Shape::Noop);
        let mut target = None;
        let mut picked = None;

        if cfg.notch.enabled {
            let in_notch = active < NOTCH_PAGES;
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
            Self::paint_chevron(
                ui.painter(),
                row.right_center() - Vec2::new(16.0, 0.0),
                open,
            );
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
                .unwrap_or(41.0 * NOTCH_PAGES as f32);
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
                for (index, page) in PAGES.iter().enumerate().take(NOTCH_PAGES) {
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

        for (index, page) in PAGES.iter().enumerate().skip(NOTCH_PAGES) {
            if index == SETTINGS_PAGE || !page.feature.enabled(cfg) {
                continue;
            }
            let icon = match page.feature {
                Feature::Flash => Icon::Bolt,
                _ => Icon::Monitor,
            };
            let selected = active == index;
            let (rect, clicked) = Self::rail_row(ui, Some(icon), page.title, None, selected);
            if selected {
                target = Some(rect);
            }
            if clicked {
                picked = Some(index);
            }
        }

        if let Some(target) = target {
            Self::paint_rail_pill(ui, pill, target, "nav_pill");
        }
        Self::paint_rail_hover(ui, hover, "nav_hover");
        picked
    }

    /// The Settings row, drawn under the features. Returns whether it was
    /// clicked.
    fn draw_settings_row(ui: &mut egui::Ui, active: usize) -> bool {
        let hover = ui.painter().add(egui::Shape::Noop);
        let pill = ui.painter().add(egui::Shape::Noop);
        let selected = active == SETTINGS_PAGE;
        let (rect, clicked) = Self::rail_row(
            ui,
            Some(Icon::Gear),
            PAGES[SETTINGS_PAGE].title,
            None,
            selected,
        );
        if selected {
            Self::paint_rail_pill(ui, pill, rect, "settings_pill");
        }
        Self::paint_rail_hover(ui, hover, "settings_hover");
        clicked
    }

    /// A small chevron that turns from pointing right (closed) to pointing
    /// down (open) as `open` runs from 0 to 1.
    fn paint_chevron(painter: &egui::Painter, center: egui::Pos2, open: f32) {
        let angle = open * std::f32::consts::FRAC_PI_2;
        let (sin, cos) = angle.sin_cos();
        let turn = |x: f32, y: f32| center + Vec2::new(x * cos - y * sin, x * sin + y * cos);
        let stroke = Stroke::new(1.4, theme::text_tertiary());
        painter.line_segment([turn(-1.6, -3.6), turn(2.0, 0.0)], stroke);
        painter.line_segment([turn(2.0, 0.0), turn(-1.6, 3.6)], stroke);
    }

    /// The rail while searching: one row per matching section.
    fn draw_results(ui: &mut egui::Ui, query: &str, cfg: &AppConfig) -> Option<(usize, usize)> {
        let hits = search(query, cfg);
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            ui.label(
                RichText::new(match hits.len() {
                    0 => "No results".to_owned(),
                    1 => "1 result".to_owned(),
                    n => format!("{n} results"),
                })
                .size(theme::SIZE_HELP)
                .color(theme::text_tertiary()),
            );
        });
        ui.add_space(4.0);

        if hits.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.add_space(12.0);
                ui.label(
                    RichText::new("Try a setting's name, like \"blur\", \"font\" or \"monitor\".")
                        .size(theme::SIZE_HELP)
                        .color(theme::text_secondary()),
                );
            });
            return None;
        }

        let hover = ui.painter().add(egui::Shape::Noop);
        let mut picked = None;
        for (p, s) in hits {
            let page = &PAGES[p];
            let icon = match page.feature {
                Feature::Notch => Icon::Notch,
                Feature::Banner => Icon::Monitor,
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
    fn draw_section(ui: &mut egui::Ui, section: &Section, cx: &mut PageCtx<'_>) {
        HEADING.with(|h| h.set(section.title));
        // The section's settings sit on a card, inset from its edges.
        let left = ui.cursor().left();
        let right = left + ui.available_width();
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
    fn fold(ui: &mut egui::Ui, id: egui::Id, reveal: f32, add: impl FnOnce(&mut egui::Ui)) {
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
    fn section_heading(ui: &mut egui::Ui, title: &str, glow: f32, open: f32) -> egui::Response {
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

    /// The page heading, which doubles as the window's title bar: it moves
    /// the window and carries the pin, minimise and close buttons.
    fn draw_title_bar(
        ui: &mut egui::Ui,
        page: &Page,
        pinned: &mut bool,
        click_through: bool,
    ) -> TitleAction {
        let (bar, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::hover());
        let drag = ui.interact(bar, egui::Id::new("title_drag"), Sense::click_and_drag());
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }

        ui.painter().text(
            bar.left_center() + Vec2::new(0.0, 4.0),
            Align2::LEFT_CENTER,
            page.title,
            theme::semibold(theme::SIZE_TITLE),
            theme::text_primary(),
        );

        let mut action = TitleAction::None;
        let controls = [
            (Glyph::Close, "Hide to tray"),
            (Glyph::Minimize, "Minimise"),
            (
                Glyph::Pin,
                if *pinned {
                    "Floating above other windows — click to unpin"
                } else {
                    "Keep this window above others"
                },
            ),
        ];
        let mut right = bar.right() + 6.0;
        for (glyph, tip) in controls {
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
                    .rect_filled(rect, Rounding::same(7.0), wash.gamma_multiply(hover));
            }
            let lit = glyph == Glyph::Pin && *pinned;
            let tone = if lit {
                theme::accent()
            } else if hover > 0.5 {
                theme::text_primary()
            } else {
                theme::text_secondary()
            };
            paint_glyph(ui.painter(), glyph, rect.center(), tone);

            if response.clicked() {
                action = match glyph {
                    Glyph::Close => TitleAction::Hide,
                    Glyph::Minimize => TitleAction::Minimize,
                    _ => {
                        *pinned = !*pinned;
                        TitleAction::Pin
                    }
                };
            }
        }

        // Ways out, always within reach: switch click-through off, or put
        // every notch control back to its default.
        let mut x = right - 6.0;
        let mut pill = |label: &str, tip: &str, lit: bool, id: &str| -> bool {
            let galley = ui.painter().layout_no_wrap(
                label.to_owned(),
                egui::FontId::proportional(12.0),
                theme::text_primary(),
            );
            let w = galley.size().x + 24.0;
            let rect =
                Rect::from_min_size(egui::pos2(x - w, bar.center().y - 13.0), Vec2::new(w, 26.0));
            x -= w + 8.0;
            let response = ui
                .interact(rect, egui::Id::new(("title_pill", id)), Sense::click())
                .on_hover_text(tip)
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let hover =
                ui.ctx()
                    .animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.1);
            let fill = if lit {
                theme::accent().gamma_multiply(0.75 + 0.25 * hover)
            } else {
                theme::surface().gamma_multiply(1.0 + hover)
            };
            ui.painter().rect_filled(rect, Rounding::same(13.0), fill);
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                label,
                egui::FontId::proportional(12.0),
                if lit {
                    theme::on_accent()
                } else {
                    theme::text_primary()
                },
            );
            response.clicked()
        };
        if pill(
            "Reset controls",
            "Put opening, closing, click-through, the menu and the wheel back to their defaults",
            false,
            "reset",
        ) {
            action = TitleAction::ResetControls;
        }
        if click_through
            && pill(
                "Clicks pass through · Turn off",
                "The notch lets clicks through to the window underneath. Turn that off.",
                true,
                "through",
            )
        {
            action = TitleAction::ClickThroughOff;
        }
        action
    }

    // -- tabs --------------------------------------------------------------
    //
    // Each one is a thin arrangement of the sections below it. Keeping the
    // sections separate from the tabs is what lets a section move to another
    // tab without touching its body.

    fn tab_notch_behaviour(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        Self::sec_notch_basics(ui, cx.cfg, cx.changed);
    }

    fn tab_notch_size(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        Self::sec_notch_size(ui, cx.cfg, cx.changed);
    }

    fn tab_notch_position(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        Self::sec_notch_place(ui, cx.cfg, cx.changed);
    }

    fn tab_notch_style(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        Self::sec_notch_look(ui, cx.cfg, cx.changed);
    }

    fn tab_notch_layout(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        Self::sec_notch_layout(ui, cx.cfg, cx.changed);
    }

    fn tab_notch_shape(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        Self::sec_notch_shape(ui, cx.cfg, cx.changed);
    }

    fn tab_notch_effects(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        Self::sec_notch_effects(ui, cx.cfg, cx.changed);
    }

    fn tab_slides_status(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        Self::sec_status_now(ui, cx.cfg, cx.changed);
        Self::sec_status_deck(ui, cx.cfg, cx.changed);
    }

    fn tab_slides_wallpaper(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        Self::sec_wallpaper(ui, cx.preview, cx.cfg, cx.changed);
    }

    fn tab_slides_timer(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        Self::sec_timer(ui, cx.cfg, cx.changed);
    }

    fn tab_slides_calendar(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        Self::sec_calendar(ui, cx.cfg, cx.changed);
    }

    fn sec_timer(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Right now");
        let view = crate::notch::timer::view(&cfg.notch.timer);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(view.clock())
                    .font(egui::FontId::monospace(26.0))
                    .color(theme::text_primary()),
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new(format!(
                    "{}{}",
                    view.phase.label(),
                    if view.running {
                        ""
                    } else {
                        "  \u{00B7}  PAUSED"
                    }
                ))
                .font(egui::FontId::monospace(12.0))
                .color(theme::text_tertiary()),
            );
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let start = controls::Btn::new(if view.running { "Pause" } else { "Start" }).primary();
            if ui.add(start).clicked() {
                crate::notch::timer::toggle(&cfg.notch.timer);
            }
            if controls::button(ui, "Skip").clicked() {
                crate::notch::timer::skip(&cfg.notch.timer);
            }
            if controls::button(ui, "Reset").clicked() {
                crate::notch::timer::reset();
            }
        });
        // The readout counts down while this tab is open.
        if view.running {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(500));
        }

        Self::divider(ui);
        Self::section_title(ui, "Lengths");
        let t = &mut cfg.notch.timer;
        Self::row_stacked(
            ui,
            "Rounds",
            Some("Each round is focus then a break. After the last round comes a long break."),
            |ui| {
                *changed |= Self::slider_line(
                    ui,
                    "Focus",
                    controls::Slider::new(&mut t.focus_mins, 1..=120).suffix(" min"),
                );
                *changed |= Self::slider_line(
                    ui,
                    "Break",
                    controls::Slider::new(&mut t.short_break_mins, 1..=30).suffix(" min"),
                );
                *changed |= Self::slider_line(
                    ui,
                    "Long break",
                    controls::Slider::new(&mut t.long_break_mins, 1..=60).suffix(" min"),
                );
                *changed |=
                    Self::slider_line(ui, "Rounds", controls::Slider::new(&mut t.rounds, 1..=8));
            },
        );
        if ui
            .toggle(&mut t.auto_start_breaks, "Start breaks on their own")
            .changed()
        {
            *changed = true;
        }
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "The notch says when each round ends. Start, pause and skip from the Timer \
                 slide itself, or from here.",
            )
            .size(theme::SIZE_HELP)
            .color(theme::text_secondary()),
        );
    }

    fn sec_calendar(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        use crate::notch::calendar::{self, Status};

        Self::section_title(ui, "Your calendar");
        let cal = &mut cfg.notch.calendar;
        Self::row_stacked(
            ui,
            "iCal link",
            Some(
                "Google Calendar: Settings \u{2192} your calendar \u{2192} \u{201C}Secret address \
                 in iCal format\u{201D}. Outlook: Settings \u{2192} Calendar \u{2192} Shared \
                 calendars \u{2192} Publish, then copy the ICS link. A path to an .ics file \
                 works too.",
            ),
            |ui| {
                if ui
                    .add(
                        controls::field(&mut cal.source)
                            .hint_text(
                                RichText::new(
                                    "https://calendar.google.com/calendar/ical/.../basic.ics",
                                )
                                .color(theme::text_tertiary()),
                            )
                            .desired_width(f32::INFINITY),
                    )
                    .changed()
                {
                    *changed = true;
                }
            },
        );

        let status = calendar::status();
        ui.horizontal(|ui| {
            let (text, tone) = match &status {
                Status::Unset => ("Not connected".to_owned(), theme::text_tertiary()),
                Status::Loading => ("Loading\u{2026}".to_owned(), theme::text_secondary()),
                Status::Ready => ("Connected".to_owned(), Color32::from_rgb(77, 219, 140)),
                Status::Failed(e) => (e.clone(), Color32::from_rgb(244, 114, 114)),
            };
            let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
            ui.painter().circle_filled(dot.center(), 3.5, tone);
            ui.label(RichText::new(text).size(theme::SIZE_HELP).color(tone));
            if !cal.source.trim().is_empty() && controls::small_button(ui, "Refresh now").clicked()
            {
                calendar::refresh_now();
            }
        });
        if matches!(status, Status::Loading) {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(500));
        }
        ui.add_space(14.0);

        Self::row_stacked(ui, "Check for changes every", None, |ui| {
            *changed |= ui
                .add(controls::Slider::new(&mut cal.refresh_mins, 5..=120).suffix(" min"))
                .changed();
        });

        let events = calendar::upcoming(calendar::now_local(), 3);
        if !events.is_empty() {
            Self::divider(ui);
            Self::section_title(ui, "Coming up");
            for ev in events {
                let (y, m, d) = calendar::civil_from_days(ev.start.div_euclid(1440));
                let when = if ev.all_day {
                    format!("{y}-{m:02}-{d:02}  all day")
                } else {
                    let mins = ev.start.rem_euclid(1440);
                    format!("{y}-{m:02}-{d:02}  {:02}:{:02}", mins / 60, mins % 60)
                };
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(when)
                            .font(egui::FontId::monospace(12.0))
                            .color(theme::text_tertiary()),
                    );
                    ui.label(
                        RichText::new(&ev.title)
                            .size(theme::SIZE_LABEL)
                            .color(theme::text_primary()),
                    );
                });
            }
        }
    }

    fn tab_slides_marquee(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        Self::sec_notch_marquee(ui, cx.cfg, cx.changed);
    }

    fn tab_notif_general(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        Self::sec_notif_general(ui, cx.cfg, cx.changed);
        Self::divider(ui);
        Self::sec_notif_windows(ui, cx);
    }

    fn tab_notif_apps(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        Self::sec_notif_apps(ui, cx.cfg, cx.changed);
        Self::divider(ui);
        Self::sec_notif_colors(ui, cx.cfg, cx.changed);
    }

    fn tab_notif_alerts(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        Self::sec_notif_alerts(ui, cx.cfg, cx.changed);
    }

    fn tab_notif_integration(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        Self::sec_notif_integration(ui, cx.cfg, cx.changed);
    }

    fn tab_edge_general(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        Self::sec_edge_edges(ui, cx.cfg, cx.changed);
        Self::divider(ui);
        Self::sec_edge_margins(ui, cx.cfg, cx.changed);
    }

    fn tab_edge_message(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        Self::sec_marquee_message(ui, cx.temp_text, cx.cfg, cx.changed);
    }

    fn tab_edge_style(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        Self::sec_edge_type(ui, cx.cfg, cx.changed);
        Self::divider(ui);
        Self::sec_edge_color(ui, cx.cfg, cx.changed);
    }

    fn tab_edge_motion(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        Self::sec_edge_motion(ui, cx.cfg, cx.changed);
        Self::divider(ui);
        Self::sec_edge_window(ui, cx.cfg, cx.changed);
    }

    fn tab_flash_general(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        Self::sec_flash_preview(ui);
        Self::sec_flash_schedule(ui, cx.cfg, cx.changed);
        Self::divider(ui);
        Self::sec_flash_behavior(ui, cx.cfg, cx.changed);
    }

    fn tab_flash_content(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        Self::sec_flash_content(ui, cx.cfg, cx.changed);
    }

    fn tab_flash_style(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        // An image brings its own look; there is no type to set.
        if cx.cfg.flash.content != FlashContent::Image {
            Self::sec_flash_type(ui, cx.cfg, cx.changed);
            Self::divider(ui);
        }
        Self::sec_flash_backdrop(ui, cx.cfg, cx.changed);
    }

    fn tab_flash_animation(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        Self::sec_flash_anim(ui, cx.cfg, cx.changed);
    }

    fn page_app_stats(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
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
                                .size(theme::SIZE_HELP)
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
                                    .size(theme::SIZE_HELP)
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
                            .size(theme::SIZE_HELP)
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
            .size(theme::SIZE_HELP)
            .color(theme::text_secondary()),
        );
    }

    /// A feature's on/off row: its name, an optional line saying what it is,
    /// and a switch on the right. Returns whether the switch moved.
    fn feature_switch(ui: &mut egui::Ui, name: &str, about: Option<&str>, on: &mut bool) -> bool {
        let mut changed = false;
        ui.horizontal(|ui| {
            let text_width = (ui.available_width() - 64.0).max(160.0);
            ui.vertical(|ui| {
                ui.set_width(text_width);
                ui.label(
                    RichText::new(name)
                        .font(theme::medium(theme::SIZE_LABEL))
                        .color(theme::text_primary()),
                );
                if let Some(about) = about {
                    ui.add_space(1.0);
                    ui.label(
                        RichText::new(about)
                            .size(theme::SIZE_HELP)
                            .color(theme::text_secondary()),
                    );
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                changed = ui.toggle(on, "").changed();
            });
        });
        ui.add_space(14.0);
        changed
    }

    fn tab_settings_features(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        let cfg = &mut *cx.cfg;
        let mut changed = Self::feature_switch(ui, "Notch", None, &mut cfg.notch.enabled);
        changed |= Self::feature_switch(ui, "Banner", Some(BANNER_BLURB), &mut cfg.overlay_enabled);
        changed |= Self::feature_switch(ui, "Flash", Some(FLASH_BLURB), &mut cfg.flash.enabled);
        if changed {
            *cx.changed = true;
        }
    }

    fn tab_settings_appearance(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        let win = &mut cx.cfg.settings_window;

        Self::row_stacked(ui, "Accent colour", None, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                for preset in ACCENT_PRESETS {
                    if Self::accent_dot(ui, preset, win.accent == preset).clicked() {
                        win.accent = preset;
                        *cx.changed = true;
                    }
                }
                ui.add_space(6.0);
                if color_picker::color_picker_button(ui, "Custom accent", &mut win.accent).changed()
                {
                    win.accent[3] = 1.0;
                    *cx.changed = true;
                }
            });
        });

        Self::row_stacked(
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

    fn tab_settings_general(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        let win = &mut cx.cfg.settings_window;
        Self::row_inline(ui, "Float above other windows", |ui| {
            if ui
                .toggle(&mut win.pinned, "")
                .on_hover_text("Also on the pin button at the top of every page")
                .changed()
            {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::WindowLevel(if win.pinned {
                        egui::WindowLevel::AlwaysOnTop
                    } else {
                        egui::WindowLevel::Normal
                    }));
                *cx.changed = true;
            }
        });

        let store = crate::autostart::managed_by_windows();
        // Why the last request did not stick, kept until the next one.
        let note_id = egui::Id::new("startup_note");
        Self::row_inline(ui, "Start with Windows", |ui| {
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
        });
        ui.add_space(-8.0);
        ui.label(
            RichText::new("Venu starts quietly in the tray when you sign in.")
                .size(theme::SIZE_HELP)
                .color(theme::text_secondary()),
        );
        if let Some(text) = ui.ctx().data(|d| d.get_temp::<String>(note_id)) {
            ui.label(
                RichText::new(text)
                    .size(theme::SIZE_HELP)
                    .color(Color32::from_rgb(244, 160, 92)),
            );
        }
        if cx.cfg.launch_on_startup && !store {
            if let Some(cmd) = crate::autostart::registered_command() {
                ui.label(
                    RichText::new(cmd)
                        .size(theme::SIZE_HELP)
                        .color(theme::text_tertiary()),
                );
            }
        }
    }

    fn tab_prefs_storage(ui: &mut egui::Ui, _cx: &mut PageCtx<'_>) {
        ui.label(
            RichText::new("Saved here as soon as you change anything.")
                .size(theme::SIZE_HELP)
                .color(theme::text_secondary()),
        );
        ui.add_space(8.0);

        let path = AppConfig::config_path();
        let shown = path.display().to_string();
        let mut readonly = shown.as_str();
        // Right to left: the button takes its width first and the path
        // fills what is left, so the row never runs past the card.
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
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

    fn draw_preview_bar(ui: &mut egui::Ui, cfg: &AppConfig) {
        ui.horizontal(|ui| {
            let (dot_rect, _) = ui.allocate_exact_size(Vec2::new(8.0, 8.0), Sense::hover());
            ui.painter()
                .circle_filled(dot_rect.center(), 3.0, theme::accent());

            ui.label(
                RichText::new("Preview")
                    .font(theme::medium(theme::SIZE_HELP))
                    .color(theme::text_secondary()),
            );
            ui.add_space(14.0);

            let bg_color = Color32::from_rgba_unmultiplied(
                (cfg.colors.bg_color[0] * 255.0) as u8,
                (cfg.colors.bg_color[1] * 255.0) as u8,
                (cfg.colors.bg_color[2] * 255.0) as u8,
                (cfg.colors.bg_color[3] * 255.0) as u8,
            );
            let fg_color = Color32::from_rgba_unmultiplied(
                (cfg.colors.text_color[0] * 255.0) as u8,
                (cfg.colors.text_color[1] * 255.0) as u8,
                (cfg.colors.text_color[2] * 255.0) as u8,
                (cfg.colors.text_color[3] * 255.0) as u8,
            );

            // Painted rather than laid out: a label in a strip this short gets
            // wrapped or clipped to a sliver, and the preview is only useful
            // if the line reads as one line.
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::hover());
            ui.painter()
                .rect_filled(rect, Rounding::same(6.0), bg_color);

            let spacing_str = " ".repeat(cfg.phrase_spacing as usize);
            let display_text = format!("{}{}{}", cfg.text, spacing_str, cfg.text);
            let mut text_rt = RichText::new(display_text)
                .size(cfg.font.size.clamp(12.0, 18.0))
                .color(fg_color);
            if cfg.font.italic {
                text_rt = text_rt.italics();
            }
            let galley = egui::WidgetText::from(text_rt).into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                egui::TextStyle::Body,
            );
            let pos = egui::pos2(rect.left() + 12.0, rect.center().y - galley.size().y * 0.5);
            ui.painter()
                .with_clip_rect(rect.shrink2(Vec2::new(8.0, 0.0)))
                .galley(pos, galley, fg_color);
        });
    }

    fn sec_marquee_message(
        ui: &mut egui::Ui,
        temp_text: &mut String,
        cfg: &mut AppConfig,
        changed: &mut bool,
    ) {
        Self::section_title(ui, "Marquee text");

        Self::row_stacked(
            ui,
            "Message",
            Some("Unicode, Devanagari/Hindi, CJK and emoji are supported."),
            |ui| {
                if ui
                    .add(
                        controls::area(temp_text)
                            .desired_rows(4)
                            .desired_width(f32::INFINITY),
                    )
                    .changed()
                {
                    cfg.text = temp_text.clone();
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
        ui.horizontal(|ui| {
            if controls::button(ui, "Hydration Reminder").clicked() {
                *temp_text =
                    "💧 REMINDER: Drink water & stay hydrated! • Take a 5-min break 🌿".to_string();
                cfg.text = temp_text.clone();
                *changed = true;
            }
            if controls::button(ui, "Focus Mode").clicked() {
                *temp_text = "🚀 STAY FOCUSED • Deep Work Active • Finish Tasks 🏆".to_string();
                cfg.text = temp_text.clone();
                *changed = true;
            }
            if controls::button(ui, "Hindi / CJK Sample").clicked() {
                *temp_text = "हरि प\u{941}र\u{941}ष जगद\u{94d}बन\u{94d}ध\u{941} महाउद\u{94d}धरण • 欢迎光临 • 双手合十 🌸"
                    .to_string();
                cfg.text = temp_text.clone();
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

    fn sec_notch_marquee(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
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

    fn sec_edge_edges(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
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
        Self::row_stacked(ui, "Strip Thickness", None, |ui| {
            if ui
                .add(controls::Slider::new(&mut cfg.thickness, 16..=100).suffix(" px"))
                .changed()
            {
                *changed = true;
            }
        });
    }

    fn sec_edge_margins(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Clearance margins");
        ui.label(
            RichText::new("Padding to avoid overlapping window controls or the taskbar.")
                .size(theme::SIZE_HELP)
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

    fn sec_edge_type(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Typography");

        Self::row_inline(ui, "Font Family", |ui| {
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

    fn sec_edge_color(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Color");

        Self::row_inline(ui, "Text Color", |ui| {
            if color_picker::color_picker_button(ui, "edge_text_color", &mut cfg.colors.text_color)
                .changed()
            {
                *changed = true;
            }
        });

        Self::row_inline(ui, "Background Color", |ui| {
            if color_picker::color_picker_button(ui, "edge_bg_color", &mut cfg.colors.bg_color)
                .changed()
            {
                *changed = true;
            }
        });
    }

    fn sec_edge_motion(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Motion");

        Self::row_stacked(ui, "Scroll Speed", None, |ui| {
            if ui
                .add(controls::Slider::new(&mut cfg.animation.speed, 5.0..=500.0).suffix(" px/s"))
                .changed()
            {
                *changed = true;
            }
        });

        Self::row_inline(ui, "Reverse Direction", |ui| {
            if ui.toggle(&mut cfg.animation.reverse, "").changed() {
                *changed = true;
            }
        });
    }

    fn sec_edge_window(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Overlay behavior");

        Self::row_inline(ui, "Always On Top", |ui| {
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

    fn sec_flash_preview(ui: &mut egui::Ui) {
        if ui
            .button(RichText::new("Preview a flash now").strong())
            .on_hover_text("Plays one flash straight away")
            .clicked()
        {
            crate::flash::request_preview();
        }
        ui.add_space(16.0);
    }

    fn sec_flash_schedule(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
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

    fn sec_flash_content(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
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

    fn sec_flash_type(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Type");

        Self::row_inline(ui, "Font Family", |ui| {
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
                            controls::Btn::new("Add color"),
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

    fn sec_flash_backdrop(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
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

        if cfg.flash.bg_kind.samples_desktop() {
            ui.label(
                RichText::new(
                    "While Frosted or Blur is on, the flash is kept out of screenshots and \
                     screen sharing — that is what stops the blur from sampling itself and \
                     smearing. Switch to any other style to be captured again.",
                )
                .size(theme::SIZE_HELP)
                .color(theme::text_secondary()),
            );
        }
    }

    fn sec_flash_anim(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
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

    fn sec_flash_behavior(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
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

        Self::row_inline(ui, "Always On Top", |ui| {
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

    fn sec_notch_basics(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        if ui
            .toggle(&mut cfg.notch.always_on_top, "Keep above other windows")
            .changed()
        {
            *changed = true;
        }

        ui.add_space(8.0);
        Self::row_inline(ui, "Default Collapsed Face", |ui| {
            let current = cfg.notch.default_collapsed;
            controls::combo("default_collapsed_face")
                .selected_text(current.label())
                .show_ui(ui, |ui| {
                    for mode in crate::config::CollapsedMode::ALL {
                        if controls::pick(ui, &mut cfg.notch.default_collapsed, mode, mode.label())
                            .clicked()
                        {
                            *changed = true;
                        }
                    }
                });
        });
        ui.add_space(2.0);
        ui.label(
            RichText::new(
                "When you move your cursor away and the notch collapses, it returns to this face.",
            )
            .size(theme::SIZE_HELP)
            .color(theme::text_secondary()),
        );
    }

    fn sec_notif_general(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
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
            .size(theme::SIZE_HELP)
            .color(theme::text_secondary()),
        );
    }

    /// Windows Notification Center: every app's toasts, through Windows' own
    /// listener. Only the Microsoft Store build has the package identity the
    /// API needs, so the portable build explains that instead of offering a
    /// button that cannot work.
    fn sec_notif_windows(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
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
            .size(theme::SIZE_HELP)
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
            .size(theme::SIZE_HELP)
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

    fn sec_notif_apps(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Allowed apps");
        ui.label(
            RichText::new(
                "Only these apps can open the notch. Leave the list empty to let every app \
                 through.",
            )
            .size(theme::SIZE_HELP)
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
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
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
                        .size(theme::SIZE_HELP)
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
    fn app_chip(ui: &mut egui::Ui, name: &str, color: [f32; 4]) -> bool {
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

    fn sec_notif_colors(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "App colours");
        ui.label(
            RichText::new("The badge and glowing border each app's alerts wear.")
                .size(theme::SIZE_HELP)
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

    fn sec_notif_alerts(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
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
            .size(theme::SIZE_HELP)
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

    fn sec_notif_integration(ui: &mut egui::Ui, cfg: &mut AppConfig, _changed: &mut bool) {
        Self::section_title(ui, "Send your own");
        ui.label(
            RichText::new(
                "Scripts, build tools and AI agents can raise an alert by posting JSON to Venu's \
                 local address. It only listens on this PC.",
            )
            .size(theme::SIZE_HELP)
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
            if controls::button(ui, "Send a test notification").clicked() {
                crate::notch::notify::global_store().write().push(
                    "Venu",
                    "This is a test",
                    "Alerts from your allowed apps will look like this.",
                    crate::notch::notify::NotificationLevel::Info,
                    cfg.notch.notifications.toast_duration_secs,
                    &[],
                );
            }
            if ui
                .add(controls::Btn::new("Clear all notifications").danger())
                .clicked()
            {
                crate::notch::notify::global_store().write().clear_all();
            }
        });
    }

    fn sec_notch_size(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Size");

        let n = &mut cfg.notch;
        let collapsed = "The resting pill. Padding is the room round what it shows: V \
                         above and below, H to the sides. The pill grows taller if \
                         its content needs it.";
        Self::row_stacked(ui, "Collapsed", Some(collapsed), |ui| {
            *changed |= Self::slider_line(
                ui,
                "Width",
                controls::Slider::new(&mut n.collapsed_width, 60..=900).suffix(" px"),
            );
            *changed |= Self::slider_line(
                ui,
                "Height",
                controls::Slider::new(&mut n.collapsed_height, 18..=120).suffix(" px"),
            );
            *changed |= Self::slider_line(
                ui,
                "Padding (V)",
                controls::Slider::new(&mut n.pill_padding_y, 0..=NotchConfig::MAX_PILL_PADDING)
                    .suffix(" px"),
            );
            *changed |= Self::slider_line(
                ui,
                "Padding (H)",
                controls::Slider::new(&mut n.pill_padding_x, 0..=NotchConfig::MAX_PILL_PADDING_X)
                    .suffix(" px"),
            );
        });

        Self::row_stacked(ui, "Expanded", Some("The panel it opens into."), |ui| {
            *changed |= Self::slider_line(
                ui,
                "Width",
                controls::Slider::new(&mut n.expanded_width, 320..=2200).suffix(" px"),
            );
            *changed |= Self::slider_line(
                ui,
                "Height",
                controls::Slider::new(&mut n.expanded_height, 120..=900).suffix(" px"),
            );
        });
    }

    fn sec_notch_place(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Placement");

        Self::row_inline(ui, "Monitor", |ui| {
            let monitors = crate::notch::window::monitor_rects();
            let current = cfg
                .notch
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

            controls::combo("notch_monitor_combo")
                .selected_text(label)
                .show_ui(ui, |ui| {
                    for (i, m) in monitors.iter().enumerate() {
                        let text = format!(
                            "Display {} — {}x{}",
                            i + 1,
                            m.right - m.left,
                            m.bottom - m.top
                        );
                        if controls::pick(ui, &mut cfg.notch.monitor_index, i, text).clicked() {
                            *changed = true;
                        }
                    }
                });
        });

        Self::row_select(ui, "Align", None, |ui| {
            let options = [
                (NotchAlign::Left, "Left"),
                (NotchAlign::Center, "Center"),
                (NotchAlign::Right, "Right"),
            ];
            if let Some(align) = controls::choice(ui, "notch_align", cfg.notch.align, &options) {
                cfg.notch.align = align;
                *changed = true;
            }
        });

        Self::row_stacked(
            ui,
            "Offset",
            Some("Y of 0 fuses the notch to the bezel; anything higher lets it float."),
            |ui| {
                *changed |= Self::slider_line(
                    ui,
                    "Sideways",
                    controls::Slider::new(&mut cfg.notch.offset_x, -2000..=2000).suffix(" px"),
                );
                *changed |= Self::slider_line(
                    ui,
                    "Down",
                    controls::Slider::new(&mut cfg.notch.offset_y, 0..=1200).suffix(" px"),
                );
            },
        );
    }

    fn sec_notch_look(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::row_select(
            ui,
            "Finish",
            Some("A solid panel, or glass that lets the desktop through."),
            |ui| {
                if let Some(theme) = controls::choice(
                    ui,
                    "notch_theme",
                    cfg.notch.theme,
                    &NotchTheme::ALL.map(|t| (t, t.label())),
                ) {
                    cfg.notch.theme = theme;
                    // The panel colour is the one theme value the user can
                    // also set by hand, so switching theme resets it to that
                    // theme's own surface rather than leaving a dark slab
                    // wearing light type.
                    cfg.notch.surface = theme.default_surface();
                    *changed = true;
                }
            },
        );

        Self::color_row(ui, "Accent", &mut cfg.notch.accent, changed);
        Self::color_row(ui, "Panel", &mut cfg.notch.surface, changed);

        Self::row_inline(ui, "Font", |ui| {
            let fonts = [
                "Geist",
                "Geist Mono",
                "Plus Jakarta Sans",
                "Segoe UI",
                "Consolas",
                "Arial",
                "Microsoft YaHei",
            ];
            controls::combo("notch_font_combo")
                .selected_text(cfg.notch.font_family.as_str())
                .show_ui(ui, |ui| {
                    for f in fonts {
                        if controls::pick(ui, &mut cfg.notch.font_family, f.to_string(), f)
                            .clicked()
                        {
                            *changed = true;
                        }
                    }
                });
        });

        if ui
            .toggle(&mut cfg.notch.clock_24h, "24-hour clock")
            .changed()
        {
            *changed = true;
        }
        ui.add_space(14.0);

        Self::row_stacked(
            ui,
            "Collapse delay",
            Some("Grace period after the cursor leaves, so brushing past does not slam it shut."),
            |ui| {
                if ui
                    .add(
                        controls::Slider::new(&mut cfg.notch.collapse_delay_ms, 0..=1500)
                            .suffix(" ms"),
                    )
                    .changed()
                {
                    *changed = true;
                }
            },
        );
    }

    /// Pill / Open panel switch for a live preview, remembered per tab.
    fn preview_mode(ui: &mut egui::Ui, key: &str) -> notch_preview::Mode {
        let id = egui::Id::new(key);
        let mut open = ui.data(|d| d.get_temp::<bool>(id).unwrap_or(false));
        if let Some(index) = controls::tabs(ui, id, &["Pill", "Open panel"], open as usize) {
            open = index == 1;
        }
        ui.data_mut(|d| d.insert_temp(id, open));
        ui.add_space(8.0);
        if open {
            notch_preview::Mode::Panel
        } else {
            notch_preview::Mode::Pill
        }
    }

    /// A 0–200% strength slider over a 0.0–2.0 multiplier.
    fn strength_line(ui: &mut egui::Ui, label: &str, value: &mut f32) -> bool {
        Self::slider_line(
            ui,
            label,
            controls::Slider::new(value, 0.0..=ShapeConfig::MAX_STRENGTH)
                .step_by(0.05)
                .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                .custom_parser(|s| {
                    s.trim()
                        .trim_end_matches('%')
                        .trim()
                        .parse::<f64>()
                        .ok()
                        .map(|v| v / 100.0)
                }),
        )
    }

    /// A "None or a slide" picker for one side of the split pill.
    fn side_picker(ui: &mut egui::Ui, id: &str, value: &mut Option<SlideKind>, changed: &mut bool) {
        let text = value.map(|k| k.label()).unwrap_or("Nothing");
        controls::combo(id).selected_text(text).show_ui(ui, |ui| {
            *changed |= controls::pick(ui, value, None, "Nothing").clicked();
            for kind in SlideKind::ALL {
                *changed |= controls::pick(ui, value, Some(kind), kind.label()).clicked();
            }
        });
    }

    fn sec_notch_layout(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Live preview");
        notch_preview::show(
            ui,
            cfg,
            notch_preview::Mode::Pill,
            notch_preview::Content::Layout,
        );
        ui.add_space(18.0);

        Self::section_title(ui, "Split pill");
        let split = &mut cfg.notch.split;
        *changed |= ui
            .toggle(&mut split.enabled, "Show more than one thing on the pill")
            .changed();
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "The face the notch is resting on stays in the middle; pick a face for either \
                 side. A side that matches the middle hides itself.",
            )
            .size(theme::SIZE_HELP)
            .color(theme::text_secondary()),
        );
        ui.add_space(12.0);

        if split.enabled {
            Self::row_inline(ui, "Left", |ui| {
                Self::side_picker(ui, "split_left", &mut split.left, changed);
            });
            Self::row_inline(ui, "Right", |ui| {
                Self::side_picker(ui, "split_right", &mut split.right, changed);
            });
            *changed |= ui
                .toggle(
                    &mut split.open_hovered,
                    "Hovering a side opens onto that slide",
                )
                .changed();
            ui.add_space(6.0);

            // Opening onto a side needs its slide in the carousel; say so.
            let missing: Vec<SlideKind> = [split.left, split.right]
                .into_iter()
                .flatten()
                .filter(|k| !cfg.notch.slides.contains(k))
                .collect();
            for kind in missing {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} is not in the carousel, so hovering it opens the main face.",
                            kind.label()
                        ))
                        .size(theme::SIZE_HELP)
                        .color(theme::text_secondary()),
                    );
                    if controls::small_button(ui, "Add it").clicked() {
                        cfg.notch.slides.push(kind);
                        *changed = true;
                    }
                });
            }
            ui.add_space(12.0);
        }

        Self::divider(ui);
        Self::section_title(ui, "Satellite pods");
        let pods = &mut cfg.notch.pods;
        *changed |= ui
            .toggle(&mut pods.enabled, "Show live activities beside the notch")
            .changed();
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "Small pills bud out of the notch while something is happening and merge back \
                 into it when you open the panel. They redraw at most once a second.",
            )
            .size(theme::SIZE_HELP)
            .color(theme::text_secondary()),
        );
        ui.add_space(12.0);

        if pods.enabled {
            Self::row_inline(ui, "At most", |ui| {
                if let Some(n) =
                    controls::choice(ui, "pods_max", pods.max, &[(2u32, "Two"), (1u32, "One")])
                {
                    pods.max = n;
                    *changed = true;
                }
            });

            Self::row_stacked(
                ui,
                "Show a pod for",
                Some("In priority order: when more is live than fits, the first ones win. A pod never repeats a face already on the pill."),
                |ui| {
                    *changed |= controls::check(ui, &mut pods.agents, "Coding agents at work").changed();
                    *changed |= controls::check(ui, &mut pods.timer, "A running focus timer").changed();
                    *changed |= controls::check(ui, &mut pods.calendar, "A meeting now or coming up").changed();
                    *changed |= controls::check(ui, &mut pods.media, "Music that is playing").changed();
                },
            );

            if pods.calendar {
                Self::row_stacked(
                    ui,
                    "Meeting lead time",
                    Some("How early an upcoming event gets its pod."),
                    |ui| {
                        *changed |= ui
                            .add(
                                controls::Slider::new(&mut pods.calendar_lead_mins, 1..=60)
                                    .suffix(" min"),
                            )
                            .changed();
                    },
                );
            }

            if pods.agents {
                Self::row_stacked(
                    ui,
                    "Agents",
                    Some("Anything can report work in progress to the local webhook. Claude Code: add scripts/notch-hooks/claude-activity.ps1 as a UserPromptSubmit hook — its Stop hook already ends the pod."),
                    |ui| {
                        let port = cfg.notch.notifications.webhook_port;
                        let example = format!(
                            "curl -X POST http://127.0.0.1:{port}/activity \
                             -H \"Content-Type: application/json\" \
                             -d '{{\"app\":\"Claude\",\"state\":\"start\"}}'"
                        );
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(&example)
                                    .font(egui::FontId::monospace(12.0))
                                    .color(theme::text_secondary()),
                            );
                            if ui.add(controls::Btn::new("Copy").small().ghost()).clicked() {
                                ui.ctx().copy_text(example.clone());
                            }
                        });
                    },
                );
            }
        }
    }

    fn sec_notch_shape(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Live preview");
        let mode = Self::preview_mode(ui, "shape_preview_open");
        notch_preview::show(ui, cfg, mode, notch_preview::Content::Plain);
        ui.add_space(18.0);

        Self::section_title(ui, "Style");
        let look = &mut cfg.notch.shape;
        Self::row_select(
            ui,
            "Starting point",
            Some(if look.preset == ShapePreset::Custom {
                "Custom — your own numbers. Pick a style to start again from one."
            } else {
                "Pick a style, then fine-tune it below."
            }),
            |ui| {
                if let Some(preset) = controls::choice(
                    ui,
                    "shape_preset",
                    look.preset,
                    &ShapePreset::PICKS.map(|p| (p, p.label())),
                ) {
                    look.apply_preset(preset);
                    *changed = true;
                }
            },
        );

        // Any hand-tuning turns the preset into Custom.
        let mut tuned = false;
        Self::row_select(
            ui,
            "Corners",
            Some(match look.corners {
                CornerStyle::Round => "Smooth rounded corners.",
                CornerStyle::Squircle => "Longer, more gradual curves that ease into the edges.",
                CornerStyle::Cut => "Straight cuts across the corners. Attached to the top edge, the shoulders stay curved.",
                CornerStyle::Slant => "The sides lean in toward the bottom, at the same angle open or closed.",
            }),
            |ui| {
                if let Some(style) = controls::choice(
                    ui,
                    "corner_style",
                    look.corners,
                    &CornerStyle::ALL.map(|s| (s, s.label())),
                ) {
                    look.corners = style;
                    tuned = true;
                }
                if look.corners == CornerStyle::Cut
                    && ui.toggle(&mut look.ticks, "Tick marks").changed()
                {
                    // Tech and Tech clean differ only in the ticks.
                    match look.preset {
                        ShapePreset::Tech | ShapePreset::TechClean => {
                            look.preset = if look.ticks {
                                ShapePreset::Tech
                            } else {
                                ShapePreset::TechClean
                            };
                            *changed = true;
                        }
                        _ => tuned = true,
                    }
                }
            },
        );
        Self::row_stacked(
            ui,
            "Details",
            Some("Brackets draw the outline only round the corners. Bevel adds a second line just inside it. Tab hangs a small handle under the middle of the resting pill."),
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    tuned |= controls::check(ui, &mut look.brackets, "Brackets").changed();
                    tuned |= controls::check(ui, &mut look.bevel, "Bevel").changed();
                    tuned |= controls::check(ui, &mut look.tab, "Tab").changed();
                });
            },
        );
        Self::row_stacked(
            ui,
            "Corner size",
            Some("Bottom corners (all four when floating). The pill never rounds past half its height, so the top of the scale is fully round."),
            |ui| {
                tuned |= Self::slider_line(
                    ui,
                    "Pill",
                    controls::Slider::new(&mut look.corner_radius, 0.0..=ShapeConfig::MAX_RADIUS)
                        .step_by(1.0)
                        .suffix(" px"),
                );
                tuned |= Self::slider_line(
                    ui,
                    "Panel",
                    controls::Slider::new(&mut look.corner_radius_open, 0.0..=ShapeConfig::MAX_RADIUS)
                        .step_by(1.0)
                        .suffix(" px"),
                );
            },
        );
        Self::row_stacked(
            ui,
            "Shoulders",
            Some(if cfg.notch.offset_y > 0 {
                "The curves that melt the notch into the top edge. Yours floats (General > Position), so it has none right now."
            } else {
                "The curves that melt the notch into the top edge. 0 gives square shoulders."
            }),
            |ui| {
                tuned |= Self::slider_line(
                    ui,
                    "Pill",
                    controls::Slider::new(&mut look.shoulder, 0.0..=ShapeConfig::MAX_SHOULDER)
                        .step_by(1.0)
                        .suffix(" px"),
                );
                tuned |= Self::slider_line(
                    ui,
                    "Panel",
                    controls::Slider::new(&mut look.shoulder_open, 0.0..=ShapeConfig::MAX_SHOULDER)
                        .step_by(1.0)
                        .suffix(" px"),
                );
            },
        );
        if tuned {
            look.preset = ShapePreset::Custom;
            *changed = true;
        }

        Self::section_title(ui, "Finish");
        Self::row_stacked(
            ui,
            "Glass details",
            Some("Relative to the theme: 100% is the theme exactly as designed."),
            |ui| {
                *changed |= Self::strength_line(ui, "Outline", &mut look.outline);
                *changed |= Self::strength_line(ui, "Sheen", &mut look.sheen);
                *changed |= Self::strength_line(ui, "Shadow", &mut look.shadow);
            },
        );

        if *look != ShapeConfig::default() && controls::button(ui, "Reset to Classic").clicked() {
            *look = ShapeConfig::default();
            *changed = true;
        }
    }

    fn sec_notch_effects(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "Live preview");
        let open_id = egui::Id::new("effect_preview_open");
        let mut open = ui.data(|d| d.get_temp::<bool>(open_id).unwrap_or(false));
        if let Some(index) = controls::tabs(ui, open_id, &["Pill", "Open panel"], open as usize) {
            open = index == 1;
        }
        ui.data_mut(|d| d.insert_temp(open_id, open));
        ui.add_space(8.0);
        effect_preview::show(
            ui,
            &cfg.notch.border_effect,
            open,
            cfg.notch.accent,
            &cfg.notch.shape,
        );
        ui.add_space(18.0);

        Self::section_title(ui, "Border effects");

        let fx = &mut cfg.notch.border_effect;
        Self::row_inline(ui, "Effect", |ui| {
            controls::combo("notch_border_effect")
                .selected_text(fx.effect.label())
                .show_ui(ui, |ui| {
                    for effect in BorderEffect::ALL {
                        if controls::pick(ui, &mut fx.effect, effect, effect.label()).clicked() {
                            *changed = true;
                        }
                    }
                });
            if fx.effect != BorderEffect::Off && controls::button(ui, "Preview").clicked() {
                fx.preview = fx.preview.wrapping_add(1);
                *changed = true;
            }
        });

        if fx.effect != BorderEffect::Off {
            Self::row_select(
                ui,
                "Plays on",
                Some("Keep the open panel calm, or let the resting pill do the showing off."),
                |ui| {
                    if let Some(scope) = controls::choice(
                        ui,
                        "effect_scope",
                        fx.scope,
                        &EffectScope::ALL.map(|s| (s, s.label())),
                    ) {
                        fx.scope = scope;
                        *changed = true;
                    }
                },
            );
        }

        if fx.effect != BorderEffect::Off {
            Self::row_select(
                ui,
                "Plays",
                Some(if fx.continuous {
                    "Loops without a break, drawn at 30 frames a second to keep it light."
                } else {
                    "Once per interval. The notch does no drawing at all in between."
                }),
                |ui| {
                    if let Some(continuous) = controls::choice(
                        ui,
                        "effect_continuous",
                        fx.continuous,
                        &[(false, "On an interval"), (true, "Continuously")],
                    ) {
                        fx.continuous = continuous;
                        *changed = true;
                    }
                },
            );
        }

        if fx.effect != BorderEffect::Off && !fx.continuous {
            Self::row_stacked(
                ui,
                "Play every",
                Some("Seconds from the end of one run to the start of the next."),
                |ui| {
                    if ui
                        .add(
                            controls::Slider::new(
                                &mut fx.interval_secs,
                                BorderEffectConfig::MIN_INTERVAL_SECS
                                    ..=BorderEffectConfig::MAX_INTERVAL_SECS,
                            )
                            .logarithmic(true)
                            .suffix(" s"),
                        )
                        .changed()
                    {
                        *changed = true;
                    }
                },
            );
        }

        if fx.effect != BorderEffect::Off {
            let (label, help) = if fx.continuous {
                ("Loop length", "Seconds per lap. Longer is calmer.")
            } else {
                ("Duration", "How long one run lasts.")
            };
            Self::row_stacked(ui, label, Some(help), |ui| {
                if ui
                    .add(
                        controls::Slider::new(&mut fx.duration_secs, 0.8..=8.0)
                            .step_by(0.1)
                            .suffix(" s"),
                    )
                    .changed()
                {
                    *changed = true;
                }
            });
            if fx.effect.uses_color() {
                Self::color_row(ui, "Effect colour", &mut fx.color, changed);
            }
        }
    }

    fn sec_status_now(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "The one line");
        ui.label(
            RichText::new(
                "One line for what you are actually doing. Not a notes app, not a backlog — \
                 click the line inside the open notch to change it without coming here.",
            )
            .size(theme::SIZE_HELP)
            .color(theme::text_secondary()),
        );
        ui.add_space(14.0);

        Self::row_stacked(ui, "Heading", Some("Small label above the line."), |ui| {
            if ui
                .add(
                    controls::field(&mut cfg.status.heading)
                        .desired_width(f32::INFINITY)
                        .hint_text(RichText::new("TODAY").color(theme::text_tertiary())),
                )
                .changed()
            {
                *changed = true;
            }
        });

        Self::row_stacked(ui, "Focus", None, |ui| {
            if ui
                .add(
                    controls::area(&mut cfg.status.focus)
                        .desired_width(f32::INFINITY)
                        .desired_rows(2)
                        .hint_text(
                            RichText::new("What are you working on?").color(theme::text_tertiary()),
                        ),
                )
                .changed()
            {
                *changed = true;
            }
        });
    }

    fn sec_status_deck(ui: &mut egui::Ui, cfg: &mut AppConfig, changed: &mut bool) {
        Self::section_title(ui, "On deck");
        ui.label(
            RichText::new("The short list beside it. Keep it to today.")
                .size(theme::SIZE_HELP)
                .color(theme::text_secondary()),
        );
        ui.add_space(10.0);

        let mut remove: Option<usize> = None;
        for (i, item) in cfg.status.items.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                if controls::check(ui, &mut item.done, "").changed() {
                    *changed = true;
                }
                // Right-to-left so the button claims its own width first and
                // the field takes exactly what is left. Subtracting a guessed
                // button width instead is what pushed it off the panel.
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(controls::Btn::new("Remove").small().danger())
                        .clicked()
                    {
                        remove = Some(i);
                    }
                    if ui
                        .add(
                            controls::field(&mut item.text)
                                .desired_width(ui.available_width())
                                .hint_text(
                                    RichText::new("Something else today")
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
            cfg.status.items.remove(i);
            *changed = true;
        }

        ui.add_space(6.0);
        // Past about six the list stops fitting the panel and starts spilling
        // into a "+N more" line, which is a worse read than a shorter list.
        if ui
            .add_enabled(cfg.status.items.len() < 8, controls::Btn::new("Add item"))
            .clicked()
        {
            cfg.status.items.push(StatusItem::new(""));
            *changed = true;
        }
    }

    fn sec_wallpaper(
        ui: &mut egui::Ui,
        cache: &mut wallpaper::PreviewCache,
        cfg: &mut AppConfig,
        changed: &mut bool,
    ) {
        let panel_w = if cfg.wallpaper.panel_width > 0 {
            cfg.wallpaper.panel_width
        } else {
            cfg.notch.expanded_width
        } as f32;
        let panel_h = if cfg.wallpaper.panel_height > 0 {
            cfg.wallpaper.panel_height
        } else {
            cfg.notch.expanded_height
        } as f32;

        Self::row_stacked(
            ui,
            "Image",
            Some(
                "PNG, JPG, BMP, GIF or WebP. Drag the preview to choose which part the open \
                 notch shows.",
            ),
            |ui| {
                let wp = &mut cfg.wallpaper;
                let has_image = wp.has_image();
                ui.horizontal(|ui| {
                    let label = if has_image {
                        "Change image..."
                    } else {
                        "Browse for an image..."
                    };
                    let browse = controls::Btn::new(label).primary();
                    if ui.add(browse).clicked() {
                        if let Some(picked) = filedlg::pick_image(&wp.path, "Choose a wallpaper") {
                            wp.path = picked;
                            // A new picture invalidates the old framing.
                            wp.focus_x = 0.5;
                            wp.focus_y = 0.5;
                            wp.zoom = 1.0;
                            *changed = true;
                        }
                    }
                    if has_image {
                        if ui
                            .add(controls::Btn::new("Remove").small().danger())
                            .clicked()
                        {
                            wp.path.clear();
                            *changed = true;
                        }
                        let name = std::path::Path::new(&wp.path)
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| wp.path.clone());
                        ui.add_space(4.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(name)
                                    .font(egui::FontId::monospace(12.0))
                                    .color(theme::text_tertiary()),
                            )
                            .truncate(),
                        )
                        .on_hover_text(wp.path.as_str());
                    }
                });

                ui.add_space(12.0);
                if wallpaper::preview(
                    ui,
                    cache,
                    wp,
                    panel_w / panel_h.max(1.0),
                    "No image yet. Browse for one to see it framed here.",
                ) {
                    *changed = true;
                }

                if has_image {
                    ui.add_space(10.0);
                    *changed |= Self::slider_line(
                        ui,
                        "Zoom",
                        controls::Slider::new(&mut wp.zoom, 1.0..=4.0)
                            .fixed_decimals(2)
                            .suffix("x"),
                    );
                    ui.horizontal(|ui| {
                        ui.add_space(SLIDER_LABEL_WIDTH);
                        if controls::small_button(ui, "Reset framing").clicked() {
                            wp.focus_x = 0.5;
                            wp.focus_y = 0.5;
                            wp.zoom = 1.0;
                            *changed = true;
                        }
                    });
                }
            },
        );

        Self::row_stacked(
            ui,
            "Panel size",
            Some("How big the notch opens on this slide. \"auto\" follows the panel default."),
            |ui| {
                Self::size_pair(
                    ui,
                    &mut cfg.wallpaper.panel_width,
                    &mut cfg.wallpaper.panel_height,
                    2200,
                    900,
                    changed,
                );
            },
        );

        Self::row_stacked(
            ui,
            "Caption",
            Some("Drawn over the photo, in the open panel and in the collapsed pill."),
            |ui| {
                if ui
                    .add(
                        controls::field(&mut cfg.wallpaper.caption)
                            .desired_width(f32::INFINITY)
                            .hint_text(
                                RichText::new("Why this is on your screen")
                                    .color(theme::text_tertiary()),
                            ),
                    )
                    .changed()
                {
                    *changed = true;
                }
            },
        );
    }

    /// A width/height pair of override fields, with the "auto" formatting and
    /// the inherit button they always come with.
    fn size_pair(
        ui: &mut egui::Ui,
        width: &mut u32,
        height: &mut u32,
        max_w: u32,
        max_h: u32,
        changed: &mut bool,
    ) {
        *changed |= Self::slider_line(
            ui,
            "Width",
            controls::Slider::new(width, 0..=max_w).custom_formatter(|v, _| Self::size_text(v)),
        );
        *changed |= Self::slider_line(
            ui,
            "Height",
            controls::Slider::new(height, 0..=max_h).custom_formatter(|v, _| Self::size_text(v)),
        );
        ui.horizontal(|ui| {
            ui.add_space(SLIDER_LABEL_WIDTH);
            if controls::small_button(ui, "Match notch").clicked() {
                *width = 0;
                *height = 0;
                *changed = true;
            }
        });
    }

    fn color_row(ui: &mut egui::Ui, label: &str, value: &mut [f32; 4], changed: &mut bool) {
        Self::row_inline(ui, label, |ui| {
            if color_picker::color_picker_button(ui, label, value).changed() {
                *changed = true;
            }
        });
    }

    fn size_text(value: f64) -> String {
        if value <= 0.0 {
            "auto".to_string()
        } else {
            format!("{}", value.round() as i64)
        }
    }
}

/// What a click on the title bar's buttons asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TitleAction {
    None,
    ResetControls,
    ClickThroughOff,
    Hide,
    Minimize,
    /// The pin was toggled; the new state is already in the config.
    Pin,
}

impl eframe::App for SettingsApp {
    /// The window is transparent so the blur behind it shows; every pixel of
    /// colour comes from the panels' translucent fills.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if SETTINGS_HWND.load(std::sync::atomic::Ordering::Relaxed) == 0 {
            unsafe {
                let _ = find_settings_hwnd();
            }
        }
        // The blur is asked for once, as soon as there is a window to blur.
        if self.blurred.is_none() {
            if let Some(hwnd) = unsafe { find_settings_hwnd() } {
                self.blurred = Some(glass::apply(hwnd));
            }
        }

        if ctx.input(|i| i.viewport().close_requested()) {
            // Closing puts Venu back in the tray rather than ending it.
            crate::startup_log::record_event("settings_gui_close_request_processed");
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            self.on_screen = false;
        }

        if crate::tray::SHOW_REQUESTED.swap(false, std::sync::atomic::Ordering::SeqCst) {
            crate::startup_log::record_event("settings_gui_restore_request_processed");
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            self.on_screen = true;
            ctx.request_repaint();
        }

        let mut config_changed = false;
        let mut cfg_guard = self.config.write();

        // -- palette -----------------------------------------------------
        let palette = theme::Palette::glass(
            cfg_guard.settings_window.glass,
            self.blurred.unwrap_or(true),
            cfg_guard.settings_window.accent,
        );
        theme::set(palette);
        if self.palette != Some(palette) {
            theme::apply_style(ctx, palette);
            self.palette = Some(palette);
        }

        // -- keyboard ----------------------------------------------------
        let search_id = egui::Id::new("settings_search");
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
            ctx.memory_mut(|m| m.request_focus(search_id));
        }
        if !self.query.is_empty() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.query.clear();
            ctx.memory_mut(|m| m.surrender_focus(search_id));
        }

        // -- transition --------------------------------------------------
        let dt = ctx.input(|i| i.stable_dt).clamp(0.0, 0.1);
        if self.slide < 1.0 {
            self.slide = (self.slide + dt / 0.22).min(1.0);
            ctx.request_repaint();
        }
        let travel = ease_out(self.slide);
        // A feature switched off while its page is open leaves the rail;
        // Settings, where it can be switched back on, takes its place.
        if !PAGES[self.active].feature.enabled(&cfg_guard) {
            self.active = SETTINGS_PAGE;
            self.jump = None;
        }
        let before = self.active;

        egui::SidePanel::left("nav")
            .exact_width(SIDEBAR_WIDTH)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::none().fill(theme::sidebar()).inner_margin(Margin {
                left: 12.0,
                right: 12.0,
                top: 12.0,
                bottom: 10.0,
            }))
            .show(ctx, |ui| {
                Self::draw_brand(ui, self.logo.as_ref());
                ui.add_space(10.0);
                Self::draw_search(ui, &mut self.query, search_id);
                ui.add_space(14.0);

                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        ui.label(
                            RichText::new(concat!("Venu ", env!("CARGO_PKG_VERSION")))
                                .font(egui::FontId::monospace(10.0))
                                .color(theme::text_tertiary()),
                        );
                    });
                    // Bottom-up, so this sits just above the version.
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        ui.label(
                            RichText::new("Jai Shree Krishna \u{1F64F}")
                                .size(theme::SIZE_HELP)
                                .italics()
                                .color(theme::text_secondary()),
                        );
                    });
                    ui.add_space(6.0);
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        // The rail scrolls like the page beside it does, so
                        // a long list of results is never out of reach.
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                if self.query.trim().is_empty() {
                                    if let Some(page) = Self::draw_nav(
                                        ui,
                                        self.active,
                                        &cfg_guard,
                                        &mut self.notch_open,
                                    ) {
                                        self.active = page;
                                    }
                                } else if let Some((page, section)) =
                                    Self::draw_results(ui, &self.query, &cfg_guard)
                                {
                                    self.active = page;
                                    if page < NOTCH_PAGES {
                                        self.notch_open = true;
                                    }
                                    self.jump = Some((section, ctx.input(|i| i.time)));
                                    self.scroll_to = Some(section);
                                    self.query.clear();
                                }
                                // Settings comes after the features, set
                                // apart from them by a line.
                                ui.add_space(4.0);
                                let (line, _) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), 1.0),
                                    Sense::hover(),
                                );
                                ui.painter().hline(
                                    line.x_range().shrink(8.0),
                                    line.center().y,
                                    Stroke::new(1.0, theme::divider()),
                                );
                                ui.add_space(4.0);
                                if Self::draw_settings_row(ui, self.active) {
                                    self.active = SETTINGS_PAGE;
                                    self.query.clear();
                                }
                            });
                    });
                });
            });

        // The preview strip only means anything on the edge-marquee pages, so
        // it is only there for them — and it grows and shrinks rather than
        // appearing, which keeps the content above it from jumping.
        let wants_preview = PAGES[self.active].feature == Feature::Banner;
        let strip =
            ctx.animate_bool_with_time(egui::Id::new("preview_strip"), wants_preview, 0.18) * 52.0;
        if strip > 0.5 {
            egui::TopBottomPanel::bottom("preview")
                .exact_height(strip)
                .show_separator_line(false)
                .frame(
                    Frame::none()
                        .fill(theme::bg())
                        .inner_margin(Margin::symmetric(28.0, 8.0)),
                )
                .show(ctx, |ui| {
                    ui.set_clip_rect(ui.max_rect());
                    let rect = ui.max_rect();
                    ui.painter().hline(
                        rect.x_range(),
                        rect.top() - 8.0,
                        Stroke::new(1.0, theme::divider()),
                    );
                    ui.add_space(4.0);
                    Self::draw_preview_bar(ui, &cfg_guard);
                });
        }

        egui::CentralPanel::default()
            .frame(Frame::none().fill(theme::bg()).inner_margin(Margin {
                left: 28.0,
                right: 12.0,
                top: 8.0,
                bottom: 0.0,
            }))
            .show(ctx, |ui| {
                let page = &PAGES[self.active];

                let mut pinned = cfg_guard.settings_window.pinned;
                let click_through = cfg_guard.notch.click_through;
                match Self::draw_title_bar(ui, page, &mut pinned, click_through) {
                    TitleAction::None => {}
                    TitleAction::ResetControls => {
                        cfg_guard.notch.input.reset_behaviour();
                        cfg_guard.notch.click_through = false;
                        cfg_guard.notch.enabled = true;
                        config_changed = true;
                    }
                    TitleAction::ClickThroughOff => {
                        cfg_guard.notch.click_through = false;
                        config_changed = true;
                    }
                    TitleAction::Hide => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                        self.on_screen = false;
                    }
                    TitleAction::Minimize => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                    }
                    TitleAction::Pin => {
                        cfg_guard.settings_window.pinned = pinned;
                        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if pinned {
                            egui::WindowLevel::AlwaysOnTop
                        } else {
                            egui::WindowLevel::Normal
                        }));
                        config_changed = true;
                    }
                }

                if let Some(blurb) = page.blurb {
                    ui.label(
                        RichText::new(blurb)
                            .size(12.0)
                            .color(theme::text_secondary()),
                    );
                }
                ui.add_space(6.0);

                // Content rises in by moving its own margin. Doing it this
                // way rather than by translating a layer keeps every widget's
                // interaction rect where it is painted.
                let rise = 1.0 - travel;
                let now = ctx.input(|i| i.time);
                let glow_for = |index: usize| -> f32 {
                    match self.jump {
                        Some((s, at)) if s == index => {
                            let t = ((now - at) / 1.4) as f32;
                            if t < 1.0 {
                                ctx.request_repaint();
                                1.0 - t * t
                            } else {
                                0.0
                            }
                        }
                        _ => 0.0,
                    }
                };
                let glows: Vec<f32> = (0..page.sections.len()).map(glow_for).collect();
                let scroll_to = self.scroll_to.take();

                // Tabs over a long page: one part of it shown at a time.
                // Finding a section by search opens the part it is in.
                let tab_id = egui::Id::new(("tab", self.active));
                let mut tab: usize = ctx.data(|d| d.get_temp(tab_id)).unwrap_or(0);
                if let Some(section) = scroll_to {
                    tab = page.part_of(section);
                }
                if !page.tabs.is_empty() {
                    let labels: Vec<&str> = page.tabs.iter().map(|(label, _)| *label).collect();
                    if let Some(index) = controls::tabs(ui, tab_id, &labels, tab) {
                        tab = index;
                    }
                    ctx.data_mut(|d| d.insert_temp(tab_id, tab));
                }
                let part = page.part(tab);
                // A widget's settings live inside its row: finding one by
                // search opens that row and brings it into view.
                if let Some(kind) = scroll_to.and_then(|s| page.sections.get(s)?.widget) {
                    widget_list::open(ctx, kind, true);
                }
                let drawn = page.sections[part.clone()]
                    .iter()
                    .filter(|s| s.widget.is_none())
                    .count();
                Frame::none()
                    .inner_margin(Margin {
                        left: 16.0,
                        right: 16.0,
                        top: 12.0 + rise * 14.0,
                        bottom: 0.0,
                    })
                    .outer_margin(Margin {
                        left: -16.0,
                        right: 0.0,
                        top: 0.0,
                        bottom: 0.0,
                    })
                    .show(ui, |ui| {
                        // Both ways: a narrow window scrolls sideways rather
                        // than cutting off the right-hand controls.
                        egui::ScrollArea::both()
                            .id_salt(("page", self.active, tab))
                            // Without this the content column shrinks to its
                            // widest widget, so right-aligned controls drift.
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.multiply_opacity(travel);
                                // Room for the scroll bar, so it never sits
                                // on top of a right-aligned control; and a
                                // floor, below which the page scrolls.
                                let width = (ui.available_width() - 26.0).max(PAGE_MIN_WIDTH);
                                ui.set_min_width(width);
                                ui.set_max_width(width);

                                let mut cx = PageCtx {
                                    cfg: &mut cfg_guard,
                                    changed: &mut config_changed,
                                    temp_text: &mut self.temp_text,
                                    preview: &mut self.preview,
                                    native_notification_action: &mut self
                                        .native_notification_action,
                                    recording_hotkey: &mut self.recording_hotkey,
                                };
                                // Even room on all four sides, so nothing
                                // runs up against the edges of the page.
                                Frame::none().inner_margin(Margin::same(PAGE_PADDING)).show(
                                    ui,
                                    |ui| {
                                        ui.set_width(width - 2.0 * PAGE_PADDING);
                                        let mut first = true;
                                        for index in part.clone() {
                                            let section = &page.sections[index];
                                            if section.widget.is_some() {
                                                continue;
                                            }
                                            if !first {
                                                ui.add_space(20.0);
                                            }
                                            first = false;
                                            // A part of one section needs no
                                            // heading: the tab or the page
                                            // title already says it.
                                            if drawn < 2 {
                                                if scroll_to == Some(index) {
                                                    let top = Rect::from_min_size(
                                                        ui.cursor().min,
                                                        Vec2::ZERO,
                                                    );
                                                    ui.scroll_to_rect(top, Some(Align::TOP));
                                                }
                                                Self::draw_section(ui, section, &mut cx);
                                                continue;
                                            }
                                            let open_id =
                                                egui::Id::new(("section_open", self.active, index));
                                            let mut open = ctx
                                                .data(|d| d.get_temp::<bool>(open_id))
                                                .unwrap_or(true);
                                            if scroll_to == Some(index) {
                                                open = true;
                                            }
                                            let t = ctx.animate_bool_with_time(
                                                open_id.with("t"),
                                                open,
                                                0.22,
                                            );
                                            // Eased both ways: quick to start,
                                            // soft to land.
                                            let reveal = t * t * (3.0 - 2.0 * t);
                                            let heading = Self::section_heading(
                                                ui,
                                                section.title,
                                                glows[index],
                                                reveal,
                                            );
                                            if heading.clicked() {
                                                open = !open;
                                            }
                                            ctx.data_mut(|d| d.insert_temp(open_id, open));
                                            if scroll_to == Some(index) {
                                                ui.scroll_to_rect(heading.rect, Some(Align::TOP));
                                            }
                                            Self::fold(ui, open_id, reveal, |ui| {
                                                ui.add_space(12.0);
                                                Self::draw_section(ui, section, &mut cx);
                                            });
                                        }
                                    },
                                );
                            });
                    });
            });

        if self.active != before {
            self.slide = 0.0;
        }

        // A hairline round the whole window and down the rail's edge. Glass
        // over glass has no edge of its own, and without these the window
        // dissolves into whatever is behind it.
        let frame = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("window_frame"),
        ));
        let screen = ctx.screen_rect();
        frame.vline(
            screen.left() + SIDEBAR_WIDTH,
            screen.y_range(),
            Stroke::new(1.0, theme::divider()),
        );
        frame.rect_stroke(
            screen.shrink(0.5),
            Rounding::same(WINDOW_ROUNDING),
            Stroke::new(1.0, theme::outline()),
        );

        Self::resize_grips(ctx);

        if config_changed {
            cfg_guard.save();
        }
        drop(cfg_guard);

        if let Some(action) = self.native_notification_action.take() {
            match action {
                NativeNotificationAction::Connect => {
                    crate::native_notifications::request_access_on_ui_thread(
                        std::sync::Arc::clone(&self.config),
                    );
                }
                NativeNotificationAction::Disconnect => {
                    crate::native_notifications::set_enabled(false);
                }
            }
        }
        let duration = self.config.read().notch.notifications.toast_duration_secs;
        crate::native_notifications::set_toast_duration(duration);

        // Nothing on this window animates on a clock of its own: egui asks for
        // its own frames while a transition is running, and the tray wakes the
        // context directly when it wants the window back. What is left is the
        // config the notch shares with it — an inline focus edit or the
        // click-through chord can change it from the other thread — so while
        // the window is on screen it re-reads that a few times a second, and
        // while it is in the tray it does not run at all.
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        let page = &PAGES[self.active];
        if self.on_screen && !minimized && page.title == "Widgets" {
            crate::stats::request_sampling();
        }
        if self.on_screen && !minimized {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        } else if SETTINGS_HWND.load(std::sync::atomic::Ordering::Relaxed) == 0 {
            // The window handle is found by walking this process's windows,
            // which only works once one exists. Keep looking, slowly, until it
            // does — the tray needs it to restore the window.
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
    }
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(
        f(a.r(), b.r()),
        f(a.g(), b.g()),
        f(a.b(), b.b()),
        f(a.a(), b.a()),
    )
}

/// Small line glyphs for the window's own controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Glyph {
    Search,
    Close,
    Minimize,
    Pin,
}

fn paint_glyph(painter: &egui::Painter, glyph: Glyph, center: egui::Pos2, color: Color32) {
    let stroke = Stroke::new(1.4, color);
    let p = |x: f32, y: f32| center + Vec2::new(x, y);
    match glyph {
        Glyph::Search => {
            painter.circle_stroke(p(-1.0, -1.0), 4.2, stroke);
            painter.line_segment([p(2.2, 2.2), p(5.0, 5.0)], stroke);
        }
        Glyph::Close => {
            painter.line_segment([p(-4.0, -4.0), p(4.0, 4.0)], stroke);
            painter.line_segment([p(4.0, -4.0), p(-4.0, 4.0)], stroke);
        }
        Glyph::Minimize => {
            painter.line_segment([p(-4.5, 0.5), p(4.5, 0.5)], stroke);
        }
        Glyph::Pin => {
            // A push pin seen from the side: head, collar, needle.
            painter.rect_stroke(
                Rect::from_min_max(p(-2.6, -5.5), p(2.6, -0.8)),
                Rounding::same(1.2),
                stroke,
            );
            painter.line_segment([p(-4.6, -0.8), p(4.6, -0.8)], stroke);
            painter.line_segment([p(0.0, -0.8), p(0.0, 5.5)], stroke);
        }
    }
}

/// The rail's page glyphs, drawn as strokes so they follow the palette.
fn paint_icon(painter: &egui::Painter, icon: Icon, center: egui::Pos2, color: Color32) {
    let stroke = Stroke::new(1.35, color);
    let (cx, cy) = (center.x, center.y);
    let p = egui::pos2;

    match icon {
        Icon::Notch => {
            // A capsule hanging from a bezel line.
            painter.line_segment([p(cx - 7.0, cy - 4.5), p(cx + 7.0, cy - 4.5)], stroke);
            let pill = Rect::from_center_size(p(cx, cy), egui::vec2(11.0, 6.5));
            painter.rect_stroke(pill, Rounding::same(3.2), stroke);
        }
        Icon::Monitor => {
            let screen =
                Rect::from_center_size(center + egui::vec2(0.0, -1.2), egui::vec2(13.0, 9.0));
            painter.rect_stroke(screen, Rounding::same(2.0), stroke);
            painter.line_segment([p(cx, cy + 3.3), p(cx, cy + 5.2)], stroke);
            painter.line_segment([p(cx - 2.8, cy + 5.2), p(cx + 2.8, cy + 5.2)], stroke);
        }
        Icon::Bolt => {
            let pts = [
                p(cx + 1.6, cy - 5.4),
                p(cx - 3.2, cy + 0.6),
                p(cx - 0.4, cy + 0.6),
                p(cx - 1.6, cy + 5.4),
                p(cx + 3.2, cy - 0.7),
                p(cx + 0.4, cy - 0.7),
            ];
            for i in 0..pts.len() {
                painter.line_segment([pts[i], pts[(i + 1) % pts.len()]], stroke);
            }
        }
        Icon::Gear => {
            painter.circle_stroke(center, 3.8, stroke);
            painter.circle_filled(center, 1.2, color);
            for i in 0..6 {
                let angle = (i as f32) * (std::f32::consts::PI / 3.0);
                let p1 = center + egui::vec2(angle.cos() * 3.8, angle.sin() * 3.8);
                let p2 = center + egui::vec2(angle.cos() * 5.8, angle.sin() * 5.8);
                painter.line_segment([p1, p2], stroke);
            }
        }
    }
}

#[cfg(test)]
mod nav_tests {
    use super::*;

    #[test]
    fn page_indices_match_the_table() {
        assert!(PAGES[..NOTCH_PAGES]
            .iter()
            .all(|p| p.feature == Feature::Notch));
        assert!(PAGES[NOTCH_PAGES..]
            .iter()
            .all(|p| p.feature != Feature::Notch));
        assert_eq!(PAGES[SETTINGS_PAGE].feature, Feature::Settings);
        assert_eq!(SETTINGS_PAGE, PAGES.len() - 1);
    }

    #[test]
    fn new_installs_start_with_only_the_notch() {
        let cfg = AppConfig::default();
        assert!(Feature::Notch.enabled(&cfg));
        assert!(!Feature::Banner.enabled(&cfg));
        assert!(!Feature::Flash.enabled(&cfg));
    }

    #[test]
    fn a_saved_file_without_the_banner_switch_keeps_it_on() {
        let mut saved = serde_json::to_value(AppConfig::default()).unwrap();
        saved.as_object_mut().unwrap().remove("overlay_enabled");
        let cfg: AppConfig = serde_json::from_value(saved).unwrap();
        assert!(cfg.overlay_enabled);
    }

    #[test]
    fn every_widget_has_one_settings_section_on_the_widgets_page() {
        let widgets = PAGES.iter().position(|p| p.title == "Widgets").unwrap();
        for (p, page) in PAGES.iter().enumerate() {
            for section in page.sections {
                if let Some(kind) = section.widget {
                    assert_eq!(p, widgets, "{} is not on the Widgets page", section.title);
                    assert_eq!(widget_settings(kind).unwrap().title, section.title);
                }
            }
        }
        assert!(search("pomodoro", &AppConfig::default())
            .iter()
            .any(|(p, _)| *p == widgets));
    }

    #[test]
    fn tabs_split_the_page_into_parts() {
        let page = &PAGES[0];
        assert_eq!(page.part(0), 0..4);
        assert_eq!(page.part(1), 4..6);
        assert_eq!(page.part(2), 6..page.sections.len());
        assert_eq!(page.part_of(5), 1);
        assert_eq!(page.part_of(7), 2);
        assert_eq!(PAGES[1].part(0), 0..PAGES[1].sections.len());
    }

    #[test]
    fn tabs_point_at_drawn_sections() {
        for page in PAGES {
            for (_, first) in page.tabs {
                assert!(page.sections[*first].widget.is_none());
            }
        }
    }

    #[test]
    fn search_skips_switched_off_features() {
        let mut cfg = AppConfig::default();
        let banner = PAGES
            .iter()
            .position(|p| p.feature == Feature::Banner)
            .unwrap();
        assert!(search("thickness", &cfg).iter().all(|(p, _)| *p != banner));
        cfg.overlay_enabled = true;
        assert!(search("thickness", &cfg).iter().any(|(p, _)| *p == banner));
    }
}
