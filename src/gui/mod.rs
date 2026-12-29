use eframe::egui::{
    self, Align, Align2, Color32, Frame, Layout, Margin, Rect, RichText, Rounding, Sense, Stroke,
    Vec2,
};
use parking_lot::RwLock;
use std::sync::Arc;

use finder::{draw_finder, search_in, Finder, FinderAction};
use history::apply_history;
use news::NewsAction;

use crate::config::{
    AppConfig, BorderEffect, BorderEffectConfig, CornerStyle, EffectScope, FlashAnim,
    FlashBackground, FlashContent, FlashLayout, NotchAlign, NotchConfig, NotchTheme, SettingsTheme,
    SettingsView, ShapeConfig, ShapePreset, SlideKind, StatusItem,
};

mod announcements;
mod banner_flash_pages;
mod chrome;
mod color_picker;
mod control_pages;
mod controls;
mod effect_preview;
mod feature_preview;
mod filedlg;
mod finder;
mod font_setup;
mod glass;
mod history;
pub(crate) mod motion;
mod navigation;
mod news;
mod notch_pages;
mod notch_preview;
mod notify_pages;
mod prefs_pages;
mod rows;
mod sections;
#[cfg(test)]
mod settings_tests;
mod shape_page;
mod slots;
mod sound;
mod theme;
mod view_wave;
mod wallpaper;
mod widget_pages;

static SETTINGS_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
static EGUI_CTX: parking_lot::RwLock<Option<egui::Context>> = parking_lot::RwLock::new(None);

pub fn get_egui_context() -> Option<egui::Context> {
    EGUI_CTX.read().clone()
}

/// The Settings window, once eframe has handed over its handle.
///
/// The handle comes from eframe itself, never from a search by title:
/// another program can show a window with the same title, and a search that
/// settled for any window of this process with "Venu" in its title once
/// picked the notch, which then got the Settings glass and a frame around it.
pub fn find_settings_hwnd() -> Option<windows::Win32::Foundation::HWND> {
    let raw = SETTINGS_HWND.load(std::sync::atomic::Ordering::SeqCst);
    if raw == 0 {
        return None;
    }
    let hwnd = windows::Win32::Foundation::HWND(raw as *mut _);
    unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindow(hwnd) }
        .as_bool()
        .then_some(hwnd)
}

/// Record the Settings window's handle from eframe, once it has one.
fn remember_settings_hwnd(window: &impl raw_window_handle::HasWindowHandle) {
    if SETTINGS_HWND.load(std::sync::atomic::Ordering::SeqCst) != 0 {
        return;
    }
    let Ok(handle) = window.window_handle() else {
        return;
    };
    if let raw_window_handle::RawWindowHandle::Win32(win32) = handle.as_raw() {
        SETTINGS_HWND.store(win32.hwnd.get(), std::sync::atomic::Ordering::SeqCst);
    }
}

/// Wake an existing Settings viewport after it has been hidden. Requesting an
/// egui repaint alone does not wake every backend once its only window is
/// hidden, so post the native restore to the known Settings HWND as well; the
/// next eframe update still applies its viewport visibility/focus commands.
pub fn wake_settings_window() -> bool {
    let Some(hwnd) = find_settings_hwnd() else {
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

/// Logical size of the interactive demo on a roomy desktop.
pub const WINDOW_SIZE: [f32; 2] = [1140., 820.];

pub fn initial_window_size() -> [f32; 2] {
    use windows::Win32::{
        Foundation::RECT,
        Graphics::Gdi::{GetDC, GetDeviceCaps, ReleaseDC, LOGPIXELSX},
        UI::WindowsAndMessaging::{
            SystemParametersInfoW, SPI_GETWORKAREA, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
        },
    };
    let mut work = RECT::default();
    // Match the demo's margins within the usable desktop, excluding the taskbar.
    unsafe {
        if SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(std::ptr::addr_of_mut!(work).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_err()
        {
            return WINDOW_SIZE;
        }
        let dc = GetDC(None);
        if dc.is_invalid() {
            return WINDOW_SIZE;
        }
        let dpi = GetDeviceCaps(dc, LOGPIXELSX);
        let _ = ReleaseDC(None, dc);
        let scale = 96. / dpi.max(96) as f32;
        fit_window([
            (work.right - work.left) as f32 * scale,
            (work.bottom - work.top) as f32 * scale,
        ])
    }
}

fn fit_window(work: [f32; 2]) -> [f32; 2] {
    std::array::from_fn(|i| {
        (work[i] * [0.96, 0.94][i])
            .floor()
            .clamp(MIN_WINDOW_SIZE[i], WINDOW_SIZE[i])
    })
}

/// The smallest the window can be dragged to.
pub const MIN_WINDOW_SIZE: [f32; 2] = [720.0, 480.0];

/// How close to an edge the pointer has to be to resize the window. The
/// window has no system frame, so it draws its own grips.
const RESIZE_GRIP: f32 = 6.0;

const SIDEBAR_WIDTH: f32 = 224.0;
/// The icon-only rail used when the window is narrower than [`COMPACT_BELOW`].
const COMPACT_SIDEBAR_WIDTH: f32 = 64.0;
/// Below this window width the rail folds to icons.
const COMPACT_BELOW: f32 = 900.0;
/// How long the notch's pages take to fold open or shut in the rail.
const NAV_TREE_SECS: f32 = 0.18;

/// The label column of a [`SettingsApp::slider_line`]. Fixed, so every slider
/// on a page starts at the same x whatever its label says.
const SLIDER_LABEL_WIDTH: f32 = 108.0;

/// Room left beside a slider for its value readout.
const SLIDER_VALUE_WIDTH: f32 = SLIDER_VALUE_BOX + 8.0;

/// Width of a slider's value box. Fixed, so a page's sliders end on the same
/// edge as its dropdowns and colour buttons.
const SLIDER_VALUE_BOX: f32 = 96.0;
/// A New View slider that shares its label's line: short enough to leave the
/// label and its help room for one line beside it.
const INLINE_TRACK: f32 = 240.0;
/// The least room a [`SettingsApp::row_slider`] leaves its label and help
/// before it gives the slider a line of its own instead.
const INLINE_TEXT_MIN: f32 = 220.0;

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
/// Size of one accent swatch.
const ACCENT_DOT: f32 = 26.0;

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
                            .font(theme::setting_label())
                            .color(theme::text_primary()),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.toggle(on, ""))
                        .inner
                })
                .inner;
            SettingsApp::row_end(self, 0.0);
            return response;
        }
        let track = Vec2::new(crate::design::switch::WIDTH, crate::design::switch::HEIGHT);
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
            sound::offer(
                self.ctx(),
                if *on { sound::Cue::On } else { sound::Cue::Off },
            );
        }
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::Checkbox, self.is_enabled(), *on, "")
        });

        let t = motion::animate(
            self.ctx(),
            response.id,
            if *on { 1.0 } else { 0.0 },
            motion::SWITCH_SECS,
            motion::FEEDBACK,
            true,
        );
        let hover = response.hovered() && self.is_enabled();
        // egui fades a disabled control itself, so nothing here fades again.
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
            lerp_color(off, theme::accent(), t),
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
            Color32::from_black_alpha(60),
        );
        self.painter()
            .rect_filled(knob, Rounding::same(radius), Color32::WHITE);

        if let Some(galley) = galley {
            let pos = egui::pos2(
                track_rect.right() + 10.0,
                rect.center().y - galley.size().y * 0.5,
            );
            self.painter().galley(pos, galley, theme::text_primary());
        }
        response
    }
}

/// Rounding of the window's own corners, which Windows 11 applies; the hairline
/// frame is drawn to match.
const WINDOW_ROUNDING: f32 = 8.0;

/// The things Venu puts on screen, plus the app's own settings. Every
/// page belongs to one, and a page whose feature is switched off leaves the
/// rail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Feature {
    Notch,
    Banner,
    Flash,
    Dock,
    ControlCenter,
    WindowSwipe,
    Settings,
}

