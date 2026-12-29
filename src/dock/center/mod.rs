//! One non-activating drawer above the selected monitor's status panel.
mod devices;
mod paint;
mod sample;
pub(crate) use sample::Sample;
mod tray;
#[cfg(test)]
pub(super) use tray::test_owner;

use super::{menu, status::Control, task, Layer, Styled};
use crate::design::{self, slider};
use crate::{
    gui::motion::{Bezier, Policy, Tween, GLIDE, TABS_SECS},
    notch::{media::MediaWatcher, notify, shelf},
};
use devices::{Job, Update, Worker};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use windows::{
    core::Result,
    Win32::{
        Foundation::*,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

const WIDTH: f32 = 380.;
const HEIGHT: f32 = 550.;
const CURVE: Bezier = Bezier::new(0.32, 0.72, 0., 1.);

fn tab_index(tab: Control) -> f32 {
    match tab {
        Control::Quick => 0.,
        Control::Tray => 1.,
        Control::Clock => 2.,
    }
}

#[derive(Copy, Clone, PartialEq, Debug)]
pub(super) enum Action {
    Tab(Control),
    Close,
    Native(Control),
    Settings(&'static str),
    Wifi,
    Refresh,
    Network(usize),
    Bluetooth,
    Volume,
    Brightness,
    Mute,
    Media(i32),
    Icon(usize),
    AppMenu(usize),
    WindowsMenu(usize),
    Task(usize, task::Command),
    Venu(usize),
    Page(i32),
    Month(i32),
    Dismiss(u64),
    Read(u64),
}
#[derive(Default)]
struct State {
    sample_alerts: Option<Vec<notify::Notification>>,
    loading_sound: bool,
    loading_brightness: bool,
    loading_bluetooth: bool,
    tray_requested: bool,
    tray_status: Option<&'static str>,
    h24: bool,
    sound: Option<(u32, bool)>,
    brightness: Option<u32>,
    bluetooth: Option<bool>,
    networks: Option<Vec<devices::Network>>,
    joining: Option<String>,
    join_failed: bool,
    switching: bool,
    icons: Option<Vec<tray::Entry>>,
    battery: Option<u8>,
}
#[derive(Clone, Copy)]
struct Spot {
    action: Action,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}
impl Spot {
    fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    fn percent(self, x: f32) -> u32 {
        // The knob stays inside the track, so its centre covers a little less.
        ((x - self.x - slider::KNOB) * 100. / (self.w - 2. * slider::KNOB))
            .round()
            .clamp(0., 100.) as u32
    }
}
struct Center {
    layer: Layer,
    menu: Option<menu::Popup>,
    at: POINT,
    size: SIZE,
    scale: f32,
    offset: i32,
    front: HWND,
    phase: Tween,
    indicator: Tween,
    indicator_pos: f32,
    start: Instant,
    reduced: bool,
    closing: bool,
    dirty: bool,
    moving: bool,
    tab: Control,
    wifi: bool,
    scroll: usize,
    limit: usize,
    month: i32,
    detail: Option<u64>,
    spots: Vec<Spot>,
    hover: Option<Action>,
    pressed: Option<Spot>,
    state: State,
    worker: Option<Worker>,
    media: Option<Arc<MediaWatcher>>,
    revision: u64,
    next_refresh: Option<(Instant, u8)>,
}

#[derive(Default)]
pub(super) struct Drawer(Option<Center>);
impl Drawer {
    pub(super) unsafe fn tick_standalone(&mut self, cfg: &crate::config::AppConfig) -> Option<u32> {
        use windows::Win32::{
            Graphics::Gdi::*,
            System::Power::*,
            UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        };
        if super::CENTER_REQUESTED.swap(false, super::Ordering::AcqRel) {
            let monitors = super::window::monitor_rects();
            let r = monitors.get(cfg.notch.monitor_index).or(monitors.first())?;
            let monitor = MonitorFromRect(r, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !GetMonitorInfoW(monitor, &mut info).as_bool() {
                return None;
            }
            let (mut x, mut y) = (96, 96);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            self.open(
                Control::Quick,
                info.rcWork,
                x as f32 / 96.,
                cfg.settings_window.reduce_motion || crate::gui::motion::system_reduced(),
            );
        }
        if !self.is_open() {
            return None;
        }
        for (msg, pos) in super::INPUT.with(|q| std::mem::take(&mut *q.borrow_mut())) {
            self.input(msg, pos);
        }
        let wheel = super::WHEEL.with(|v| v.replace(0));
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let mut power = SYSTEM_POWER_STATUS::default();
        let battery = (GetSystemPowerStatus(&mut power).is_ok()
            && power.BatteryFlag & 128 == 0
            && power.BatteryLifePercent <= 100)
            .then_some(power.BatteryLifePercent);
        self.update(
            p,
            wheel,
            HWND::default(),
            battery,
            cfg.notch.clock_24h,
            &cfg.into(),
        )
        .then(|| crate::frame_rate::target_fps(cfg))
    }
    pub fn is_open(&self) -> bool {
        self.0.is_some()
    }
    pub fn clear(&mut self) {
        self.0 = None;
    }
    pub unsafe fn open(&mut self, tab: Control, area: RECT, scale: f32, reduced: bool) {
        if let Some(panel) = &mut self.0 {
            if panel.tab == tab && !panel.closing {
                panel.close();
                return;
            }
            panel.select(tab);
            panel.transition(true);
            return;
        }
        match Center::new(tab, area, scale, reduced) {
            Ok(mut panel) => {
                panel.select(tab);
                panel.transition(true);
                self.0 = Some(panel);
            }
            Err(_) => tab.open(),
        }
    }
    pub fn input(&mut self, msg: u32, pos: POINT) -> bool {
        self.0.as_mut().is_some_and(|d| d.input(msg, pos))
    }
    pub unsafe fn update(
        &mut self,
        p: POINT,
        wheel: isize,
        tray: HWND,
        battery: Option<u8>,
        h24: bool,
        cfg: &Styled,
    ) -> bool {
        let Some(d) = &mut self.0 else { return false };
        let tab = d.tab;
        d.dirty |= d.state.h24 != h24;
        d.state.h24 = h24;
        match d.update(p, wheel, tray, battery, cfg) {
            Ok(()) if d.moving || d.menu.as_ref().is_some_and(|m| m.moving) => true,
            Ok(()) if !d.closing => false,
            result => {
                if result.is_err() && !d.closing {
                    tab.open();
                }
                self.clear();
                false
            }
        }
    }
}

impl Center {
    unsafe fn new(tab: Control, area: RECT, dpi: f32, reduced: bool) -> Result<Self> {
        Self::with_layer(tab, area, dpi, reduced, Layer::new(true)?)
    }
    unsafe fn with_layer(
        tab: Control,
        area: RECT,
        dpi: f32,
        reduced: bool,
        layer: Layer,
    ) -> Result<Self> {
        let scale = dpi
            .min((area.right - area.left) as f32 / (WIDTH + 12.))
            .min((area.bottom - area.top) as f32 / (HEIGHT + 12.))
            .max(0.1);
        let size = SIZE {
            cx: (WIDTH * scale).ceil() as i32,
            cy: (HEIGHT * scale).ceil() as i32,
        };
        let at = POINT {
            x: area.right - size.cx - (4. * scale) as i32,
            y: area.bottom - size.cy - (4. * scale) as i32,
        };
        Ok(Self {
            layer,
            menu: None,
            at,
            size,
            scale,
            offset: 0,
            front: GetForegroundWindow(),
            phase: Tween::settled(0.),
            indicator: Tween::settled(tab_index(tab)),
            indicator_pos: tab_index(tab),
            start: Instant::now(),
            reduced,
            closing: false,
            dirty: true,
            moving: true,
            tab,
            wifi: false,
            scroll: 0,
            limit: 0,
            month: 0,
            detail: None,
            spots: vec![],
            hover: None,
            pressed: None,
            state: Default::default(),
            worker: None,
            media: None,
            revision: 0,
            next_refresh: None,
        })
    }
    fn transition(&mut self, open: bool) {
        let policy = Policy {
            reduced: self.reduced,
            keyboard: false,
        };
        self.phase.retarget(
            if open { 1. } else { 0. },
            self.start.elapsed().as_secs_f64(),
            policy.secs(if open { 0.25 } else { 0.20 }, false),
            CURVE,
        );
        self.moving = true;
        self.closing = !open;
        self.pressed = None;
    }
    fn close(&mut self) {
        self.menu = None;
        if !self.closing {
            self.transition(false);
        }
    }
    fn send(&mut self, job: Job) {
        if self.worker.is_none() {
            self.worker = Worker::new(self.at).ok();
        }
        if self.worker.as_ref().is_none_or(|w| w.tx.send(job).is_err()) {
            if self.tab == Control::Tray {
                self.state.tray_status = Some("Couldn’t read tray apps. Reopen Control Center.");
                self.dirty = true;
            } else {
                self.tab.open();
                self.close();
            }
        }
    }
    fn select(&mut self, tab: Control) {
        self.menu = None;
        let policy = Policy {
            reduced: self.reduced,
            keyboard: false,
        };
        self.indicator.retarget(
            tab_index(tab),
            self.start.elapsed().as_secs_f64(),
            policy.secs(TABS_SECS, true),
            GLIDE,
        );
        self.tab = tab;
        self.state.joining = None;
        self.state.join_failed = false;
        self.detail = None;
        self.wifi = false;
        self.scroll = 0;
        self.limit = 0;
        self.pressed = None;
        self.spots.clear();
        self.next_refresh = None;
        self.dirty = true;
        self.media = (tab == Control::Quick).then(MediaWatcher::shared);
        match tab {
            // Keep the worker's button indices tied to one enumeration per drawer.
            Control::Tray if !self.state.tray_requested => {
                self.state.tray_requested = true;
                self.send(Job::Load(tab));
            }
            Control::Quick if !self.state.loading_brightness => {
                self.state.loading_sound = true;
                self.state.loading_bluetooth = true;
                self.state.loading_brightness = true;
                self.send(Job::Load(tab));
            }
            _ => {}
        }
    }
    fn page(&mut self, n: i32) {
        self.scroll = self
            .scroll
            .saturating_add_signed(n as isize)
            .min(self.limit);
        self.dirty = true;
    }
    fn activate(&mut self, a: Action) {
        use Action::*;
        self.dirty = true;
        match a {
            Close => self.close(),
            Tab(c) => self.select(c),
            Native(c) => {
                self.close();
                c.open();
            }
            Settings(path) => {
                self.close();
                shelf::open(path);
            }
            Wifi | Refresh => {
                if self.state.joining.is_some() {
                    return;
                }
                self.state.join_failed = false;
                self.wifi = true;
                self.scroll = 0;
                self.state.networks = None;
                self.next_refresh = None;
                self.send(Job::Networks);
            }
            Network(i) => {
                if self.state.joining.is_some() {
                    return;
                }
                if let Some(n) = self.state.networks.as_ref().and_then(|v| v.get(i)) {
                    if !n.saved() || n.connected {
                        self.activate(Settings("ms-settings:network-wifi"));
                    } else {
                        self.state.join_failed = false;
                        self.state.joining = Some(n.name.clone());
                        self.send(Job::Join(n.clone()));
                        self.next_refresh = Some((Instant::now() + Duration::from_secs(1), 3));
                    }
                }
            }
            Bluetooth => {
                if let Some(on) = self.state.bluetooth {
                    // Permission requests must start on the UI thread. Await on the worker.
                    if let Ok(access) = windows::Devices::Radios::Radio::RequestAccessAsync() {
                        self.state.switching = true;
                        self.send(Job::Bluetooth(!on, access));
                    } else {
                        self.activate(Settings("ms-settings:bluetooth"));
                    }
                } else {
                    self.activate(Settings("ms-settings:bluetooth"));
                }
            }
            Mute => self.send(Job::Mute),
            Media(step) => {
                if let Some(m) = &self.media {
                    match step {
                        -1 => m.previous(),
                        1 => m.next(),
                        _ => m.play_pause(),
                    }
                }
            }
            Task(i, cmd) => {
                if let Some(entry) = self.state.icons.as_ref().and_then(|icons| icons.get(i)) {
                    if let Some(t) = &entry.task {
                        t.run(cmd, entry.window);
                        self.close();
                    }
                }
            }
            Venu(id) => {
                self.close();
                crate::tray::run_command(id);
            }
            WindowsMenu(i) => {
                if let Some(entry) = self.state.icons.as_ref().and_then(|entries| entries.get(i)) {
                    self.state.tray_status = Some("Looking for this app in the Windows tray…");
                    self.send(Job::WindowsMenu(entry.name.clone(), entry.identity.clone()));
                }
            }
            Icon(i) | AppMenu(i) => {
                let Some(entry) = self.state.icons.as_ref().and_then(|icons| icons.get(i)) else {
                    return;
                };
                if entry.venu {
                    self.close();
                    crate::tray::request_settings_window();
                    return;
                }
                let menu = matches!(a, AppMenu(_));
                if !menu && entry.window.is_some() {
                    self.activate(Task(i, task::Command::Show));
                } else if let Some(index) = entry.button.filter(|_| menu || entry.can_invoke) {
                    self.state.tray_status = Some("Contacting app…");
                    self.send(Job::TrayButton {
                        index,
                        name: entry.name.clone(),
                        identity: entry.identity.clone(),
                        menu,
                    });
                } else {
                    self.state.tray_status = Some("Use Open Windows tray for this app’s commands.");
                }
            }
            Month(n) => {
                self.month = if n == 0 {
                    0
                } else {
                    (self.month + n).clamp(-1200, 1200)
                }
            }
            Read(id) => {
                notify::global_store().write().mark_read(id);
                self.detail = Some(id);
            }
            Dismiss(id) => {
                self.detail = None;
                notify::global_store().write().dismiss_item(id);
            }
            Page(n) => self.page(n),
            Volume | Brightness => {}
        }
    }
    fn point(&self, p: POINT) -> (f32, f32) {
        (
            (p.x - self.at.x) as f32 / self.scale,
            (p.y - self.at.y - self.offset) as f32 / self.scale,
        )
    }
    fn hit(&self, p: POINT) -> Option<Spot> {
        if !self.inside(p) {
            return None;
        }
        let (x, y) = self.point(p);
        self.spots.iter().find(|s| s.contains(x, y)).copied()
    }
    fn inside(&self, p: POINT) -> bool {
        let (x, y) = self.point(p);
        (0.0..WIDTH).contains(&x) && (0.0..HEIGHT).contains(&y) && p.y < self.at.y + self.size.cy
    }
    fn drag(&mut self, s: Spot, p: POINT, commit: bool) {
        let value = s.percent(self.point(p).0);
        match s.action {
            Action::Volume => {
                if !commit && self.state.sound.is_some_and(|(v, _)| v == value) {
                    return;
                }
                if let Some((ref mut v, _)) = self.state.sound {
                    *v = value;
                }
                if commit {
                    self.send(Job::Sound(value));
                }
            }
            Action::Brightness => {
                if !commit && self.state.brightness == Some(value) {
                    return;
                }
                self.state.brightness = Some(value);
                if commit {
                    self.send(Job::Bright(value));
                }
            }
            _ => return,
        }
        self.dirty = true;
    }
    fn show_tray_menu(&mut self, i: usize, pos: POINT) {
        let Some(entry) = self.state.icons.as_ref().and_then(|rows| rows.get(i)) else {
            return;
        };
        let actions = if entry.venu {
            crate::tray::commands()
                .map(|(id, label, glyph)| {
                    let action = if id == crate::tray::ID_TRAY_CENTER {
                        Action::Tab(Control::Quick)
                    } else {
                        Action::Venu(id)
                    };
                    (label, glyph, action)
                })
                .collect()
        } else {
            let mut rows = vec![];
            use task::Command::*;
            let window = entry.window.is_some();
            if entry.button.is_some() {
                rows.push(("Open app menu", "\u{e712}", Action::AppMenu(i)));
            } else {
                rows.push((
                    "App menu via Windows tray",
                    "\u{e70e}",
                    Action::WindowsMenu(i),
                ));
            }
            if window || entry.can_invoke {
                rows.push((
                    if window { "Show window" } else { "Open" },
                    "\u{e8a7}",
                    Action::Icon(i),
                ));
            }
            if let Some(task) = &entry.task {
                if window {
                    rows.push(("Minimize", "\u{e921}", Action::Task(i, Minimize)));
                    if task.can_restart() {
                        rows.push(("Restart…", "\u{e72c}", Action::Task(i, Restart)));
                    }
                }
                rows.push(("App information", "\u{e946}", Action::Task(i, Info)));
                rows.push(("Open file location", "\u{e8b7}", Action::Task(i, Reveal)));
                if window {
                    rows.push(("Close window", "\u{e8bb}", Action::Task(i, Close)));
                }
                rows.push(("End task", "\u{e7e8}", Action::Task(i, End)));
            }
            if entry.task.is_none() {
                rows.push((
                    "Taskbar settings",
                    "\u{e713}",
                    Action::Settings("ms-settings:taskbar"),
                ));
            }
            rows
        };
        let area = RECT {
            left: self.at.x,
            top: self.at.y,
            right: self.at.x + self.size.cx,
            bottom: self.at.y + self.size.cy,
        };
        self.pressed = None;
        self.menu = unsafe {
            menu::Popup::for_center(
                entry.name.clone(),
                actions,
                pos,
                area,
                self.scale,
                self.reduced,
            )
            .ok()
        };
        if let Some(menu) = self.menu.as_mut() {
            menu.track(entry.task.clone());
        }
    }
    fn input(&mut self, msg: u32, pos: POINT) -> bool {
        if msg == WM_CAPTURECHANGED {
            self.pressed = None;
            return false;
        }
        if self.closing {
            return false;
        }
        if let Some(menu) = self.menu.as_mut().filter(|m| !m.closing) {
            if menu.contains(pos) {
                if msg == WM_LBUTTONDOWN {
                    menu.down(pos);
                } else if msg == WM_LBUTTONUP {
                    if let Some(menu::Action::Center(action)) = menu.up(pos) {
                        self.menu = None;
                        self.activate(action);
                    }
                }
                return true;
            }
            if matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONUP) {
                unsafe { menu.close_menu() };
                if msg == WM_LBUTTONDOWN && self.inside(pos) {
                    return true;
                }
            }
        }
        if msg == WM_LBUTTONUP {
            if let Some(s) = self.pressed.take() {
                self.drag(s, pos, true);
                if self.hit(pos).is_some_and(|hit| hit.action == s.action) {
                    if let Action::Icon(i) = s.action {
                        if self
                            .state
                            .icons
                            .as_ref()
                            .and_then(|icons| icons.get(i))
                            .is_some_and(|e| !e.venu && e.window.is_none() && !e.can_invoke)
                        {
                            self.show_tray_menu(i, pos);
                            return true;
                        }
                    }
                    self.activate(s.action);
                }
                return true;
            }
        }
        if !self.inside(pos) {
            return false;
        }
        if msg == WM_LBUTTONDOWN {
            self.pressed = self.hit(pos);
        }
        if msg == WM_RBUTTONUP && self.tab == Control::Tray {
            if let Some(Action::Icon(i)) = self.hit(pos).map(|s| s.action) {
                self.show_tray_menu(i, pos);
            }
        }
        true
    }
    fn receive(&mut self) {
        while let Some(v) = self.worker.as_ref().and_then(|w| w.rx.try_recv().ok()) {
            self.dirty = true;
            match v {
                Update::Sound(v) => {
                    self.state.loading_sound = false;
                    self.state.sound = v;
                }
                Update::Bluetooth(v) => {
                    self.state.loading_bluetooth = false;
                    self.state.switching = false;
                    self.state.bluetooth = v;
                }
                Update::BluetoothBlocked => {
                    self.state.switching = false;
                    if self.tab == Control::Quick && !self.closing {
                        self.activate(Action::Settings("ms-settings:bluetooth"));
                    }
                }
                Update::Bright(v) => {
                    self.state.loading_brightness = false;
                    self.state.brightness = v;
                }
                Update::Networks(v) => {
                    if self
                        .pressed
                        .is_some_and(|s| matches!(s.action, Action::Network(_)))
                    {
                        self.pressed = None;
                    }
                    if let Some(name) = &self.state.joining {
                        if v.iter().any(|n| n.connected && n.name == *name) {
                            self.next_refresh = None;
                            self.state.joining = None;
                        } else if self.next_refresh.is_none() {
                            self.state.joining = None;
                            self.state.join_failed = true;
                        }
                    }
                    self.state.networks = Some(v);
                }
                Update::Icons(v) => {
                    self.pressed = None;
                    self.menu = None;
                    self.state.icons = Some(v);
                }
                Update::TrayResult(success) => {
                    self.state.tray_status =
                        (!success).then_some("Unavailable here. Try Open Windows tray.");
                    if success && self.tab == Control::Tray {
                        self.close();
                    }
                }
                Update::JoinFailed => {
                    if self.state.joining.take().is_some() {
                        self.next_refresh = None;
                        self.state.join_failed = true;
                    }
                }
            }
        }
    }
    unsafe fn update(
        &mut self,
        p: POINT,
        wheel: isize,
        tray: HWND,
        battery: Option<u8>,
        cfg: &Styled,
    ) -> Result<()> {
        if let Some(menu) = &mut self.menu {
            if wheel != 0 && menu.contains(p) {
                menu.scroll(wheel.signum());
            }
            if !menu.active(p, self.layer.hwnd) {
                menu.close_menu();
            }
            if menu.update(p, cfg).is_err() || menu.closing && !menu.moving {
                self.menu = None;
            }
        }
        if GetAsyncKeyState(VK_ESCAPE.0 as i32) < 0 {
            self.closing = true;
            self.moving = false;
            return Ok(());
        }
        let inside = self.inside(p);
        if self.front != GetForegroundWindow()
            || (!inside
                && self.pressed.is_none()
                && (tray.is_invalid() || WindowFromPoint(p) != tray)
                && (GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0
                    || GetAsyncKeyState(VK_RBUTTON.0 as i32) < 0))
        {
            self.close();
        }
        self.receive();
        if !self.closing {
            if let Some((at, n)) = self.next_refresh {
                if Instant::now() >= at {
                    self.send(Job::Networks);
                    self.next_refresh =
                        (n > 1).then(|| (Instant::now() + Duration::from_secs(2), n - 1));
                }
            }
            if inside && wheel != 0 && self.detail.is_none() && self.menu.is_none() {
                self.page(wheel.signum() as i32);
            }
            let hover = self
                .hit(p)
                .map(|s| s.action)
                .filter(|_| self.menu.is_none() && super::mouse_hover());
            let rev = match self.tab {
                Control::Clock => notify::global_store().read().revision(),
                Control::Quick if !self.wifi => self.media.as_ref().map_or(0, |m| m.revision()),
                _ => 0,
            };
            self.dirty |=
                self.hover != hover || self.revision != rev || self.state.battery != battery;
            self.revision = rev;
            self.state.battery = battery;
            self.hover = hover;
            if let Some(spot) = self.pressed {
                self.drag(spot, p, false);
            }
        }
        let now = self.start.elapsed().as_secs_f64();
        let progress = self.phase.value(now);
        if !self.closing {
            let indicator_pos = self.indicator.value(now);
            self.dirty |= self.indicator_pos != indicator_pos;
            self.indicator_pos = indicator_pos;
        }
        let present = self.moving || self.dirty;
        self.moving = !self.phase.done(now) || (!self.closing && !self.indicator.done(now));
        if !present || self.closing && !self.moving {
            return Ok(());
        }
        // Slide the cached image. Clip at the bottom of the usable area so
        // it never covers the clock, Windows taskbar or a monitor below.
        if self.dirty {
            self.draw(cfg)?;
            self.dirty = false;
        }
        self.offset = if self.reduced {
            0
        } else {
            ((1. - progress) * self.size.cy as f32).round() as i32
        };
        let at = POINT {
            y: self.at.y + self.offset,
            ..self.at
        };
        let size = SIZE {
            cy: (self.size.cy - self.offset).max(1),
            ..self.size
        };
        self.layer.present_alpha(
            at,
            size,
            (255.
                * if self.reduced {
                    progress
                } else {
                    (progress * 3.).min(1.)
                }) as u8,
        )
    }
}

#[test]
fn slider_bounds_and_hit_edges() {
    let spot = Spot {
        action: Action::Brightness,
        x: 50.,
        y: 20.,
        w: 200.,
        h: 30.,
    };
    assert!(spot.contains(50., 20.));
    assert!(!spot.contains(250., 20.));
    assert_eq!(
        [spot.percent(-10.), spot.percent(150.), spot.percent(260.)],
        [0, 50, 100]
    );
    // The knob's resting centres at both ends read back as 0 and 100.
    assert_eq!([spot.percent(57.), spot.percent(243.)], [0, 100]);
}
#[test]
#[ignore = "Read-only device and Explorer checks. Does not connect to a network or change settings."]
fn control_device_probe() {
    let w = Worker::new(POINT { x: 10, y: 10 }).unwrap();
    for job in [Job::Load(Control::Quick), Job::Load(Control::Tray)] {
        w.tx.send(job).unwrap();
    }
    for _ in 0..4 {
        match w
            .rx
            .recv_timeout(Duration::from_secs(15))
            .expect("hardware worker")
        {
            Update::Sound(v) => eprintln!("audio supported {}", v.is_some()),
            Update::Bright(v) => eprintln!("monitor brightness supported {}", v.is_some()),
            Update::Bluetooth(v) => eprintln!("Bluetooth supported {}", v.is_some()),
            Update::Icons(v) => eprintln!(
                "tray entries {}, direct {}, pictures {}, matched windows {}, verified processes {}, Venu {}",
                v.len(),
                v.iter().filter(|e| e.button.is_some()).count(),
                v.iter().filter(|e| e.icon.is_some()).count(),
                v.iter().filter(|e| e.window.is_some()).count(),
                v.iter().filter(|e| e.task.is_some()).count(),
                v.iter().filter(|e| e.venu).count()
            ),
            _ => panic!("unexpected device output"),
        }
    }
}
#[test]
#[ignore = "Offscreen drawer renders with synthetic data"]
fn control_center_probe() {
    unsafe {
        let area = RECT {
            left: -32000,
            right: -30000,
            top: -32000,
            bottom: -30600,
        };
        let cfg = Styled::default();
        let mut panel = Center::new(Control::Quick, area, 1.5, false).unwrap();
        // Control actions must not turn into Windows links during discovery.
        panel.state.loading_sound = true;
        panel.state.loading_bluetooth = true;
        panel.state.loading_brightness = true;
        panel.draw(&cfg).unwrap();
        assert!(!panel.spots.iter().any(|s| matches!(
            s.action,
            Action::Bluetooth | Action::Settings("ms-settings:sound" | "ms-settings:display")
        )));
        panel.state = State::default();
        panel.state.sound = Some((64, false));
        panel.state.brightness = Some(78);
        panel.state.bluetooth = Some(true);
        panel.state.battery = Some(86);
        panel.state.icons = Some(
            (0..10)
                .map(|i| tray::Entry {
                    identity: tray::Identity::default(),
                    venu: i == 0,
                    window: (i == 1).then_some(1),
                    task: (i == 1).then(task::Task::example),
                    can_invoke: true,
                    name: ["Venu", "Messenger", "Calendar", "Photos", "Notes"][i % 5].into(),
                    icon: None,
                    button: Some(i),
                })
                .collect(),
        );
        panel.state.networks = Some(devices::sample_networks());
        let store = notify::global_store();
        for (name, title) in [
            ("Calendar", "Design review in 15 minutes"),
            ("Venu", "Your weekly summary is ready"),
        ] {
            store
                .write()
                .push(name, title, "", notify::NotificationLevel::Info, 2., &[]);
        }
        for (tab, name) in [
            (Control::Quick, "controls"),
            (Control::Quick, "wifi"),
            (Control::Tray, "tray"),
            (Control::Clock, "calendar"),
        ] {
            panel.tab = tab;
            panel.indicator_pos = tab_index(tab);
            panel.indicator = Tween::settled(panel.indicator_pos);
            panel.wifi = name == "wifi";
            panel.draw(&cfg).unwrap();
            for spot in &panel.spots {
                let p = POINT {
                    x: panel.at.x + ((spot.x + spot.w * 0.5) * panel.scale) as i32,
                    y: panel.at.y + ((spot.y + spot.h * 0.5) * panel.scale) as i32,
                };
                assert_eq!(panel.hit(p).map(|s| s.action), Some(spot.action));
            }
            let (w, h) = (panel.size.cx as u32, panel.size.cy as u32);
            let mut data = vec![];
            panel.layer.surface.read_rgba(w, h, &mut data);
            image::save_buffer(
                std::env::temp_dir().join(format!("venu-center-{name}.png")),
                &data,
                w,
                h,
                image::ColorType::Rgba8,
            )
            .unwrap();
        }
        // Open and return from a notification via the real input path.
        let click = |panel: &mut Center, x: f32, y: f32| {
            let pos = POINT {
                x: panel.at.x + (panel.scale * x) as i32,
                y: panel.at.y + (panel.scale * y) as i32,
            };
            assert!(panel.input(WM_LBUTTONDOWN, pos));
            assert!(panel.input(WM_LBUTTONUP, pos));
            panel.draw(&cfg).unwrap();
        };
        click(&mut panel, 125., 384.);
        assert!(panel.detail.is_some());
        click(&mut panel, 41., 135.);
        assert!(panel.detail.is_none());

        // Exercise the cached presentation path at 120 evenly spaced sample times.
        panel.start = Instant::now();
        panel.transition(true);
        let mut times = vec![];
        for step in 1..=30 {
            panel.start = Instant::now() - Duration::from_secs_f64(step as f64 / 120.);
            let before = Instant::now();
            panel
                .update(POINT::default(), 0, HWND::default(), Some(86), &cfg)
                .unwrap();
            times.push(before.elapsed().as_micros());
        }
        times.sort_unstable();
        eprintln!(
            "drawer presentation, 150% scale, 30 samples, median {} us, p95 {} us",
            times[15], times[28]
        );
        panel.phase = Tween::settled(0.);
        panel.start = Instant::now();
        panel.transition(true);
        panel.start -= Duration::from_millis(65);
        panel
            .update(POINT::default(), 0, HWND::default(), Some(86), &cfg)
            .unwrap();
        assert!(panel.offset > 0 && panel.offset < panel.size.cy);
        let mut visible = RECT::default();
        GetWindowRect(panel.layer.hwnd, &mut visible).unwrap();
        assert_eq!(visible.left, panel.at.x);
        assert_eq!(visible.right - visible.left, panel.size.cx);
        assert_eq!(visible.top, panel.at.y + panel.offset);
        assert_eq!(visible.bottom, panel.at.y + panel.size.cy);
        let close = POINT {
            x: visible.left + (337. * panel.scale) as i32,
            y: visible.top + (36. * panel.scale) as i32,
        };
        assert_eq!(panel.hit(close).map(|s| s.action), Some(Action::Close));
        assert!(!panel.inside(POINT {
            y: visible.bottom,
            ..close
        }));
        let t = panel.start.elapsed().as_secs_f64();
        let mid = panel.phase.value(t);
        panel.close();
        assert!((panel.phase.value(t) - mid).abs() < 0.05);
        let before_close = panel.offset;
        panel.start -= Duration::from_millis(50);
        panel
            .update(POINT::default(), 0, HWND::default(), Some(86), &cfg)
            .unwrap();
        assert!(panel.offset > before_close);
        panel.reduced = true;
        panel.transition(true);
        panel
            .update(POINT::default(), 0, HWND::default(), Some(86), &cfg)
            .unwrap();
        assert_eq!(panel.offset, 0);

        // Switching tabs while Explorer is busy must not replace the list of
        // action indices underneath a pending click. Use a controlled mailbox.
        let (tx, jobs) = std::sync::mpsc::channel();
        let (updates, rx) = std::sync::mpsc::channel();
        panel.worker = Some(Worker { tx, rx });
        panel.select(Control::Tray);
        assert_eq!(
            panel.indicator.value(panel.start.elapsed().as_secs_f64()),
            1.
        );
        panel.reduced = false;
        panel.select(Control::Clock);
        panel.start -= Duration::from_millis(100);
        let pos = panel.indicator.value(panel.start.elapsed().as_secs_f64());
        assert!(pos > 1. && pos < 2.);
        panel.select(Control::Tray);
        assert!((pos - panel.indicator.value(panel.start.elapsed().as_secs_f64())).abs() < 0.05);
        panel.start -= Duration::from_millis(210);
        panel
            .update(POINT::default(), 0, HWND::default(), Some(86), &cfg)
            .unwrap();
        assert_eq!(panel.indicator_pos, 1.);
        assert!(!panel.moving);
        let mut samples = Vec::new();
        for tab in [Control::Clock, Control::Tray] {
            panel.select(tab);
            for _ in 0..24 {
                panel.start -= Duration::from_secs_f64(1. / 120.);
                let before = Instant::now();
                panel
                    .update(POINT::default(), 0, HWND::default(), Some(86), &cfg)
                    .unwrap();
                samples.push(before.elapsed().as_micros());
            }
            assert_eq!(panel.indicator_pos, tab_index(tab));
        }
        samples.sort_unstable();
        eprintln!(
            "two tab changes, 150% scale, 48 samples, median {} us, p95 {} us",
            samples[24], samples[45]
        );
        // A blank right-click must never forward to the Windows tray.
        let point = move |x: f32, y: f32| POINT {
            x: panel.at.x + (x * panel.scale) as i32,
            y: panel.at.y + (y * panel.scale) as i32,
        };
        let blank = point(290., 155.);
        assert!(panel.input(WM_RBUTTONUP, blank));
        assert!(!panel.closing && panel.menu.is_none());
        let icon = point(64., 212.);
        assert!(panel.input(WM_RBUTTONUP, icon));
        assert!(!panel.closing);
        let popup = panel.menu.as_mut().unwrap();
        std::thread::sleep(Duration::from_millis(240));
        popup.update(blank, &cfg).unwrap();
        assert!(popup.at.x >= panel.at.x && popup.at.y >= panel.at.y);
        assert!(popup.at.y + popup.size.cy <= panel.at.y + panel.size.cy);
        assert!(popup.at.x + popup.size.cx <= panel.at.x + panel.size.cx);
        let first = POINT {
            x: popup.at.x + (75. * panel.scale) as i32,
            y: popup.at.y + (62. * panel.scale) as i32,
        };
        popup.down(first);
        assert!(matches!(
            popup.up(first),
            Some(menu::Action::Center(Action::Venu(_)))
        ));
        let (w, h) = (popup.size.cx as u32, popup.size.cy as u32);
        let mut data = vec![];
        popup.layer.surface.read_rgba(w, h, &mut data);
        image::save_buffer(
            std::env::temp_dir().join("venu-center-menu.png"),
            &data,
            w,
            h,
            image::ColorType::Rgba8,
        )
        .unwrap();
        panel.input(WM_LBUTTONDOWN, point(344., 468.));
        assert!(panel.menu.as_ref().unwrap().closing);
        assert!(!panel.closing);
        panel.menu = None;
        assert!(panel.input(WM_RBUTTONUP, point(145., 213.)));
        let popup = panel.menu.as_mut().unwrap();
        let open = POINT {
            x: popup.at.x + (75. * panel.scale) as i32,
            y: popup.at.y + (82. * panel.scale) as i32,
        };
        popup.update(open, &cfg).unwrap();
        std::thread::sleep(Duration::from_millis(240));
        popup.update(open, &cfg).unwrap();
        let (w, h) = (popup.size.cx as u32, popup.size.cy as u32);
        popup.layer.surface.read_rgba(w, h, &mut data);
        image::save_buffer(
            std::env::temp_dir().join("venu-center-app-menu.png"),
            &data,
            w,
            h,
            image::ColorType::Rgba8,
        )
        .unwrap();
        let second = POINT {
            y: open.y + (design::menu::ROW * panel.scale) as i32,
            ..open
        };
        popup.down(second);
        assert_eq!(
            popup.up(second),
            Some(menu::Action::Center(Action::Icon(1)))
        );
        let end = POINT {
            x: open.x,
            y: popup.at.y + popup.size.cy - (32. * panel.scale) as i32,
        };
        popup.down(end);
        assert_eq!(
            popup.up(end),
            Some(menu::Action::Center(Action::Task(1, task::Command::End)))
        );
        let close = POINT {
            y: end.y - (design::menu::ROW * panel.scale) as i32,
            ..end
        };
        popup.down(close);
        assert_eq!(
            popup.up(close),
            Some(menu::Action::Center(Action::Task(1, task::Command::Close)))
        );
        assert!(panel.input(WM_LBUTTONDOWN, open));
        assert!(panel.input(WM_LBUTTONUP, open));
        assert!(matches!(jobs.try_recv(), Ok(Job::Load(Control::Tray))));
        assert!(
            matches!(jobs.try_recv(), Ok(Job::TrayButton{index:1, name, menu:true,..}) if name == "Messenger")
        );
        assert!(!panel.closing && panel.menu.is_none());
        updates.send(Update::TrayResult(false)).unwrap();
        panel.receive();
        assert!(!panel.closing && panel.state.tray_status.is_some());
        updates.send(Update::TrayResult(true)).unwrap();
        panel.receive();
        assert!(panel.closing);
        assert!(jobs.try_recv().is_err());
        panel.state.joining = Some("Home".to_string());
        updates
            .send(Update::Networks(devices::sample_networks()))
            .unwrap();
        panel.receive();
        assert!(panel.state.join_failed);
        panel.state.join_failed = false;
        panel.state.joining = Some("Studio".to_string());
        updates
            .send(Update::Networks(devices::sample_networks()))
            .unwrap();
        panel.receive();
        assert!(panel.state.joining.is_none() && !panel.state.join_failed);
    }
}
