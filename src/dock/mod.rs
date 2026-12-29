//! Opt-in Windows taskbar replacement with separate system controls.
mod apps;
mod center;
mod floor;
mod genie;
mod gpu;
pub(crate) use gpu::new_d3d;
mod menu;
mod order;
mod pins;
mod preview;
mod recent;
mod render;
pub(crate) mod stage;
mod status;
mod task;
pub(crate) mod taskbar;
mod usage;
mod watch;
mod work_area;
pub(crate) use apps::window_pid;
pub(crate) use genie::{allowed as preview_allowed, restore};
pub(crate) use watch::note_open;

pub fn prepare_exit() {
    work_area::release();
    genie::reset_transition();
}

use crate::{
    config::AppConfig,
    notch::{shelf, window},
};
use apps::{Item, Worker};
use parking_lot::RwLock;
pub(crate) use render::{sheen, Layer as SwitchPlate};
use render::{Layer, Layout};
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, time::Instant};
use windows::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            Input::KeyboardAndMouse::{ReleaseCapture, SetCapture},
            WindowsAndMessaging::*,
        },
    },
};

/// The Dock's own settings, with the accent and font it takes from the notch.
#[derive(Clone, Debug, Default)]
pub(crate) struct Styled {
    dock: Config,
    look: crate::design::Look,
}
impl Styled {
    fn matches(&self, cfg: &AppConfig) -> bool {
        self.dock == cfg.dock && self.look.matches(&cfg.notch)
    }
}
impl From<&AppConfig> for Styled {
    fn from(cfg: &AppConfig) -> Self {
        Self {
            dock: cfg.dock.clone(),
            look: (&cfg.notch).into(),
        }
    }
}
#[cfg(test)]
impl From<Config> for Styled {
    fn from(dock: Config) -> Self {
        Self {
            dock,
            look: Default::default(),
        }
    }
}
impl std::ops::Deref for Styled {
    type Target = Config;
    fn deref(&self) -> &Config {
        &self.dock
    }
}
impl std::ops::DerefMut for Styled {
    fn deref_mut(&mut self) -> &mut Config {
        &mut self.dock
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GenieMode {
    Instant,
    Quick,
    #[default]
    MacDock,
}
impl GenieMode {
    fn animated(self) -> bool {
        self != Self::Instant
    }
}
fn read_genie<'de, D: serde::Deserializer<'de>>(d: D) -> Result<GenieMode, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Saved {
        Flag(bool),
        Mode(GenieMode),
    }
    Ok(match Saved::deserialize(d)? {
        Saved::Flag(true) => GenieMode::MacDock,
        Saved::Flag(false) => GenieMode::Instant,
        Saved::Mode(mode) => mode,
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Spacing {
    Compact,
    #[default]
    Standard,
    Spacious,
}
impl Spacing {
    fn gap(self) -> f32 {
        match self {
            Self::Compact => 0.12,
            Self::Standard => 0.22,
            Self::Spacious => 0.34,
        }
    }
}

pub const PADDING_MIN: u32 = 4;
pub const PADDING_MAX: u32 = 24;
pub const PADDING_DEFAULT: u32 = 12;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub enabled: bool,
    pub tray: bool,
    #[serde(deserialize_with = "read_genie")]
    pub genie: GenieMode,
    /// Clock and date text, 60–120%.
    pub clock_scale: u32,
    /// Tray symbols and battery text, 60–120%.
    pub icon_scale: u32,
    /// Space between the screen bottom and the Dock and tray, in pixels (0–24).
    /// At 0 the Dock sits on the screen edge.
    pub bottom_gap: u32,
    /// Space above and below the icons, percent of the Dock's height per
    /// side. The Dock keeps its height; the icons shrink or grow to fit.
    pub padding: u32,
    /// The single size control from before the split; read once, never saved.
    #[serde(rename = "tray_scale", skip_serializing)]
    legacy_scale: Option<u32>,
    pub spacing: Spacing,
    pub previews: bool,
    pub size: u32,
    pub opacity: u32,
    pub roundness: u32,
    pub icon_backgrounds: bool,
    pub christmas: bool,
    /// None is an editable separator. The running section isn't persisted.
    pub pins: apps::Pins,
    pub locked: bool,
    /// None takes the next local pin. Paths identify Windows pins without copying them.
    pub mirrored_slots: Vec<Option<String>>,
}
fn explorer() -> String {
    std::env::var("WINDIR")
        .map(|w| format!(r"{w}\explorer.exe"))
        .unwrap_or_else(|_| r"C:\Windows\explorer.exe".into())
}
impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: false,
            tray: true,
            genie: GenieMode::default(),
            clock_scale: 90,
            icon_scale: 90,
            // About the old fixed space under the Dock, so it still floats by default.
            bottom_gap: 10,
            padding: PADDING_DEFAULT,
            legacy_scale: None,
            spacing: Spacing::default(),
            previews: false,
            size: 48,
            opacity: 44,
            roundness: 68,
            icon_backgrounds: false,
            christmas: false,
            pins: vec![Some(explorer())],
            locked: true,
            mirrored_slots: Vec::new(),
        }
    }
}
pub(crate) static OPEN_SETTINGS: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
pub(crate) static SAVE_FAILED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn save_dock(cfg: &AppConfig) {
    // Use Settings' existing retry UI. Keep the write serialized with its edits.
    if cfg.try_save().is_err() {
        SAVE_FAILED.store(true, Ordering::Release);
        OPEN_SETTINGS.store(true, Ordering::Release);
        crate::tray::request_settings_window();
    } else if let Some(ctx) = crate::gui::get_egui_context() {
        ctx.request_repaint();
    }
}
static WINDOWS_PINS: RwLock<Vec<(String, String)>> = RwLock::new(Vec::new());
pub fn windows_pins() -> Vec<(String, String)> {
    WINDOWS_PINS.read().clone()
}
pub fn keep_pin(path: &str) -> Option<String> {
    let saved = pins::keep(path);
    if saved.is_none() {
        unsafe {
            MessageBoxW(None,w!("Venu couldn’t save this shortcut. Check that it still exists on the Windows taskbar and try again."),w!("Keep in Venu"),MB_OK|MB_ICONWARNING);
        }
    }
    saved
}