impl Feature {
    fn enabled(self, cfg: &AppConfig) -> bool {
        match self {
            Feature::Notch => cfg.notch.enabled,
            Feature::Banner => cfg.overlay_enabled,
            Feature::Dock => cfg.dock.enabled,
            Feature::ControlCenter => cfg.control_center,
            Feature::WindowSwipe => cfg.window_swipe,
            Feature::Flash => cfg.flash.enabled,
            Feature::Settings => true,
        }
    }
}

/// The glyph drawn beside a page in the rail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Icon {
    Appearance,
    Layout,
    Behaviour,
    Widgets,
    Notifications,
    Expand,
    Shrink,
    Reset,
    Image,
    Notch,
    Monitor,
    Dock,
    ControlCenter,
    WindowSwipe,
    Bolt,
    Gear,
    Search,
}

/// Names a page in code. Titles are for people and differ between layouts;
/// code finds a page by this.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PageId {
    Appearance,
    Layout,
    Behaviour,
    Widgets,
    Notifications,
    Banner,
    Flash,
    Dock,
    ControlCenter,
    WindowSwipe,
    Preferences,
}

impl PageId {
    /// The page's glyph in the rail.
    fn icon(self) -> Icon {
        match self {
            PageId::Appearance => Icon::Appearance,
            PageId::Layout => Icon::Layout,
            PageId::Behaviour => Icon::Behaviour,
            PageId::Widgets => Icon::Widgets,
            PageId::Notifications => Icon::Notifications,
            PageId::Banner => Icon::Monitor,
            PageId::Dock => Icon::Dock,
            PageId::ControlCenter => Icon::ControlCenter,
            PageId::WindowSwipe => Icon::WindowSwipe,
            PageId::Flash => Icon::Bolt,
            PageId::Preferences => Icon::Gear,
        }
    }
}

/// Names a section in code. A section both layouts share keeps its id where
/// New View gives it another title.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SectionId {
    NotchStyle,
    Shape,
    Surface,
    Typography,
    SplitLayout,
    Effects,
    Size,
    Position,
    NotchBehaviour,
    Controls,
    YourWidgets,
    /// A widget's settings, drawn inside that widget's row on the Widgets
    /// page, which opens when clicked, rather than as a section of its own.
    Widget(SlideKind),
    NotifyGeneral,
    NotifyApps,
    NotifyAlerts,
    NotifyIntegration,
    BannerEdges,
    BannerMessage,
    BannerStyle,
    BannerMotion,
    FlashSchedule,
    FlashContent,
    FlashStyle,
    FlashAnimation,
    DockAppearance,
    DockPins,
    ControlCenter,
    WindowSwipe,
    Features,
    Theme,
    General,
    Animation,
    Storage,
}

/// One section of a page: a heading and the controls under it.
#[derive(Clone, Copy)]
struct Section {
    id: SectionId,
    title: &'static str,
    /// What someone might type to find this section, beyond its title: the
    /// names of the controls in it, and what people tend to call them.
    keywords: &'static str,
    draw: fn(&mut egui::Ui, &mut PageCtx<'_>),
}

impl Section {
    /// The widget whose row this section is drawn in, if any.
    fn widget(&self) -> Option<SlideKind> {
        match self.id {
            SectionId::Widget(kind) => Some(kind),
            _ => None,
        }
    }
}

/// One page: a single scrolling column of sections.
///
/// A new feature is one entry in [`PAGES`], or one more section on a page,
/// and one function. The rail, search and the transitions pick it up.
#[derive(Clone, Copy)]
struct Page {
    id: PageId,
    feature: Feature,
    title: &'static str,
    /// One line under the heading, only where the name alone does not say
    /// what the page is.
    blurb: Option<&'static str>,
    /// Tabs that split a long page into parts, one shown at a time: a
    /// label and the index of the part's first section. Empty for a page
    /// shown whole.
    tabs: &'static [(&'static str, usize)],
    /// The sections lay out their own cards, so the page adds none.
    own_cards: bool,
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

/// A page with no tabs or blurb, whose sections sit on cards.
const fn page(
    id: PageId,
    feature: Feature,
    title: &'static str,
    sections: &'static [Section],
) -> Page {
    Page {
        id,
        feature,
        title,
        blurb: None,
        tabs: &[],
        own_cards: false,
        sections,
    }
}

const WIDGETS_PAGE: Page = page(
    PageId::Widgets,
    Feature::Notch,
    "Widgets",
    sections::WIDGETS,
);
const NOTIFICATIONS_PAGE: Page = page(
    PageId::Notifications,
    Feature::Notch,
    "Notifications",
    sections::NOTIFICATIONS,
);
const DOCK_PAGE: Page = Page {
    tabs: &[("Appearance", 0), ("Pinned items", 1)],
    ..page(PageId::Dock, Feature::Dock, "Dock", sections::DOCK)
};
const CENTER_PAGE: Page = Page {
    tabs: &[("Preview", 0)],
    ..page(
        PageId::ControlCenter,
        Feature::ControlCenter,
        "Control Center",
        sections::CONTROL_CENTER,
    )
};
const SWIPE_PAGE: Page = Page {
    tabs: &[("Controls", 0)],
    blurb: Some("Hold your key to browse windows. Release to switch or press Esc to cancel."),
    ..page(
        PageId::WindowSwipe,
        Feature::WindowSwipe,
        "Switch Windows",
        sections::WINDOW_SWIPE,
    )
};
const BANNER_PAGE: Page = Page {
    blurb: Some(BANNER_BLURB),
    ..page(PageId::Banner, Feature::Banner, "Banner", sections::BANNER)
};
const FLASH_PAGE: Page = Page {
    blurb: Some(FLASH_BLURB),
    ..page(PageId::Flash, Feature::Flash, "Flash", sections::FLASH)
};

/// Old View's rail, top to bottom. Order here is order on screen. The notch
/// pages come first and sit under one collapsible row; Settings is pinned
/// to the bottom.
const PAGES: &[Page] = &[
    Page {
        tabs: &[("Look", 0), ("Size & position", 4), ("Behaviour", 6)],
        ..page(
            PageId::Appearance,
            Feature::Notch,
            "Appearance",
            &[
                sections::NOTCH_STYLE,
                sections::SHAPE,
                sections::SPLIT_LAYOUT,
                sections::EFFECTS,
                sections::SIZE,
                sections::POSITION,
                sections::NOTCH_BEHAVIOUR,
                sections::CONTROLS,
            ],
        )
    },
    WIDGETS_PAGE,
    NOTIFICATIONS_PAGE,
    BANNER_PAGE,
    FLASH_PAGE,
    DOCK_PAGE,
    CENTER_PAGE,
    SWIPE_PAGE,
    page(
        PageId::Preferences,
        Feature::Settings,
        "Settings",
        sections::PREFERENCES,
    ),
];

/// New View's rail. The notch pages come first, grouped under “Notch”;
/// Preferences is pinned to the bottom.
const NEW_PAGES: &[Page] = &[
    Page {
        tabs: &[
            ("Shape", 0),
            ("Surface", 1),
            ("Typography", 2),
            ("Effects", 3),
        ],
        own_cards: true,
        ..page(
            PageId::Appearance,
            Feature::Notch,
            "Appearance",
            &[
                sections::SHAPE,
                sections::SURFACE,
                sections::TYPOGRAPHY,
                Section {
                    title: "Effects",
                    ..sections::EFFECTS
                },
            ],
        )
    },
    // Every other page follows Appearance: one tab per section, so a page
    // shows one part at a time, with no folds and no cards.
    Page {
        tabs: &[("Size", 0), ("Position", 1), ("Split layout", 2)],
        ..page(
            PageId::Layout,
            Feature::Notch,
            "Layout",
            &[
                sections::SIZE,
                sections::POSITION,
                Section {
                    title: "Split layout",
                    ..sections::SPLIT_LAYOUT
                },
            ],
        )
    },
    Page {
        tabs: &[("General", 0), ("Controls", 1)],
        ..page(
            PageId::Behaviour,
            Feature::Notch,
            "Behaviour",
            &[
                // The page is already called Behaviour, so its first section
                // takes the name Notifications uses for the same job.
                Section {
                    title: "General",
                    ..sections::NOTCH_BEHAVIOUR
                },
                sections::CONTROLS,
            ],
        )
    },
    WIDGETS_PAGE,
    Page {
        tabs: &[
            ("General", 0),
            ("Apps", 1),
            ("Alerts", 2),
            ("Integration", 3),
        ],
        ..NOTIFICATIONS_PAGE
    },
    Page {
        tabs: &[("Edges", 0), ("Message", 1), ("Style", 2), ("Motion", 3)],
        ..BANNER_PAGE
    },
    Page {
        tabs: &[
            ("Schedule", 0),
            ("Content", 1),
            ("Style", 2),
            ("Animation", 3),
        ],
        ..FLASH_PAGE
    },
    DOCK_PAGE,
    CENTER_PAGE,
    SWIPE_PAGE,
    Page {
        tabs: &[
            ("General", 0),
            ("Features", 1),
            ("Theme", 2),
            ("Animation", 3),
            ("Storage", 4),
        ],
        ..page(
            PageId::Preferences,
            Feature::Settings,
            "Preferences",
            &[
                sections::GENERAL,
                sections::FEATURES,
                sections::THEME,
                sections::ANIMATION,
                sections::STORAGE,
            ],
        )
    },
];

