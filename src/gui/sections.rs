//! The sections, each defined once. Both layouts list them, so they edit the
//! same fields with the same limits and side effects.

use super::{SectionId, SettingsApp, SlideKind};

type Section = super::Section;

const fn section(
    id: SectionId,
    title: &'static str,
    keywords: &'static str,
    draw: fn(&mut egui::Ui, &mut super::PageCtx<'_>),
) -> Section {
    Section {
        id,
        title,
        keywords,
        draw,
    }
}

pub const NOTCH_STYLE: Section = section(
    SectionId::NotchStyle,
    "Style",
    "theme surface dark light frosted transparent blurred acrylic glass accent panel \
     colour color font typeface 24-hour clock",
    SettingsApp::tab_notch_style,
);
pub const SHAPE: Section = section(
    SectionId::Shape,
    "Shape",
    "shape roundness rounded corners radius shoulders curve fused bezel outline border \
     hairline sheen highlight shadow depth pill soft sharp classic preset look tech cut \
     chamfer ticks slanted slant trapezoid squircle hud brackets bevel tab handle float \
     floating gap lower down top edge",
    SettingsApp::tab_notch_shape,
);
pub const SURFACE: Section = section(
    SectionId::Surface,
    "Surface",
    "theme surface finish material dark light frosted transparent blurred acrylic glass \
     accent panel colour color",
    SettingsApp::tab_notch_surface,
);
pub const TYPOGRAPHY: Section = section(
    SectionId::Typography,
    "Typography",
    "font typeface text 24-hour clock",
    SettingsApp::tab_notch_type,
);
pub const SPLIT_LAYOUT: Section = section(
    SectionId::SplitLayout,
    "Layout",
    "split pill segments multiple items several faces left right side satellite pods \
     live activities agent claude codex timer calendar media now playing beside notch",
    SettingsApp::tab_notch_layout,
);
pub const EFFECTS: Section = section(
    SectionId::Effects,
    "Border effects",
    "rainbow rgb glass reflection shine sweep breathe glow animation interval continuous \
     loop duration preview aurora comet neon heartbeat fire pill only open panel",
    SettingsApp::tab_notch_effects,
);
pub const SIZE: Section = section(
    SectionId::Size,
    "Size",
    "width height padding spacing collapsed expanded pill panel dimensions",
    SettingsApp::tab_notch_size,
);
pub const POSITION: Section = section(
    SectionId::Position,
    "Position",
    "monitor display screen align left centre center right offset placement",
    SettingsApp::tab_notch_position,
);
pub const NOTCH_BEHAVIOUR: Section = section(
    SectionId::NotchBehaviour,
    "Behaviour",
    "keep above always on top default collapsed face rest",
    SettingsApp::tab_notch_behaviour,
);
pub const CONTROLS: Section = section(
    SectionId::Controls,
    "Controls",
    "open close click hover delay accidental fullscreen full screen game esc escape \
     outside leave collapse grace brush past automatic click through pass through reset scroll wheel pages mouse \
     middle click back forward side button ctrl alt shift trigger keyboard shortcut \
     hotkey global toggle pause right click context menu",
    SettingsApp::tab_notch_controls,
);

pub const WIDGETS: &[Section] = &[
    section(
        SectionId::YourWidgets,
        "Your widgets",
        "widgets features slides order reorder drag arrange show hide on off add remove \
         deck carousel faces media clock usage stats timer calendar shelf clipboard \
         quick toggles",
        SettingsApp::tab_notch_features,
    ),
    section(
        SectionId::Widget(SlideKind::Status),
        "Status",
        "focus heading one line task list on deck todo checklist",
        SettingsApp::tab_slides_status,
    ),
    section(
        SectionId::Widget(SlideKind::Media),
        "Now playing",
        "media music player song video youtube spotify wave equaliser equalizer bars \
         album cover thumbnail timeline size",
        SettingsApp::tab_slides_media,
    ),
    section(
        SectionId::Widget(SlideKind::Shelf),
        "Shelf",
        "shelf pin files folders apps shortcuts scripts bat screenshots downloads recent \
         launcher drop copy",
        SettingsApp::tab_slides_shelf,
    ),
    section(
        SectionId::Widget(SlideKind::Clipboard),
        "Clipboard",
        "clipboard history copy paste text snippets private",
        SettingsApp::tab_slides_clipboard,
    ),
    section(
        SectionId::Widget(SlideKind::Wallpaper),
        "Wallpaper",
        "image picture photo caption crop",
        SettingsApp::tab_slides_wallpaper,
    ),
    section(
        SectionId::Widget(SlideKind::Marquee),
        "Moving text",
        "marquee scrolling text message edit size override",
        SettingsApp::tab_slides_marquee,
    ),
    section(
        SectionId::Widget(SlideKind::Usage),
        "AI usage",
        "claude code codex ai tokens limits accounts profiles sessions",
        SettingsApp::tab_slides_usage,
    ),
    section(
        SectionId::Widget(SlideKind::Stats),
        "Stats",
        "cpu ram memory gpu power battery system usage monitor",
        SettingsApp::page_app_stats,
    ),
    section(
        SectionId::Widget(SlideKind::Timer),
        "Focus timer",
        "pomodoro focus timer break rounds countdown",
        SettingsApp::tab_slides_timer,
    ),
    section(
        SectionId::Widget(SlideKind::Calendar),
        "Calendar",
        "calendar events meetings ical ics google outlook agenda",
        SettingsApp::tab_slides_calendar,
    ),
];

pub const NOTIFICATIONS: &[Section] = &[
    section(
        SectionId::NotifyGeneral,
        "General",
        "enable dynamic notifications alerts toast windows",
        SettingsApp::tab_notif_general,
    ),
    section(
        SectionId::NotifyApps,
        "Apps",
        "allowed apps whitelist antigravity codex claude cursor terminal vs code slack \
         discord program colours colors badge",
        SettingsApp::tab_notif_apps,
    ),
    section(
        SectionId::NotifyAlerts,
        "Alerts",
        "toast duration alert border animation glow drain battery charging low battery \
         charger",
        SettingsApp::tab_notif_alerts,
    ),
    section(
        SectionId::NotifyIntegration,
        "Integration",
        "webhook server port http post test alert clear",
        SettingsApp::tab_notif_integration,
    ),
];

pub const BANNER: &[Section] = &[
    section(
        SectionId::BannerEdges,
        "Edges",
        "edge marquee edges top right bottom left strip thickness clearance margins padding",
        SettingsApp::tab_edge_general,
    ),
    section(
        SectionId::BannerMessage,
        "Message",
        "text message presets spacing repeat gap",
        SettingsApp::tab_edge_message,
    ),
    section(
        SectionId::BannerStyle,
        "Style",
        "font family size bold italic text colour color background",
        SettingsApp::tab_edge_style,
    ),
    section(
        SectionId::BannerMotion,
        "Motion",
        "scroll speed reverse direction still always on top click through",
        SettingsApp::tab_edge_motion,
    ),
];

pub const FLASH: &[Section] = &[
    section(
        SectionId::FlashSchedule,
        "Schedule",
        "flashscreen reminders schedule interval every duration preview monitor always on \
         top click through",
        SettingsApp::tab_flash_general,
    ),
    section(
        SectionId::FlashContent,
        "Content",
        "text image quote what appears message",
        SettingsApp::tab_flash_content,
    ),
    section(
        SectionId::FlashStyle,
        "Style",
        "font type size bold italic colour color shine sweep background backdrop dim",
        SettingsApp::tab_flash_style,
    ),
    section(
        SectionId::FlashAnimation,
        "Animation",
        "animation enter exit fade zoom slide speed",
        SettingsApp::tab_flash_animation,
    ),
];

pub const DOCK: &[Section] = &[
    section(
        SectionId::DockAppearance,
        "Appearance",
        "glass tray clock date network sound start genie hover thumbnail window previews instant quick macdock spacing spacious compact standard tray icons clock text scale font size bottom gap space below lift edge margin opacity roundedness radius background snow christmas taskbar",
        SettingsApp::dock_appearance,
    ),
    section(
        SectionId::DockPins,
        "Pinned items",
        "windows pins shortcuts folders separators taskbar lock unlock drag reorder",
        SettingsApp::dock_pins,
    ),
];

pub const CONTROL_CENTER: &[Section] = &[section(
    SectionId::ControlCenter,
    "Preview",
    "control center centre wifi bluetooth tray notifications brightness sound",
    SettingsApp::control_center_preview,
)];

pub const WINDOW_SWIPE: &[Section] = &[section(
    SectionId::WindowSwipe,
    "Controls",
    "window swipe switch mouse gesture scroll wheel sensitivity speed slow fast shortcut hold key custom alt ctrl shift background transparent tint frosted glass blur solid activation hint",
    SettingsApp::window_swipe_controls,
)];

pub const FEATURES: Section = section(
    SectionId::Features,
    "Features",
    "enable disable on off notch banner edge marquee flash flashscreen show hide dock taskbar control center centre tray quick settings notifications switch windows swipe",
    SettingsApp::tab_settings_features,
);

pub const THEME: Section = section(
    SectionId::Theme,
    "Theme",
    "accent colour color theme glass blur transparency strength frosted opacity \
     background",
    SettingsApp::tab_settings_appearance,
);

pub const GENERAL: Section = section(
    SectionId::General,
    "General",
    "pin always on top float floating window launch on startup sign in autostart boot update updates upgrade version new release download install check",
    SettingsApp::tab_settings_general,
);

pub const ANIMATION: Section = section(
    SectionId::Animation,
    "Animation",
    "frame rate fps refresh rate hz smooth smoothness fluid choppy laggy stutter 60 90 120 \
     144 165 240 monitor screen match custom save battery power laptop",
    SettingsApp::tab_settings_animation,
);

pub const STORAGE: Section = section(
    SectionId::Storage,
    "Storage",
    "settings file path config json copy",
    SettingsApp::tab_prefs_storage,
);

/// Old View's Settings page, in its original order. New View's Preferences
/// page puts General first.
pub const PREFERENCES: &[Section] = &[FEATURES, THEME, GENERAL, ANIMATION, STORAGE];