impl Config {
    /// Carry the old shared size into both new sizes. True when changed.
    pub fn migrate_sizes(&mut self) -> bool {
        let Some(old) = self.legacy_scale.take() else {
            return false;
        };
        self.clock_scale = old;
        self.icon_scale = old;
        true
    }
    pub fn pin(&mut self, path: String) -> bool {
        if path.is_empty()
            || self
                .pins
                .iter()
                .flatten()
                .any(|s| s.eq_ignore_ascii_case(&path))
        {
            return false;
        }
        self.pins.push(Some(path));
        true
    }
}

thread_local! {
    static MOUSE:std::cell::Cell<bool>=const{std::cell::Cell::new(true)};
    static WAKE:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};
}
pub(crate) fn take_input_wake() -> bool {
    WAKE.with(|v| v.replace(false))
}
pub(super) fn mouse_hover() -> bool {
    MOUSE.with(|v| v.get())
}
thread_local! {static WHEEL:std::cell::Cell<isize>=const{std::cell::Cell::new(0)};}
thread_local! {static INPUT:RefCell<Vec<(u32,POINT)>>=const{RefCell::new(Vec::new())};}
thread_local! {static DROPS:RefCell<Vec<String>>=const{RefCell::new(Vec::new())};}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if matches!(
        msg,
        WM_MOUSEMOVE | WM_MOUSEWHEEL | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP
    ) {
        use windows::Win32::UI::Input::*;
        let mut source = INPUT_MESSAGE_SOURCE::default();
        if GetCurrentInputMessageSource(&mut source).is_ok() {
            MOUSE.with(|v| v.set(!matches!(source.deviceType, IMDT_TOUCH | IMDT_PEN)));
        }
        WAKE.with(|v| v.set(true));
    }
    match msg {
        work_area::CALLBACK => {
            if w.0 == windows::Win32::UI::Shell::ABN_POSCHANGED as usize {
                work_area::CHANGED.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            LRESULT(0)
        }
        WM_DROPFILES => {
            use windows::Win32::UI::Shell::{DragFinish, DragQueryFileW, HDROP};
            let drop = HDROP(w.0 as _);
            for i in 0..DragQueryFileW(drop, u32::MAX, None) {
                let mut path = vec![0; DragQueryFileW(drop, i, None) as usize + 1];
                let n = DragQueryFileW(drop, i, Some(&mut path)) as usize;
                if n > 0 {
                    DROPS.with(|paths| {
                        paths
                            .borrow_mut()
                            .push(String::from_utf16_lossy(&path[..n]))
                    });
                }
            }
            DragFinish(drop);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = (w.0 >> 16) as i16;
            WHEEL.with(|v| v.set(v.get() - delta.signum() as isize));
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | WM_CAPTURECHANGED => {
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            INPUT.with(|q| q.borrow_mut().push((msg, p)));
            if msg == WM_LBUTTONDOWN {
                SetCapture(hwnd);
            }
            if msg == WM_LBUTTONUP {
                let _ = ReleaseCapture();
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

use std::sync::atomic::{AtomicBool, Ordering};
static CENTER_ENABLED: AtomicBool = AtomicBool::new(false);
static CENTER_REQUESTED: AtomicBool = AtomicBool::new(false);
pub fn center_enabled() -> bool {
    CENTER_ENABLED.load(Ordering::Relaxed)
}
pub fn request_center() {
    CENTER_REQUESTED.store(true, Ordering::Release);
}

// The standalone drawer must never create a Dock, reserve space or touch Explorer.
#[derive(Default)]
pub struct Manager {
    standalone: center::Drawer,
    dock: Option<Dock>,
    retry: Option<Instant>,
}
impl Manager {
    pub fn tick(&mut self, shared: &RwLock<AppConfig>, dt: f32) -> Option<u32> {
        let cfg = shared.read();
        CENTER_ENABLED.store(cfg.control_center, Ordering::Relaxed);
        if !cfg.control_center {
            CENTER_REQUESTED.store(false, Ordering::Release);
            if let Some(dock) = &mut self.dock {
                dock.drawer.clear();
            }
        }
        if cfg.dock.enabled || !cfg.control_center {
            self.standalone.clear();
        }
        if !cfg.dock.enabled {
            watch::discard_open();
            if self.dock.take().is_some() {
                WINDOWS_PINS.write().clear();
                stage::publish(&[], Default::default());
                INPUT.with(|q| q.borrow_mut().clear());
                WHEEL.with(|v| v.set(0));
            }
            if cfg.control_center {
                return unsafe { self.standalone.tick_standalone(&cfg) };
            }
            return None;
        }
        if self.dock.is_none() {
            if self.retry.is_some_and(|t| t.elapsed().as_secs() < 5) {
                return None;
            }
            self.dock = unsafe { Dock::new().ok() };
            self.retry = self.dock.is_none().then(Instant::now);
        }
        let dock = self.dock.as_mut()?;
        let index = cfg.notch.monitor_index;
        if !dock.cfg.matches(&cfg) || dock.index != index {
            dock.dirty = true;
            if dock.cfg.roundness != cfg.dock.roundness
                || dock.cfg.opacity != cfg.dock.opacity
                || !dock.cfg.look.matches(&cfg.notch)
            {
                dock.tray = None;
            }
            if dock.cfg.genie != cfg.dock.genie {
                dock.genie = Default::default();
            }
            dock.cfg = Styled::from(&*cfg);
            dock.index = index;
            dock.refresh = None;
            dock.press = None;
            dock.drag = None;
            unsafe {
                windows::Win32::UI::Shell::DragAcceptFiles(dock.layer.hwnd, !dock.cfg.locked);
            }
            dock.drawer.clear();
            dock.popup = None;
            dock.preview.clear();
            dock.genie.mode = dock.cfg.genie;
        }
        drop(cfg);
        let hz = crate::frame_rate::target_fps(&shared.read());
        // A settled Dock may have slept for 32 ms. The new hover only
        // started this frame, so don't apply the entire sleep to its lift.
        let step = if dock.settled {
            dt.min(1. / hz as f32)
        } else {
            dt
        };
        unsafe { dock.tick(shared, step) }.then_some(hz)
    }
}
struct Dock {
    guard: taskbar::Guard,
    reservation: work_area::Reservation,
    layer: Layer,
    floor: Option<floor::Floor>,
    tray: Option<status::Panel>,
    drawer: center::Drawer,
    icons: status::Indicators,
    slots: RECT,
    last_front: HWND,
    hover_front: Option<HWND>,
    // Windows most recently brought forward, newest first. A plain icon
    // click returns to the one used last instead of the first in the list.
    used: Vec<isize>,
    settled: bool,
    last_pointer: POINT,
    applied: apps::Pins,
    worker: Worker,
    waiting: bool,
    /// Windows asked to close from the menu, watched so the Dock updates the
    /// moment they go instead of at its next regular check.
    closing: Vec<(isize, Instant)>,
    stale: bool,
    cfg: Styled,
    index: usize,
    area: RECT,
    scale: f32,
    items: Vec<Item>,
    lifts: Vec<f32>,
    layout: Option<Layout>,
    dirty: bool,
    hidden: bool,
    reduced: bool,
    system_reduced: bool,
    refresh: Option<Instant>,
    press: Option<(usize, POINT)>,
    drag: Option<order::Drag>,
    running_order: Vec<String>,
    popup: Option<menu::Popup>,
    /// A menu shrinking back into its icon while another one opens.
    leaving: Option<menu::Popup>,
    preview: preview::Preview,
    last_input: u32,
    left_down: bool,
    pointer_action: bool,
    selected: Option<usize>,
    genie: genie::Genie,
    watch: watch::Watch,
}

/// Whether the Dock hides for the window in front. A full-screen app hides it.
/// A window that is also always on top, like a screenshot tool, covers the Dock
/// without help, so nothing changes until it closes. Hiding there made the Dock
/// blink out after every screenshot.
/// Stop watching windows that have gone, and say whether any did. An app may
/// stay open to ask about unsaved work, so give up on it after a while.
fn any_closed(
    closing: &mut Vec<(isize, Instant)>,
    now: Instant,
    open: impl Fn(isize) -> bool,
) -> bool {
    let count = closing.len();
    closing.retain(|&(id, _)| open(id));
    let gone = closing.len() != count;
    closing.retain(|(_, asked)| now.saturating_duration_since(*asked).as_secs() < 30);
    gone
}

fn hides(fills_screen: bool, covers: bool, hidden: bool) -> bool {
    if covers {
        hidden
    } else {
        fills_screen
    }
}

impl Dock {
    unsafe fn new() -> windows::core::Result<Self> {
        INPUT.with(|q| q.borrow_mut().clear());
        Ok(Self {
            guard: Default::default(),
            reservation: Default::default(),
            layer: Layer::new(false)?,
            floor: None,
            tray: None,
            drawer: Default::default(),
            icons: Default::default(),
            slots: Default::default(),
            last_front: HWND::default(),
            hover_front: None,
            used: Vec::new(),
            settled: false,
            last_pointer: POINT::default(),
            applied: Vec::new(),
            worker: Worker::new(),
            waiting: false,
            closing: Vec::new(),
            stale: false,
            cfg: Styled::default(),
            index: 0,
            area: Default::default(),
            scale: 1.,
            items: vec![],
            lifts: vec![],
            layout: None,
            dirty: true,
            hidden: false,
            reduced: false,
            system_reduced: false,
            refresh: None,
            press: None,
            drag: None,
            running_order: Vec::new(),
            popup: None,
            leaving: None,
            preview: Default::default(),
            last_input: 0,
            left_down: false,
            pointer_action: false,
            selected: None,
            genie: Default::default(),
            watch: Default::default(),
        })
    }

    unsafe fn refresh(&mut self) {
        self.refresh = Some(Instant::now());
        self.guard.refresh();
        self.system_reduced = crate::gui::motion::system_reduced();
        let monitors = window::monitor_rects();
        if let Some(r) = monitors.get(self.index).or(monitors.first()) {
            let monitor = MonitorFromRect(r, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let (mut x, mut y) = (96, 96);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            if GetMonitorInfoW(monitor, &mut info).as_bool() {
                let scale = x as f32 / 96.;
                let area = self.reservation.area(
                    self.layer.hwnd,
                    info,
                    self.cfg.size,
                    self.cfg.bottom_gap,
                    scale,
                );
                let flush = area.bottom >= info.rcMonitor.bottom;
                if flush != self.layer.flush {
                    self.layer.flush = flush;
                    self.layer.invalidate();
                    self.dirty = true;
                }
                if self.area != area || self.scale != scale {
                    self.drawer.clear();
                    self.area = area;
                    self.scale = scale;
                    self.dirty = true;
                }
            }
        }
        let hide = hides(
            window::foreground_fills_monitor(self.layer.hwnd),
            window::cover_in_front(self.layer.hwnd),
            self.hidden,
        );
        if hide != self.hidden {
            self.hidden = hide;
            self.dirty = true;
            if hide {
                self.preview.clear();
                self.layer.hide();
                self.popup = None;
                self.leaving = None;
                self.press = None;
                self.drag = None;
            }
        }
        if hide {
            if let Some(floor) = &mut self.floor {
                floor.hide();
            }
        } else {
            if self.floor.is_none() {
                self.floor = floor::Floor::new().ok();
            }
            if let Some(floor) = &mut self.floor {
                let below = match &self.tray {
                    Some(tray) => floor::lower(self.layer.lowest(), tray.lowest()),
                    None => self.layer.lowest(),
                };
                floor.show(self.reservation.strip(), below);
            }
        }
        let front = GetForegroundWindow();
        if self.last_front != front {
            self.last_front = front;
            self.dirty = true;
            if !front.is_invalid() && !IsIconic(front).as_bool() {
                self.note_used(front);
            }
        }

        if !self.waiting && !hide {
            self.waiting = self
                .worker
                .request
                .send((self.cfg.pins.clone(), self.cfg.tray))
                .is_ok();
        }
    }

    unsafe fn tick(&mut self, shared: &RwLock<AppConfig>, dt: f32) -> bool {
        if self.refresh.is_none_or(|r| r.elapsed().as_millis() > 850) {
            self.refresh();
        }
        let reduced = self.system_reduced || shared.read().settings_window.reduce_motion;
        if self.reduced != reduced {
            self.drawer.clear();
            self.reduced = reduced;
            self.dirty = true;
            self.popup = None;
        }
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        if window::cover_in_front(self.layer.hwnd) {
            // The pointer belongs to the window on top. Reacting to it would
            // raise the Dock over a screenshot in progress.
            p = POINT {
                x: -32000,
                y: -32000,
            };
        }
        self.tick_at(shared, dt, p)
    }

    unsafe fn tick_at(&mut self, shared: &RwLock<AppConfig>, dt: f32, p: POINT) -> bool {
        // External window events have no input source. Require a recent
        // pointer action, and clear it on keyboard input without a click.
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO, VK_LBUTTON,
        };
        let mut last = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            ..Default::default()
        };
        let down = GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0;
        if GetLastInputInfo(&mut last).as_bool() && last.dwTime != self.last_input {
            self.pointer_action = down || self.left_down;
            self.last_input = last.dwTime;
        }
        self.left_down = down;
        let enabled = self.cfg.genie.animated() && !self.hidden && !self.reduced;
        let front = if enabled {
            GetForegroundWindow()
        } else {
            HWND::default()
        };
        if let Some((hwnd, origin)) =
            self.watch
                .poll(enabled, front, &self.items, self.layout.as_ref())
        {
            self.genie.reveal(hwnd, origin);
        }
        let anim = self.genie.tick(enabled, front, |hwnd| {
            if !self.pointer_action && IsIconic(hwnd).as_bool() {
                return None;
            }
            let l = self.layout.as_ref()?;
            let i = self
                .items
                .iter()
                .position(|item| item.windows.contains(&(hwnd.0 as isize)))?;
            Some(Self::icon_rect(l, i))
        });
        let paths = DROPS.with(|q| std::mem::take(&mut *q.borrow_mut()));
        if !self.cfg.locked && !paths.is_empty() {
            self.edit(shared, |cfg| {
                for path in paths {
                    cfg.pin(path);
                }
            });
        }

        let mut rebuild = false;
        if self.press.is_none() {
            if let Ok((pins, mut items, icons)) = self.worker.result.try_recv() {
                if pins == self.cfg.pins {
                    order::arrange(
                        &mut items,
                        &self.cfg.mirrored_slots,
                        &mut self.running_order,
                    );
                }
                self.icons = icons;
                if pins == self.cfg.pins {
                    stage::publish(&items, icons);
                }
                self.waiting = false;
                if pins != self.cfg.pins {
                    self.refresh = None;
                } else if items.len() != self.items.len()
                    || !items.iter().zip(&self.items).all(|(a, b)| a.same(b))
                {
                    self.popup = None;
                    rebuild = true;
                    self.applied = pins;
                    *WINDOWS_PINS.write() = items
                        .iter()
                        .filter(|it| it.system)
                        .map(|it| (it.path.clone(), it.name.clone()))
                        .collect();
                    // Keep an unrelated window opening or closing from resetting hover.
                    self.lifts = items
                        .iter()
                        .map(|item| {
                            self.items
                                .iter()
                                .position(|old| old.path == item.path && old.pin == item.pin)
                                .and_then(|i| self.lifts.get(i))
                                .copied()
                                .unwrap_or_default()
                        })
                        .collect();
                    self.items = items;
                    self.selected = None;
                    self.layer.invalidate();
                    self.dirty = true;
                }
            }
        }
        if !self.closing.is_empty() {
            let settings = crate::gui::find_settings_hwnd();
            self.stale |= any_closed(&mut self.closing, Instant::now(), |id| unsafe {
                apps::window_pid(HWND(id as _), settings).is_some()
            });
        }
        // A list requested before the window went could still show it, so wait
        // for that one and ask again.
        if self.stale && !self.waiting && !self.hidden {
            self.stale = false;
            self.refresh();
        }
        let mut slots = self.area;
        if self.cfg.tray && !self.hidden && self.area.right > self.area.left {
            if self.tray.is_none() {
                self.tray = status::Panel::new().ok();
            }
            if let Some(panel) = &mut self.tray {
                let mut view = status::View::new(
                    self.area,
                    self.scale,
                    &self.cfg,
                    self.icons,
                    shared.read().notch.clock_24h,
                );
                view.flush = self.layer.flush;
                slots = view.fit(self.area, self.scale, &self.cfg, &self.items);
                let _ = panel.update(view, &self.cfg, p);
            }
        } else {
            self.tray = None;
            if self.hidden {
                self.drawer.clear();
            }
        }
        if slots != self.slots {
            self.slots = slots;
            rebuild = true;
            self.dirty = true;
        }
        let input = INPUT.with(|q| std::mem::take(&mut *q.borrow_mut()));
        if self.hidden || self.items.is_empty() || self.area.right <= self.area.left {
            self.hover_front = None;
            self.preview.clear();
            self.layout = None;
            if self.dirty {
                self.layer.hide();
                self.dirty = false;
            }
            return anim;
        }
        if rebuild || self.layout.is_none() {
            self.layout = Some(Layout::new(
                &self.items,
                self.slots,
                self.cfg.size.clamp(32, 72) as f32,
                self.scale,
                self.cfg.spacing,
                &self.lifts,
                self.cfg.padding,
            ));
        }
        let wheel = WHEEL.with(|v| v.replace(0));
        if let Some(menu) = &mut self.popup {
            if wheel != 0 && menu.contains(p) {
                menu.scroll(wheel);
            }
        }
        if wheel != 0 && self.preview.contains(p) {
            self.preview.scroll(wheel);
        }
        let use_center = shared.read().control_center;
        if use_center && CENTER_REQUESTED.swap(false, Ordering::AcqRel) {
            self.popup = None;
            self.preview.clear();
            let area = RECT {
                bottom: self
                    .tray
                    .as_ref()
                    .and_then(|v| v.top())
                    .unwrap_or(self.area.bottom),
                ..self.area
            };
            self.drawer
                .open(status::Control::Quick, area, self.scale, self.reduced);
        }
        for (msg, pos) in input {
            // A release can be delivered over a menu, preview or a different
            // window. Capture loss always ends the original press.
            if msg == WM_CAPTURECHANGED {
                self.dirty |= self.press.take().is_some();
                self.drag = None;
                continue;
            }
            if self.press.is_none() {
                if self.drawer.input(msg, pos) {
                    continue;
                }
                if let Some(panel) = &mut self.tray {
                    let (handled, click) = panel.input(msg, pos);
                    if let Some(tab) = click {
                        let area = RECT {
                            bottom: panel.top().unwrap_or(self.area.bottom),
                            ..self.area
                        };
                        self.preview.clear();
                        if use_center {
                            self.drawer.open(tab, area, self.scale, self.reduced);
                        } else {
                            tab.open();
                        }
                    }
                    if handled {
                        self.popup = None;
                        self.dirty = true;
                        continue;
                    }
                }
            }
            if self.press.is_none() && self.preview.contains(pos) {
                if msg == WM_LBUTTONUP {
                    if let Some((h, i)) = self.preview.pick(pos) {
                        self.preview.clear();
                        self.focus(h, i);
                    }
                    self.dirty = true;
                }
                continue;
            }
            if let Some(menu) = &mut self.popup {
                if menu.contains(pos) {
                    if msg == WM_LBUTTONDOWN {
                        menu.down(pos);
                    }
                    if msg == WM_LBUTTONUP {
                        if let Some(action) = menu.up(pos) {
                            let mut menu = self.popup.take().unwrap();
                            menu.close_menu();
                            self.dispatch(shared, &menu, action);
                            self.popup = Some(menu);
                            self.dirty = true;
                        }
                    }
                    continue;
                }
            }
            let Some(layout) = &self.layout else { continue };
            let hit = layout.hit(pos);
            self.dirty = true;
            match msg {
                WM_LBUTTONDOWN => {
                    if let Some(mut menu) = self.popup.take() {
                        menu.close_menu();
                        self.leaving = Some(menu);
                    }
                    self.drag = None;
                    self.press = hit.map(|i| (i, pos));
                }
                WM_LBUTTONUP => {
                    if let Some((i, from)) = self.press.take() {
                        if self.drag.take().is_some() || order::moved(from, pos) {
                            if let Some(j) = hit {
                                self.reorder(shared, i, j);
                            }
                        } else if hit == Some(i) || (from.x == pos.x && from.y == pos.y) {
                            if let Some(menu) = &mut self.popup {
                                menu.close_menu();
                            }
                            self.activate(i);
                        }
                    }
                }
                WM_RBUTTONUP if self.press.is_none() => self.show_menu(hit, pos),
                _ => {
                    self.press = None;
                    self.drag = None;
                }
            }
        }
        if let Some(old) = &mut self.leaving {
            if old.update(p, &self.cfg).is_err() || !old.moving {
                self.leaving = None;
            }
        }
        let leaving = self.leaving.is_some();
        let drawer_moving = self.drawer.is_open()
            && self.drawer.update(
                p,
                wheel,
                self.tray
                    .as_ref()
                    .map_or(HWND::default(), |panel| panel.hwnd()),
                self.icons.battery,
                shared.read().notch.clock_24h,
                &self.cfg,
            );
        let anim = anim || leaving || drawer_moving;
        if let Some(menu) = &mut self.popup {
            if !menu.active(p, self.layer.hwnd) {
                menu.close_menu();
            }
            if menu.update(p, &self.cfg).is_ok() && (!menu.closing || menu.moving) {
                return anim || menu.moving || leaving;
            }
            self.popup = None;
            self.dirty = true;
        }
        if let (Some((i, origin)), Some(layout)) = (self.press, &self.layout) {
            if !self.cfg.locked
                && order::can_move(&self.items, i, i)
                && (self.drag.is_some() || order::moved(origin, p))
            {
                self.preview.clear();
                let drag = self.drag.get_or_insert_with(Default::default);
                if drag.settled && self.last_pointer == p && !self.dirty {
                    return anim;
                }
                self.last_pointer = p;
                let mut frame = layout.clone();
                let target = layout
                    .hit(p)
                    .filter(|&j| order::can_move(&self.items, i, j))
                    .unwrap_or(i);
                drag.position(
                    &mut frame,
                    i,
                    target,
                    p.x - origin.x,
                    if self.reduced || !mouse_hover() {
                        None
                    } else {
                        Some(dt)
                    },
                );
                if self
                    .layer
                    .draw(&frame, &self.items, &self.cfg, None, None)
                    .is_ok()
                {
                    let _ = self.layer.present(frame.at, frame.size);
                }
                self.dirty = false;
                return anim || !drag.settled;
            }
        }
        let hit = self
            .layout
            .as_ref()
            .and_then(|l| l.hit(p))
            .filter(|_| mouse_hover());
        // The preview row and its icon count as one hover: the icon stays
        // magnified while the pointer is on the row.
        let held = self
            .preview
            .holding(p, &self.items)
            .filter(|_| hit.is_none() && mouse_hover());
        let focused = hit.is_some() || held.is_some();
        // Windows can place an app above the registered taskbar even while
        // WS_EX_TOPMOST is set. Restore the plate's order before the first
        // lift and on app switches, even when the pointer hasn't moved.
        let hover_front = (focused && !self.reduced).then(|| {
            if enabled {
                front
            } else {
                GetForegroundWindow()
            }
        });
        if self.hover_front != hover_front {
            self.hover_front = hover_front;
            if hover_front.is_some() {
                let _ = SetWindowPos(
                    self.layer.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                );
                self.layer.raised();
            }
        }
        let slot = hit
            .or(held)
            .filter(|_| self.cfg.previews && self.press.is_none());
        self.dirty |= self.preview.tick(
            slot,
            &self.items,
            self.layout.as_ref(),
            self.area,
            &self.cfg,
            &self.genie,
            p,
        );
        let anim = anim || self.preview.lingering();
        if self.settled && !self.dirty && self.last_pointer == p && self.press.is_none() {
            return anim;
        }
        self.last_pointer = p;
        if hit.is_none() && held.is_none() && self.selected.is_none() && self.settled && !self.dirty
        {
            return anim;
        }

        let base = self.cfg.size.clamp(32, 72) as f32;
        let resting = Layout::new(
            &self.items,
            self.slots,
            base,
            self.scale,
            self.cfg.spacing,
            &[],
            self.cfg.padding,
        );
        let mut moving = false;
        // On the row, magnify as if the pointer were at the icon's centre.
        let focus_x = match held {
            Some(k) if k < resting.rects.len() => {
                let r = resting.rects[k];
                (r.left + r.right) * 0.5
            }
            _ => (p.x - resting.at.x) as f32,
        };
        let (changed, in_flight) = resting.advance_lifts(
            &self.items,
            &mut self.lifts,
            focused.then_some(focus_x),
            dt,
            self.reduced || !mouse_hover(),
        );
        self.dirty |= changed;
        moving |= in_flight;
        if self.dirty || self.selected != hit {
            let layout = Layout::new(
                &self.items,
                self.slots,
                base,
                self.scale,
                self.cfg.spacing,
                &self.lifts,
                self.cfg.padding,
            );
            self.selected = layout.hit(p).filter(|_| mouse_hover());
            if self
                .layer
                .draw(
                    &layout,
                    &self.items,
                    &self.cfg,
                    self.selected.filter(|_| !self.preview.visible()),
                    self.press.map(|v| v.0),
                )
                .is_ok()
            {
                let _ = self.layer.present(layout.at, layout.size);
                self.layout = Some(layout);
            }
            self.dirty = false;
        }
        self.settled = !moving;
        moving || anim || self.press.is_some()
    }

    fn edit(&mut self, shared: &RwLock<AppConfig>, change: impl FnOnce(&mut Config)) {
        let mut cfg = shared.write();
        if cfg.dock.pins == self.applied {
            change(&mut cfg.dock);
            save_dock(&cfg);
        }
    }

    unsafe fn activate(&mut self, i: usize) {
        let item = &self.items[i];
        if item.is_start() {
            status::start();
            return;
        }
        if item.divider() {
            return;
        }
        let front = GetForegroundWindow();
        let used = &self.used;
        let windows = item
            .windows
            .iter()
            .map(|&h| HWND(h as _))
            .filter(|&h| IsWindow(h).as_bool());
        let Some(h) = windows.min_by_key(|&h| {
            let rank = used.iter().position(|&u| u == h.0 as isize);
            (
                h != front,
                rank.unwrap_or(usize::MAX),
                !IsIconic(h).as_bool(),
            )
        }) else {
            shelf::open(&item.path);
            return;
        };
        self.note_used(h);
        let target = Self::icon_rect(self.layout.as_ref().unwrap(), i);
        self.genie
            .click(h, target, self.cfg.genie.animated() && !self.reduced);
    }
    /// Bring one window of the app at `i` forward, picked from its previews.
    unsafe fn focus(&mut self, h: HWND, i: usize) {
        if !IsWindow(h).as_bool() || (GetForegroundWindow() == h && !IsIconic(h).as_bool()) {
            return;
        }
        let Some(layout) = self.layout.as_ref().filter(|l| i < l.rects.len()) else {
            return;
        };
        let target = Self::icon_rect(layout, i);
        self.note_used(h);
        self.genie
            .click(h, target, self.cfg.genie.animated() && !self.reduced);
    }
    fn note_used(&mut self, h: HWND) {
        let id = h.0 as isize;
        self.used.retain(|&u| u != id);
        self.used.insert(0, id);
        self.used.truncate(64);
    }
    fn icon_rect(l: &Layout, i: usize) -> RECT {
        let r = l.rects[i];
        RECT {
            left: l.at.x + r.left as i32,
            top: l.at.y + r.top as i32,
            right: l.at.x + r.right as i32,
            bottom: l.at.y + r.bottom as i32,
        }
    }
    unsafe fn show_menu(&mut self, hit: Option<usize>, pos: POINT) {
        let Some(layout) = self.layout.as_ref() else {
            return;
        };
        self.preview.clear();
        if let Some(menu) = self.popup.as_mut().filter(|m| m.index == hit) {
            menu.toggle();
            return;
        }
        if let Some(mut old) = self.popup.take() {
            old.close_menu();
            self.leaving = Some(old);
        }
        let x = hit.map_or(pos.x, |i| {
            let icon = Self::icon_rect(layout, i);
            (icon.left + icon.right) / 2
        });
        let top = layout
            .rects
            .iter()
            .map(|r| r.top)
            .fold(layout.plate.top, f32::min);
        let anchor = POINT {
            x,
            y: layout.at.y + top as i32 - (7. * self.scale) as i32,
        };
        // Keep the slots still and remove the tooltip while the menu is open.
        if self
            .layer
            .draw(layout, &self.items, &self.cfg, None, None)
            .is_ok()
        {
            let _ = self.layer.present(layout.at, layout.size);
        }
        self.popup = menu::Popup::new(
            hit.map(|i| &self.items[i]),
            hit,
            anchor,
            self.area,
            self.scale,
            self.reduced,
            self.cfg.locked,
        )
        .ok();
    }
    unsafe fn dispatch(
        &mut self,
        shared: &RwLock<AppConfig>,
        popup: &menu::Popup,
        action: menu::Action,
    ) {
        use menu::Action::*;
        let hit = popup.index;
        let item = hit.map(|i| &self.items[i]);
        let pin = item.and_then(|it| it.pin);
        match action {
            Direct => {
                if let Some(i) = hit {
                    self.activate(i);
                }
            }
            New => {
                if let Some(app) = item {
                    shelf::open(&app.path);
                }
            }
            File(path) => shelf::open(&path),
            Reveal => {
                if let Some(app) = item {
                    shelf::reveal(&app.path);
                }
            }
            Unpin => {
                if let Some(i) = pin {
                    self.edit(shared, |d| {
                        d.remove_pin(i);
                    });
                }
            }
            Pin => {
                if let Some(app) = item {
                    let path = if app.system {
                        let Some(p) = keep_pin(&app.path) else { return };
                        p
                    } else {
                        app.path.clone()
                    };
                    self.edit(shared, |d| {
                        d.pin(path);
                    });
                }
            }
            Separator => self.edit(shared, |d| d.insert_separator(pin)),
            ToggleLock => {
                let mut cfg = shared.write();
                cfg.dock.locked = !self.cfg.locked;
                save_dock(&cfg);
            }
            Settings => {
                OPEN_SETTINGS.store(true, std::sync::atomic::Ordering::Release);
                crate::tray::request_settings_window();
            }
            Window(id) if popup.valid(id) => {
                if let (Some(i), Some(layout)) = (hit, &self.layout) {
                    let h = HWND(id as _);
                    if h != GetForegroundWindow() {
                        let target = Self::icon_rect(layout, i);
                        self.note_used(h);
                        self.genie
                            .click(h, target, self.cfg.genie.animated() && !self.reduced);
                    }
                }
            }
            Close(id) => {
                popup.close(id);
                self.closing.push((id, Instant::now()));
            }
            ExitVenu => popup.exit_venu(),
            EndTask => {
                popup.end_task();
                let now = Instant::now();
                self.closing.extend(popup.windows().map(|id| (id, now)));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