/// Shared order for the header and Preferences.
const VIEW_OPTIONS: [(SettingsView, &str); 3] = [
    (SettingsView::Old, "Old View"),
    (SettingsView::New, "New View"),
    (SettingsView::Experimental, "Experimental"),
];

fn pages_for(view: SettingsView) -> &'static [Page] {
    match view {
        SettingsView::Old => PAGES,
        SettingsView::New | SettingsView::Experimental => NEW_PAGES,
    }
}

/// How many leading pages of `view` belong to the notch group in the rail.
fn notch_pages(view: SettingsView) -> usize {
    pages_for(view)
        .iter()
        .take_while(|p| p.feature == Feature::Notch)
        .count()
}

/// The index of page `id` in `view`'s rail.
fn page_index(view: SettingsView, id: PageId) -> Option<usize> {
    pages_for(view).iter().position(|p| p.id == id)
}

/// The Preferences page of `view`, pinned to the bottom of the rail.
fn prefs_page(view: SettingsView) -> usize {
    pages_for(view).len() - 1
}

/// Ask for a layout switch. It is applied at the start of the next frame,
/// so one frame never mixes two page tables.
fn switch_view_request(ctx: &egui::Context, view: SettingsView) {
    slots::SWITCH_VIEW.set(ctx, view);
}

/// Where the open tab of page `page` is remembered. Keyed by layout too:
/// the same index is a different page with different tabs in each.
fn tab_memory(view: SettingsView, page: usize) -> egui::Id {
    egui::Id::new(("tab", view, page))
}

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
    sections::WIDGETS.iter().find(|s| s.widget() == Some(kind))
}

thread_local! {
    /// The rail row under the pointer this frame, if any, for the gliding
    /// hover wash.
    static RAIL_HOVER: std::cell::Cell<Option<Rect>> = const { std::cell::Cell::new(None) };
    /// Whether the rail is folded to icons this frame.
    static RAIL_COMPACT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The heading of the section being drawn. A section's own first title
    /// that says the same thing is skipped, so no heading is repeated.
    static HEADING: std::cell::Cell<&'static str> = const { std::cell::Cell::new("") };
    /// The card the settings of the section being drawn sit in, if any.
    static CARD: std::cell::RefCell<Option<Card>> = const { std::cell::RefCell::new(None) };
    /// Whether the page being drawn is New View, where sliders are short
    /// tracks at the right of their row rather than the full column.
    static NEW_VIEW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Room inside a card: from its edges to the settings on it, and above and
/// below each setting.
const CARD_PAD_X: f32 = 16.0;
const ROW_PAD_Y: f32 = 12.0;

/// Space above a group's first setting. A flat group sits right under its
/// heading, so it needs less than a panel does inside its edge.
const fn card_pad_top(flat: bool) -> f32 {
    if flat {
        6.0
    } else {
        ROW_PAD_Y
    }
}

/// A rounded panel behind a group of settings, one setting to a row with a
/// hairline between rows. Its background is painted when the group ends,
/// into a slot kept for it beneath the rows, since its height is only known
/// once they are drawn.
///
/// New View draws its groups flat, the way Appearance lays out its own:
/// the same rows and hairlines, edge to edge, with no panel behind them
/// and a bold heading over each group.
struct Card {
    flat: bool,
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
        Self::card_open(ui, left, right, false);
    }

    /// Starts a flat group: see [`Card`].
    fn card_begin_flat(ui: &mut egui::Ui, left: f32, right: f32) {
        Self::card_open(ui, left, right, true);
    }

    fn card_open(ui: &mut egui::Ui, left: f32, right: f32, flat: bool) {
        let painter = ui.painter().clone();
        let slot = painter.add(egui::Shape::Noop);
        let top = ui.cursor().top();
        // Padding at the top whatever comes first: a row, a note, a list.
        ui.add_space(card_pad_top(flat));
        CARD.with(|c| {
            *c.borrow_mut() = Some(Card {
                flat,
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
        let pad_top = card_pad_top(card.flat);
        if ui.cursor().top() - card.top <= pad_top + 1.0 {
            // Nothing was drawn: take back the top padding.
            ui.add_space(-pad_top);
            return true;
        }
        // A card that ends on loose content rather than a row still gets
        // the padding a row would have left under itself.
        if card.rows == 0 || (ui.cursor().top() - card.row_end).abs() > 0.5 {
            ui.add_space(ROW_PAD_Y - ui.spacing().item_spacing.y);
        }
        if card.flat {
            return true;
        }
        let rect = Rect::from_min_max(
            egui::pos2(card.left, card.top),
            egui::pos2(card.right, ui.cursor().top()),
        );
        card.painter.set(card.slot, {
            let mut shape =
                egui::epaint::RectShape::filled(rect, Rounding::same(10.0), theme::card());
            shape.stroke = Stroke::new(1.0, theme::divider());
            shape
        });
        true
    }

    /// Ends one card and starts the next, where a section splits its
    /// settings into groups. `between` is drawn in the gap, or in place
    /// when there is no card. Returns whether there was one.
    fn card_break(ui: &mut egui::Ui, between: impl FnOnce(&mut egui::Ui)) -> bool {
        let Some((left, right, top, flat)) = CARD.with(|c| {
            c.borrow()
                .as_ref()
                .filter(|card| card.depth == 0)
                .map(|card| (card.left, card.right, card.top, card.flat))
        }) else {
            between(ui);
            return false;
        };
        let empty = ui.cursor().top() - top <= card_pad_top(flat) + 1.0;
        Self::card_end(ui);
        if !empty {
            ui.add_space(16.0);
        }
        between(ui);
        Self::card_open(ui, left, right, flat);
        true
    }

    /// Whether settings are being drawn into a flat group: see [`Card`].
    fn in_flat_card() -> bool {
        CARD.with(|c| c.borrow().as_ref().is_some_and(|card| card.flat))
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
            if card.rows == 0 && (ui.cursor().top() - card.top) <= card_pad_top(card.flat) + 0.5 {
                // The card's own top padding is already there.
            } else {
                let y = ui.cursor().top();
                // A flat group's hairlines run edge to edge, as Appearance's do.
                let inset = if card.flat { 0.0 } else { CARD_PAD_X };
                card.painter.hline(
                    card.left + inset..=card.right - inset,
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
                // egui advances past the widget by item_spacing already.
                // Count that space once, keeping the divider midway between rows.
                (card.depth == 0).then(|| {
                    let remaining = ROW_PAD_Y - ui.spacing().item_spacing.y;
                    card.row_end = ui.cursor().top() + remaining;
                    remaining
                })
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
    view_wave: view_wave::Transition,
    config: Arc<RwLock<AppConfig>>,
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
    /// The last save failed. The edit stays in memory and the last good
    /// file stays on disk until Retry or the next change saves.
    save_error: bool,
    /// Short interaction sounds, off the UI thread.
    sound: sound::Sound,
    /// The What’s new panel is open.
    news_open: bool,
    /// The New View finder, while open.
    finder: Option<Finder>,
    /// Undo and redo for edits made on the pages.
    history: history::History,
    /// Bumped on each press and focus change; edits in one gesture join.
    gesture: u64,
    last_focus: Option<egui::Id>,
    /// The pin last applied to the window. The window level follows the
    /// saved setting, however it changed: its switch, undo or redo.
    window_pinned: Option<bool>,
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
        if s.is_multiple_of(60) {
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
    pub(super) fn show_feature_badges(ctx: &egui::Context, cfg: &AppConfig) -> bool {
        !cfg.settings_window.dock_features_seen
            || slots::NEW_SWITCHES.get(ctx).is_some()
            || !cfg.settings_window.window_swipe_seen
            || slots::NEW_SWIPE.get(ctx).is_some()
    }

    /// `on_screen` is false when Venu was started into the tray, which is what
    /// the sign-in entry does.
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        config: Arc<RwLock<AppConfig>>,
        on_screen: bool,
    ) -> Self {
        crate::startup_log::record_event("settings_gui_created");
        // The catalogue is compiled in; a bad card is a build mistake.
        debug_assert_eq!(
            announcements::validate(announcements::RELEASES, announcements::UNRELEASED),
            Ok(())
        );
        *EGUI_CTX.write() = Some(cc.egui_ctx.clone());
        remember_settings_hwnd(cc);
        let show_news = on_screen && config.read().settings_window.news_due();
        let mut app = Self::with_context(&cc.egui_ctx, config, on_screen);
        app.news_open = show_news;
        app
    }

    fn with_context(ctx: &egui::Context, config: Arc<RwLock<AppConfig>>, on_screen: bool) -> Self {
        setup_custom_fonts(ctx);

        // main.rs creates the window at the saved level.
        let window_pinned = Some(config.read().settings_window.pinned);
        let mut style = (*ctx.style()).clone();
        // Spacing, padding and type are set with the palette, in
        // theme::apply_style.
        style.spacing.slider_width = 240.0;
        // Nothing here is text to copy, and selectable labels would swallow
        // the drags that move the window by its title bar.
        style.interaction.selectable_labels = false;
        ctx.set_style(style);

        Self {
            view_wave: view_wave::Transition::default(),
            config,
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
            logo: load_logo(ctx),
            native_notification_action: None,
            recording_hotkey: None,
            save_error: false,
            sound: sound::Sound::new(),
            news_open: false,
            finder: None,
            history: history::History::default(),
            gesture: 0,
            last_focus: None,
            window_pinned,
        }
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

    fn tab_notch_surface(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        Self::sec_notch_surface(ui, cx.cfg, cx.changed);
    }

    fn tab_notch_type(ui: &mut egui::Ui, cx: &mut PageCtx<'_>) {
        Self::sec_notch_type(ui, cx.cfg, cx.changed);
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
        Self::sec_marquee_message(ui, cx.cfg, cx.changed);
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
        if Self::sec_flash_preview(ui) {
            crate::flash::request_preview();
        }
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

    /// The New View stage for `page`: the widget chosen on the Widgets page
    /// (or by the wheel), a shape tile under the pointer as a copy, and the
    /// Banner line on the Banner page.
    fn draw_stage(
        ui: &mut egui::Ui,
        cfg: &AppConfig,
        page: &Page,
        blocked: bool,
        beside: bool,
        available: f32,
    ) -> notch_preview::StageAction {
        let ctx = ui.ctx().clone();
        // Taken, not read: the Shape tab writes it each frame it is drawn,
        // so a hover left behind by a tab or page change shows nothing.
        let hovered = slots::SHAPE_HOVER
            .take(&ctx)
            .filter(|p| page.id == PageId::Appearance && *p != cfg.notch.shape.preset);
        let copy;
        let shown = match hovered {
            Some(preset) => {
                let mut c = cfg.clone();
                c.notch.shape.apply_preset(preset);
                copy = c;
                &copy
            }
            None => cfg,
        };
        let order = cfg.notch.deck_order();
        let on = cfg.notch.effective_slides();
        let chosen = slots::DECK_PREVIEW.get(&ctx).or_else(|| {
            (page.id == PageId::Appearance && on.contains(&SlideKind::Media))
                .then_some(SlideKind::Media)
        });
        let widget = control_pages::deck_preview(chosen, &order, on);
        let on_in_order: Vec<SlideKind> =
            order.iter().copied().filter(|k| on.contains(k)).collect();
        let banner = (page.feature == Feature::Banner).then(|| {
            let colour = |c: [f32; 4]| {
                Color32::from_rgba_unmultiplied(
                    (c[0] * 255.0) as u8,
                    (c[1] * 255.0) as u8,
                    (c[2] * 255.0) as u8,
                    (c[3] * 255.0) as u8,
                )
            };
            let spacing = " ".repeat(cfg.phrase_spacing as usize);
            notch_preview::Banner {
                text: format!("{}{}{}", cfg.text, spacing, cfg.text),
                bg: colour(cfg.colors.bg_color),
                fg: colour(cfg.colors.text_color),
                size: cfg.font.size,
                italic: cfg.font.italic,
                reminder: reminder_left(&ctx).is_some(),
            }
        });
        if let Some(left) = reminder_left(&ctx) {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
        }
        let enlarged = notch_preview::stage_state(&ctx).enlarged;
        let height = if beside {
            (available - 18.).max(120.)
        } else if enlarged {
            (available - 6.0).max(120.0)
        } else if page.id == PageId::ControlCenter {
            (available - 124.).clamp(160., 620.)
        } else if page.id == PageId::WindowSwipe {
            (available * 0.4).clamp(152., 340.)
        } else {
            notch_preview::compact_height(available)
        };
        let input = notch_preview::StageInput {
            cfg: shown,
            widget,
            on: &on_in_order,
            banner,
            blocked,
        };
        if feature_preview::supports(page.id) {
            feature_preview::show(ui, input, height, page.id)
        } else {
            notch_preview::stage(ui, input, height)
        }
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
            ui.add_space(12.0);

            // A three-second sample here in Settings. It never schedules or
            // plays anything on the desktop; that is "Preview a flash now".
            let label = if reminder_left(ui.ctx()).is_some() {
                "Showing reminder"
            } else {
                "Preview reminder"
            };
            let galley_w = ui
                .painter()
                .layout_no_wrap(
                    label.to_owned(),
                    egui::FontId::proportional(theme::SIZE_HELP),
                    Color32::WHITE,
                )
                .size()
                .x;
            let button_w = galley_w + 40.0;
            let bar_w = (ui.available_width() - button_w - 10.0).max(40.0);
            let left = reminder_left(ui.ctx());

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
            let (rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, 30.0), Sense::hover());
            ui.painter()
                .rect_filled(rect, Rounding::same(6.0), bg_color);
            if let Some(left) = left {
                ui.painter().rect_stroke(
                    rect,
                    Rounding::same(6.0),
                    Stroke::new(1.5, theme::accent()),
                );
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(left));
            }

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
            ui.add_space(12.0);
            if controls::small_button(ui, label)
                .on_hover_text("Shows the banner here for three seconds")
                .clicked()
            {
                trigger_reminder(ui.ctx());
            }
        });
    }
}

/// What a click on the title bar's buttons asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TitleAction {
    None,
    Hide,
    Minimize,
    Maximize(bool),
    /// A different layout was selected.
    SwitchView(SettingsView),
    /// The bell: open or close What's new.
    News,
}

/// The (page, section) in layout `to` that shows the same setting as
/// section `section` of page `page` in layout `from`.
fn map_place(
    from: SettingsView,
    to: SettingsView,
    page: usize,
    section: usize,
    cfg: &AppConfig,
) -> Option<(usize, usize)> {
    navigation::control_at(from, page, section)
        .and_then(|id| navigation::resolve(to, id, cfg))
        .and_then(|dest| navigation::locate(to, &dest))
}

/// The shape tiles to show: the first six presets, all eleven with `all`,
/// and the current one always, so folding never hides the selection.
fn shape_tile_list(all: bool, current: ShapePreset) -> Vec<ShapePreset> {
    let mut tiles: Vec<ShapePreset> = ShapePreset::PICKS
        .iter()
        .copied()
        .take(if all { ShapePreset::PICKS.len() } else { 6 })
        .collect();
    if ShapePreset::PICKS.contains(&current) && !tiles.contains(&current) {
        tiles.push(current);
    }
    tiles
}

/// How long the Banner reminder sample stays up in Settings.
const REMINDER_SECS: f64 = 3.0;

fn reminder_id() -> egui::Id {
    egui::Id::new("banner_reminder_until")
}

/// Start (or restart) the Banner reminder sample. A repeat press counts
/// from itself, not from the first press.
fn trigger_reminder(ctx: &egui::Context) {
    let until = ctx.input(|i| i.time) + REMINDER_SECS;
    ctx.data_mut(|d| d.insert_temp(reminder_id(), until));
    ctx.request_repaint();
}

/// Seconds the reminder sample has left, or `None` when it is not showing.
fn reminder_left(ctx: &egui::Context) -> Option<f64> {
    let until: f64 = ctx.data(|d| d.get_temp(reminder_id()))?;
    let left = until - ctx.input(|i| i.time);
    (left > 0.0).then_some(left)
}

impl SettingsApp {
    /// Switch layout, keeping the place: the control at the top of the
    /// current section is found again in the other layout. Returns whether
    /// the config changed.
    fn switch_view(&mut self, ctx: &egui::Context, cfg: &mut AppConfig, to: SettingsView) -> bool {
        let from = cfg.settings_window.view;
        if from == to {
            return false;
        }
        // A shortcut being recorded is cancelled; the old one is kept.
        self.recording_hotkey = None;
        let page = &pages_for(from)[self.active.min(pages_for(from).len() - 1)];
        let tab = ctx
            .data(|d| d.get_temp::<usize>(tab_memory(from, self.active)))
            .unwrap_or(0);
        let section = page.tabs.get(tab).map_or(0, |(_, first)| *first);
        let place = map_place(from, to, self.active, section, cfg);
        cfg.settings_window.view = to;
        cfg.settings_window.view_switch_tried = true;
        match place {
            Some((p, s)) => {
                self.active = p;
                self.scroll_to = Some(s);
                if p < notch_pages(to) {
                    self.notch_open = true;
                }
            }
            None => {
                self.active = page_index(to, page.id).unwrap_or(prefs_page(to));
            }
        }
        self.jump = None;
        self.slide = 1.0;
        true
    }

    /// Go to the section that owns `target` in the current layout, or to
    /// its feature's switch if the feature is off. Never turns a feature on.
    fn go_to(&mut self, ctx: &egui::Context, cfg: &AppConfig, target: navigation::ControlId) {
        let view = cfg.settings_window.view;
        let Some((p, s)) =
            navigation::resolve(view, target, cfg).and_then(|dest| navigation::locate(view, &dest))
        else {
            return;
        };
        self.active = p;
        if p < notch_pages(view) {
            self.notch_open = true;
        }
        self.scroll_to = Some(s);
        self.jump = Some((s, ctx.input(|i| i.time)));
        self.query.clear();
    }

    /// Open the finder, closing any other panel first.
    fn open_finder(&mut self, ctx: &egui::Context) {
        controls::close_menu(ctx);
        self.news_open = false;
        if self.finder.is_none() {
            self.finder = Some(Finder::default());
        }
    }
}

impl eframe::App for SettingsApp {
    /// The window is transparent so the blur behind it shows; every pixel of
    /// colour comes from the panels' translucent fills.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    /// Releases the sound worker and the stage's notch before the process
    /// goes.
    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        if let Some(gl) = gl {
            self.view_wave.destroy(gl);
        }
        self.sound.shutdown();
        feature_preview::release();
        notch_preview::release_stage();
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        remember_settings_hwnd(frame);
        // The blur is asked for once, as soon as there is a window to blur.
        if self.blurred.is_none() {
            if let Some(hwnd) = find_settings_hwnd() {
                self.blurred = Some(glass::apply(hwnd));
            }
        }

        if ctx.input(|i| i.viewport().close_requested()) {
            // Closing puts Venu back in the tray rather than ending it.
            crate::startup_log::record_event("settings_gui_close_request_processed");
            self.finder = None;
            self.recording_hotkey = None;
            controls::close_menu(ctx);
            self.sound.cancel();
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            self.on_screen = false;
            self.news_open = false;
        }

        if crate::tray::SHOW_REQUESTED.swap(false, std::sync::atomic::Ordering::SeqCst) {
            crate::startup_log::record_event("settings_gui_restore_request_processed");
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            self.on_screen = true;
            ctx.request_repaint();
        }

        if crate::dock::OPEN_SETTINGS.swap(false, std::sync::atomic::Ordering::Acquire) {
            let config = Arc::clone(&self.config);
            self.finder = None;
            self.news_open = false;
            self.go_to(
                ctx,
                &config.read(),
                navigation::ControlId("dock.appearance"),
            );
        }
        self.save_error |=
            crate::dock::SAVE_FAILED.swap(false, std::sync::atomic::Ordering::Acquire);
        self.render_settings(ctx, AppConfig::try_save);
    }
}

impl SettingsApp {
    fn render_settings(
        &mut self,
        ctx: &egui::Context,
        save: impl FnOnce(&AppConfig) -> std::io::Result<()>,
    ) {
        let mut config_changed = false;
        // Its own handle, so the page can call methods on `self` while
        // holding the lock.
        let config = Arc::clone(&self.config);
        let mut cfg_guard = config.write();

        // -- palette -----------------------------------------------------
        let win = &cfg_guard.settings_window;
        let palette = match win.theme {
            SettingsTheme::GlassTint => {
                theme::Palette::glass(win.glass, self.blurred.unwrap_or(true), win.accent)
            }
            SettingsTheme::Dark => theme::Palette::opaque(false, win.accent),
            SettingsTheme::Light => theme::Palette::opaque(true, win.accent),
        };
        motion::begin_frame(ctx, win.reduce_motion, motion::system_reduced());
        if self.sound.enabled() != win.interaction_sounds {
            self.sound.set_enabled(win.interaction_sounds);
        }
        theme::set(palette);
        if self.palette != Some(palette) {
            theme::apply_style(ctx, palette);
            self.palette = Some(palette);
        }

        // -- keyboard ----------------------------------------------------
        let search_id = egui::Id::new("settings_search");
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
            self.open_finder(ctx);
        }
        if ctx.memory(|m| m.has_focus(search_id)) {
            // In both views the rail's search box opens the finder.
            ctx.memory_mut(|m| m.surrender_focus(search_id));
            self.query.clear();
            self.open_finder(ctx);
        }
        if !self.query.is_empty() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.query.clear();
            ctx.memory_mut(|m| m.surrender_focus(search_id));
        }
        // Undo and redo, unless a text box or shortcut recording has the keys.
        let focus = ctx.memory(|m| m.focused());
        if ctx.input(|i| i.pointer.any_pressed()) || focus != self.last_focus {
            self.gesture += 1;
            self.last_focus = focus;
        }
        let gesture = (ctx.input(|i| i.pointer.any_down()) || ctx.wants_keyboard_input())
            .then_some(self.gesture);
        if !ctx.wants_keyboard_input() && self.recording_hotkey.is_none() {
            let shift = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
            let redo = ctx.input_mut(|i| i.consume_key(shift, egui::Key::Z));
            let undo =
                !redo && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z));
            if (undo || redo) && apply_history(&mut cfg_guard, &mut self.history, redo) {
                config_changed = true;
            }
        }
        let mut page_changed = false;
        // A plain copy each frame; it becomes JSON only when the page changed
        // something, which is rare next to the frames that change nothing.
        let mut page_before: Option<AppConfig> = None;

        // -- transition --------------------------------------------------
        let dt = ctx.input(|i| i.stable_dt).clamp(0.0, 0.1);
        if self.slide < 1.0 {
            self.slide = (self.slide + dt / 0.22).min(1.0);
            ctx.request_repaint();
        }
        let travel = ease_out(self.slide);
        // A feature switched off while its page is open leaves the rail;
        // Settings, where it can be switched back on, takes its place.
        // A layout switch asked for from Preferences this frame or last.
        let requested = slots::SWITCH_VIEW.take(ctx);
        if let Some(to) = requested {
            if self.switch_view(ctx, &mut cfg_guard, to) {
                config_changed = true;
            }
        }
        let view = cfg_guard.settings_window.view;
        let pages = pages_for(view);
        if self.active >= pages.len() {
            self.active = prefs_page(view);
        }
        if !pages[self.active].feature.enabled(&cfg_guard) {
            self.active = prefs_page(view);
            self.jump = None;
        }
        let before = self.active;

        let narrow = ctx.screen_rect().width() < COMPACT_BELOW;
        let compact = view == SettingsView::Experimental || narrow;
        RAIL_COMPACT.with(|c| c.set(compact));
        egui::SidePanel::left("nav")
            .exact_width(if compact {
                COMPACT_SIDEBAR_WIDTH
            } else {
                SIDEBAR_WIDTH
            })
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::none().fill(theme::sidebar()).inner_margin(Margin {
                left: if compact { 10. } else { 16. },
                right: if compact { 10. } else { 16. },
                top: if narrow { 8. } else { 20. },
                bottom: 10.0,
            }))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 1.;
                Self::draw_brand(ui, self.logo.as_ref());
                ui.add_space(if narrow { 5. } else { 19. });
                if compact {
                    // The search box folds to a button that opens the finder.
                    self.query.clear();
                    if Self::rail_row(ui, Some(Icon::Search), "Search settings", None, false).1 {
                        self.open_finder(ctx);
                    }
                } else {
                    Self::draw_search(ui, &mut self.query, search_id);
                }
                ui.add_space(if compact { 6. } else { 10. });
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    // The bottom holds only Star on GitHub and the sign-off;
                    // Preferences is the last row of the rail above.
                    Self::sidebar_footer(ui, compact);
                    ui.add_space(8.0);
                    Self::github_card(ui, compact);
                    ui.add_space(12.0);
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
                                        view,
                                    ) {
                                        self.active = page;
                                    }
                                } else if let Some((page, section)) =
                                    Self::draw_results(ui, &self.query, &cfg_guard, view)
                                {
                                    self.active = page;
                                    if page < notch_pages(view) {
                                        self.notch_open = true;
                                    }
                                    self.jump = Some((section, ctx.input(|i| i.time)));
                                    self.scroll_to = Some(section);
                                    self.query.clear();
                                }
                            });
                    });
                });
            });

        // The preview strip only means anything on the edge-marquee pages, so
        // it is only there for them — and it grows and shrinks rather than
        // appearing, which keeps the content above it from jumping.
        // New View shows the Banner line on its stage instead.
        let wants_preview =
            pages[self.active].feature == Feature::Banner && view == SettingsView::Old;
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
                left: if compact { 18. } else { 30. },
                right: if narrow { 18. } else { 30. },
                top: if narrow { 4. } else { 10. },
                bottom: 0.0,
            }))
            .show(ctx, |ui| {
                let page = &pages[self.active];

                let unread = announcements::unread_count(
                    announcements::RELEASES,
                    &cfg_guard.settings_window.read_announcement_ids,
                );
                let badge = !cfg_guard.settings_window.view_switch_tried;
                match Self::draw_title_bar(ui, page, view, unread, badge) {
                    TitleAction::None => {}
                    TitleAction::SwitchView(to) => {
                        // Applied at the start of the next frame, so the
                        // whole frame draws one layout.
                        self.finder = None;
                        controls::close_menu(ctx);
                        switch_view_request(ctx, to);
                        sound::offer(ctx, sound::Cue::Click);
                        ctx.request_repaint();
                    }
                    TitleAction::News => {
                        self.news_open = !self.news_open;
                        sound::offer(ctx, sound::Cue::Click);
                    }
                    TitleAction::Hide => {
                        self.finder = None;
                        self.recording_hotkey = None;
                        controls::close_menu(ctx);
                        self.sound.cancel();
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                        self.on_screen = false;
                        self.news_open = false;
                    }
                    TitleAction::Minimize => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                    }
                    TitleAction::Maximize(value) => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(value))
                    }
                }

                if self.save_error {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Couldn’t save settings. Try again.")
                                .font(theme::help_font())
                                .color(Color32::from_rgb(244, 160, 92)),
                        );
                        if controls::small_button(ui, "Retry").clicked() {
                            // A forced save: the edits are already in memory.
                            config_changed = true;
                        }
                    });
                    ui.add_space(4.0);
                }

                // While clicks pass through the notch, the way back stays one
                // click away above every notch page. The tray menu has it too.
                if cfg_guard.notch.click_through && page.feature == Feature::Notch {
                    let mut turn_off = false;
                    let mut reset = false;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Clicks pass through the notch")
                                .font(theme::help_font())
                                .color(theme::text_secondary()),
                        );
                        turn_off = controls::small_button(ui, "Turn off")
                            .on_hover_text("Let the notch take clicks again")
                            .clicked();
                        reset = controls::small_button(ui, "Reset controls")
                            .on_hover_text(control_pages::RESET_CONTROLS_TIP)
                            .clicked();
                    });
                    ui.add_space(4.0);
                    if turn_off || reset {
                        let before = serde_json::to_value(&*cfg_guard);
                        if reset {
                            cfg_guard.notch.reset_controls();
                        } else {
                            cfg_guard.notch.click_through = false;
                        }
                        if let (Ok(before), Ok(after)) = (before, serde_json::to_value(&*cfg_guard))
                        {
                            self.history.record(&before, &after, None);
                        }
                        config_changed = true;
                        sound::offer(ctx, sound::Cue::Click);
                    }
                }

                // The editor must still fit its widest control groups. Stack
                // the preview on narrow windows and let zoom use the full area.
                let mut editor = None;
                let mut scrolling_center = None;
                let blocked = self.finder.is_some() || self.news_open;
                let demo = feature_preview::supports(page.id);
                let preview_visible =
                    self.on_screen && !ctx.input(|i| i.viewport().minimized.unwrap_or(false));
                if !demo || !preview_visible {
                    feature_preview::release();
                }
                if preview_visible
                    && (view != SettingsView::Old || demo)
                    && self.active != prefs_page(view)
                {
                    if notch_preview::stage_state(ctx).enlarged
                        && !blocked
                        && !controls::menu_open(ctx)
                        && ctx
                            .input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
                    {
                        notch_preview::shrink(ctx);
                    }
                    let area = ui.available_rect_before_wrap();
                    let enlarged = notch_preview::stage_state(ctx).enlarged;
                    let beside =
                        view == SettingsView::Experimental && !enlarged && area.width() >= 970.;
                    let action = if beside {
                        let width = (area.width() * 0.42).max(540.);
                        let mut controls = area;
                        controls.min.x = area.right() - width;
                        let mut preview = area;
                        preview.max.x = controls.left() - 20.;
                        let mut stage_ui = ui.new_child(egui::UiBuilder::new().max_rect(preview));
                        editor = Some(ui.new_child(egui::UiBuilder::new().max_rect(controls)));
                        Self::draw_stage(
                            &mut stage_ui,
                            &cfg_guard,
                            page,
                            blocked,
                            true,
                            area.height(),
                        )
                    } else if page.id == PageId::ControlCenter && !enlarged {
                        // Keep the stacked drawer and its controls in one scroll area.
                        // Measure here because scrolling content has unlimited height.
                        scrolling_center = Some(area.height());
                        notch_preview::StageAction::None
                    } else {
                        Self::draw_stage(ui, &cfg_guard, page, blocked, false, area.height())
                    };
                    match action {
                        notch_preview::StageAction::None => {}
                        notch_preview::StageAction::Widget(kind) => {
                            slots::DECK_PREVIEW.set(ctx, kind);
                        }
                        notch_preview::StageAction::Reminder => trigger_reminder(ctx),
                    }
                    // On the shrink click the enlarged stage still fills this frame.
                    // Laying out the editor below it would reset the scroll position.
                    if enlarged || notch_preview::stage_state(ctx).enlarged {
                        return;
                    }
                }

                let ui = editor.as_mut().unwrap_or(ui);
                if let Some(blurb) = page.blurb {
                    ui.label(
                        RichText::new(blurb)
                            .font(theme::help_font())
                            .color(theme::text_secondary()),
                    );
                }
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
                let tab_id = tab_memory(view, self.active);
                let mut tab: usize = ctx.data(|d| d.get_temp(tab_id)).unwrap_or(0);
                if let Some(section) = scroll_to {
                    tab = page.part_of(section);
                }
                let labels: Vec<&str> = page.tabs.iter().map(|(label, _)| *label).collect();
                if labels.len() > 1 && scrolling_center.is_none() {
                    let badge = page
                        .tabs
                        .iter()
                        .position(|(_, i)| page.sections[*i].id == SectionId::Features)
                        .filter(|_| Self::show_feature_badges(ctx, &cfg_guard));
                    if let Some(index) = controls::tabs_with_badge(ui, tab_id, &labels, tab, badge)
                    {
                        tab = index;
                    }
                    ctx.data_mut(|d| d.insert_temp(tab_id, tab));
                }
                let part = page.part(tab);
                // A widget's settings live inside its row: finding one by
                // search opens that row and brings it into view.
                if let Some(kind) = scroll_to.and_then(|s| page.sections.get(s)?.widget()) {
                    widget_list::open(ctx, kind, true);
                }
                let drawn = page.sections[part.clone()]
                    .iter()
                    .filter(|s| s.widget().is_none())
                    .count();
                Frame::none()
                    .inner_margin(Margin {
                        left: 0.,
                        right: 0.,
                        top: if page.tabs.is_empty() { 4. } else { 0. },
                        bottom: 0.,
                    })
                    .show(ui, |ui| {
                        // Let the floating scrollbar expand into the window's right
                        // padding. Keep the editor aligned with the preview at all times.
                        let width = ui.available_width();
                        let gutter = if compact { 12.0 } else { 20.0 };
                        ui.set_width(width + gutter);
                        ui.spacing_mut().scroll.bar_width = if compact { 6.0 } else { 8.0 };
                        egui::ScrollArea::vertical()
                            .id_salt(("page", view, self.active, tab))
                            // Without this the content column shrinks to its
                            // widest widget, so right-aligned controls drift.
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.multiply_opacity(travel);
                                let bar_left =
                                    ui.max_rect().right() - ui.spacing().scroll.bar_width;
                                ui.set_width(width);
                                if let Some(height) = scrolling_center {
                                    Self::draw_stage(ui, &cfg_guard, page, blocked, false, height);
                                    ui.add_space(theme::GAP_S);
                                }
                                page_before = Some(cfg_guard.clone());
                                let mut cx = PageCtx {
                                    cfg: &mut cfg_guard,
                                    changed: &mut page_changed,
                                    preview: &mut self.preview,
                                    native_notification_action: &mut self
                                        .native_notification_action,
                                    recording_hotkey: &mut self.recording_hotkey,
                                };
                                // The last card paints down to the cursor, beyond the
                                // final control. Include its padding in the scroll range.
                                Frame::none()
                                    .inner_margin(Margin {
                                        top: 4.,
                                        bottom: 28.,
                                        ..Default::default()
                                    })
                                    .show(ui, |ui| {
                                        ui.set_width(width);
                                        let mut first = true;
                                        for index in part.clone() {
                                            let section = &page.sections[index];
                                            if section.widget().is_some() {
                                                continue;
                                            }
                                            if !first {
                                                ui.add_space(12.0);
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
                                                Self::draw_section(ui, page, section, &mut cx);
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
                                            if section.id == SectionId::Features
                                                && Self::show_feature_badges(ctx, cx.cfg)
                                            {
                                                Self::new_badge(
                                                    ui.painter(),
                                                    heading.rect.left_center()
                                                        + Vec2::new(119., -2.),
                                                );
                                            }
                                            if heading.clicked() {
                                                open = !open;
                                            }
                                            ctx.data_mut(|d| d.insert_temp(open_id, open));
                                            if scroll_to == Some(index) {
                                                ui.scroll_to_rect(heading.rect, Some(Align::TOP));
                                            }
                                            Self::fold(ui, open_id, reveal, |ui| {
                                                ui.add_space(4.0);
                                                Self::draw_section(ui, page, section, &mut cx);
                                            });
                                        }
                                        let content = ui.min_rect();
                                        slots::PAGE_FIT.set(
                                            ui.ctx(),
                                            slots::PageFit {
                                                bar_gap: bar_left - content.right(),
                                                overflow: content.width() - width,
                                            },
                                        );
                                    });
                            });
                    });
            });

        if slots::SWIPE_RECORDING.take(ctx).is_none()
            && Self::editing_swipe_key(self.recording_hotkey)
        {
            self.recording_hotkey = None;
        }
        crate::swipe::side::set_recording(self.recording_hotkey == Some(Self::SWIPE_KEY));
        // Acknowledge each release's switches independently, only once visible.
        match slots::SWIPE_IN_VIEW.take(ctx) {
            Some(true) if self.on_screen && !self.news_open && self.finder.is_none() => {
                slots::NEW_SWIPE.set(ctx, ());
                config_changed |= !cfg_guard.settings_window.window_swipe_seen;
                cfg_guard.settings_window.window_swipe_seen = true;
            }
            None if slots::NEW_SWIPE.take(ctx).is_some() => ctx.request_repaint(),
            _ => {}
        }
        match slots::SWITCHES_IN_VIEW.take(ctx) {
            Some(true) if self.on_screen && !self.news_open && self.finder.is_none() => {
                slots::NEW_SWITCHES.set(ctx, ());
                config_changed |= !cfg_guard.settings_window.dock_features_seen;
                cfg_guard.settings_window.dock_features_seen = true;
            }
            None if slots::NEW_SWITCHES.take(ctx).is_some() => ctx.request_repaint(),
            _ => {}
        }
        if self.active != before {
            self.slide = 0.0;
        }
        if page_changed {
            config_changed = true;
            if let Some(before) = page_before.as_ref().filter(|b| **b != *cfg_guard) {
                if let (Ok(before), Ok(after)) = (
                    serde_json::to_value(before),
                    serde_json::to_value(&*cfg_guard),
                ) {
                    self.history.record(&before, &after, gesture);
                }
            }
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
            screen.left()
                + if compact {
                    COMPACT_SIDEBAR_WIDTH
                } else {
                    SIDEBAR_WIDTH
                },
            screen.y_range(),
            Stroke::new(1.0, theme::divider()),
        );
        frame.rect_stroke(
            screen.shrink(0.5),
            Rounding::same(WINDOW_ROUNDING),
            Stroke::new(1.0, theme::outline()),
        );

        if !ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
            Self::resize_grips(ctx);
        }

        // What's new: a small panel under the bell, opened from the bell or
        // from Preferences.
        if slots::OPEN_NEWS.take(ctx).is_some() {
            controls::close_menu(ctx);
            self.news_open = true;
        }
        if self.news_open && controls::menu_open(ctx) {
            // One panel at a time: a dropdown opened since, so the news steps aside.
            self.news_open = false;
        }
        if !self.news_open {
            // Parked closed, so the next open fades in from nothing.
            motion::animate(
                ctx,
                egui::Id::new("news_open"),
                0.0,
                0.0,
                motion::FEEDBACK,
                false,
            );
        }
        if self.news_open {
            if self.on_screen && cfg_guard.settings_window.news_due() {
                cfg_guard.settings_window.last_news_version = env!("CARGO_PKG_VERSION").into();
                config_changed = true;
            }
            match self.draw_news(ctx, &mut cfg_guard) {
                NewsAction::None => {}
                NewsAction::Close => self.news_open = false,
                NewsAction::Changed => config_changed = true,
                NewsAction::Go(target) => {
                    self.news_open = false;
                    config_changed = true;
                    self.go_to(ctx, &cfg_guard, target);
                }
            }
        }

        if let Some(finder) = self.finder.as_mut() {
            match draw_finder(ctx, finder, &cfg_guard, view) {
                FinderAction::None => {}
                FinderAction::Close => {
                    self.finder = None;
                    ctx.memory_mut(|m| m.surrender_focus(search_id));
                }
                FinderAction::Go(page, section) => {
                    self.finder = None;
                    // The editors must be in view to show the jump.
                    notch_preview::shrink(ctx);
                    self.active = page;
                    if page < notch_pages(view) {
                        self.notch_open = true;
                    }
                    // The newest jump replaces any older one still pending.
                    self.jump = Some((section, ctx.input(|i| i.time)));
                    self.scroll_to = Some(section);
                    sound::offer(ctx, sound::Cue::Click);
                }
            }
        }

        // The request is consumed next frame. Capture the outgoing layout
        // now, after all of its controls have painted.
        let next = slots::SWITCH_VIEW.get(ctx);
        self.view_wave.paint(
            ctx,
            view,
            next,
            self.news_open || self.finder.is_some() || controls::menu_open(ctx),
        );

        // One cue per frame, after every control has had its say. Sound
        // never blocks or fails an edit.
        if let Some(cue) = sound::take(ctx) {
            self.sound.play(cue, std::time::Instant::now());
        }

        let pinned = cfg_guard.settings_window.pinned;
        if self.window_pinned != Some(pinned) {
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if pinned {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            }));
            self.window_pinned = Some(pinned);
        }

        if config_changed {
            // Write first, then report: the config lock is still held, so
            // no other thread can interleave an edit with this save.
            self.save_error = save(&cfg_guard).is_err();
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
        // context directly when it wants the window back. The notch and the
        // Dock ask for a frame when they change a setting shown here. The
        // slow repeat below only covers state with no such signal, such as a
        // monitor being plugged in, and keeps the live readings on the
        // Widgets page coming. In the tray it does not run at all.
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        let page = &pages_for(self.config.read().settings_window.view)[self.active];
        if self.on_screen && !minimized && page.id == PageId::Widgets {
            crate::stats::request_sampling();
        }
        if self.on_screen && !minimized {
            let secs = if page.id == PageId::Widgets { 1 } else { 2 };
            ctx.request_repaint_after(std::time::Duration::from_secs(secs));
        } else if SETTINGS_HWND.load(std::sync::atomic::Ordering::Relaxed) == 0 {
            // eframe hands over the window handle with a frame. Keep asking,
            // slowly, until it has — the tray needs it to restore the window.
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
    Maximize,
    Restore,
}

/// Lucide symbols from the interactive reference, in settings-icons.png atlas order.
fn symbol(p: &egui::Painter, i: usize, center: egui::Pos2, color: Color32) {
    let id = egui::Id::new("settings-icons");
    let handle = p
        .ctx()
        .data(|d| d.get_temp::<egui::TextureHandle>(id))
        .unwrap_or_else(|| {
            let pixels = image::load_from_memory(include_bytes!("../../assets/settings-icons.png"))
                .expect("bundled symbols")
                .into_rgba8();
            let img = egui::ColorImage::from_rgba_unmultiplied(
                [pixels.width() as usize, pixels.height() as usize],
                &pixels,
            );
            let tex = p
                .ctx()
                .load_texture("settings-icons", img, Default::default());
            p.ctx().data_mut(|d| d.insert_temp(id, tex.clone()));
            tex
        });
    let x = i as f32 / 18.;
    p.image(
        handle.id(),
        Rect::from_center_size(center, Vec2::splat(17.)),
        Rect::from_min_max(egui::pos2(x, 0.), egui::pos2(x + 1. / 18., 1.)),
        color,
    );
}

fn paint_bell(p: &egui::Painter, c: egui::Pos2, color: Color32) {
    symbol(p, 14, c, color)
}
fn paint_glyph(p: &egui::Painter, g: Glyph, c: egui::Pos2, color: Color32) {
    match g {
        Glyph::Maximize | Glyph::Restore => {
            let restore = g == Glyph::Restore;
            let size = if restore { 9. } else { 11. };
            let front = Rect::from_center_size(
                c + if restore {
                    Vec2::new(-1.5, 1.5)
                } else {
                    Vec2::ZERO
                },
                Vec2::splat(size),
            );
            let line = Stroke::new(1.2, color);
            p.rect_stroke(front, 1.5, line);
            if restore {
                let back = front.translate(Vec2::new(3., -3.));
                p.add(egui::Shape::line(
                    vec![
                        egui::pos2(back.left(), front.top()),
                        back.left_top(),
                        back.right_top(),
                        back.right_bottom(),
                        egui::pos2(front.right(), back.bottom()),
                    ],
                    line,
                ));
            }
        }
        Glyph::Search => symbol(p, 12, c, color),
        Glyph::Minimize => symbol(p, 16, c, color),
        Glyph::Close => symbol(p, 17, c, color),
    }
}
fn paint_icon(p: &egui::Painter, g: Icon, c: egui::Pos2, color: Color32) {
    symbol(
        p,
        match g {
            Icon::Appearance => 0,
            Icon::Layout => 1,
            Icon::Behaviour => 2,
            Icon::Widgets => 3,
            Icon::Notifications => 4,
            Icon::Monitor => 5,
            Icon::Dock => {
                // A screen's lower edge with a row of icons on it.
                let stroke = Stroke::new(1.35, color);
                let bar = Rect::from_center_size(c + Vec2::new(0., 2.5), Vec2::new(16., 8.));
                p.rect_stroke(bar, 2.5, stroke);
                for x in [-4.5, 0., 4.5] {
                    p.circle_filled(bar.center() + Vec2::new(x, 0.), 1.4, color);
                }
                return;
            }
            Icon::ControlCenter => {
                for sign in [-1., 1.] {
                    let y = c.y + sign * 4.;
                    p.hline(
                        egui::Rangef::new(c.x - 7., c.x + 7.),
                        y,
                        Stroke::new(1.4, color),
                    );
                    p.circle_filled(egui::pos2(c.x - sign * 3., y), 2.4, color);
                }
                return;
            }
            Icon::WindowSwipe => {
                let stroke = Stroke::new(1.35, color);
                p.rect_stroke(Rect::from_center_size(c, Vec2::new(8., 11.)), 1.5, stroke);
                for side in [-1., 1.] {
                    let x = c.x + side * 7.;
                    p.vline(x, egui::Rangef::new(c.y - 3.5, c.y + 3.5), stroke);
                }
                return;
            }
            Icon::Bolt => 6,
            Icon::Gear => 7,
            Icon::Expand => 8,
            Icon::Shrink => 9,
            Icon::Reset => 10,
            Icon::Image => 11,
            Icon::Search => 12,
            Icon::Notch => 13,
        },
        c,
        color,
    )
}

#[cfg(test)]
mod nav_tests {
    use super::finder::search;
    use super::*;

    #[test]
    fn page_indices_match_the_table() {
        for view in [SettingsView::Old, SettingsView::New] {
            let pages = pages_for(view);
            let notch = notch_pages(view);
            assert!(notch > 0);
            assert!(pages[notch..].iter().all(|p| p.feature != Feature::Notch));
            assert_eq!(pages[prefs_page(view)].id, PageId::Preferences);
            assert_eq!(pages[prefs_page(view)].feature, Feature::Settings);
            for (index, page) in pages.iter().enumerate() {
                assert_eq!(page_index(view, page.id), Some(index), "one page per id");
            }
        }
        assert_eq!(notch_pages(SettingsView::Old), 3);
        assert_eq!(notch_pages(SettingsView::New), 5);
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
        let widgets = page_index(SettingsView::Old, PageId::Widgets).unwrap();
        for (p, page) in PAGES.iter().enumerate() {
            for section in page.sections {
                if let Some(kind) = section.widget() {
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
                assert!(page.sections[*first].widget().is_none());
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
