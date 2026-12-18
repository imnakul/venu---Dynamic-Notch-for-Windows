//! Standalone, opt-in companion to the Windows taskbar.
mod apps;
mod genie;
mod gpu;
mod menu;
mod pins;
mod recent;
mod render;
mod watch;
mod work_area;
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub enabled: bool,
    pub tray: bool,
    pub genie: bool,
    pub size: u32,
    pub opacity: u32,
    pub roundness: u32,
    pub icon_backgrounds: bool,
    pub christmas: bool,
    /// None is an editable separator. The running section isn't persisted.
    pub pins: apps::Pins,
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
            genie: true,
            size: 48,
            opacity: 44,
            roundness: 68,
            icon_backgrounds: false,
            christmas: false,
            pins: vec![Some(explorer())],
        }
    }
}
pub(crate) static OPEN_SETTINGS: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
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

thread_local! {static WHEEL:std::cell::Cell<isize>=const{std::cell::Cell::new(0)};}
thread_local! {static INPUT:RefCell<Vec<(u32,POINT)>>=const{RefCell::new(Vec::new())};}
thread_local! {static DROPS:RefCell<Vec<String>>=const{RefCell::new(Vec::new())};}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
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

#[derive(Default)]
pub struct Manager {
    dock: Option<Dock>,
    retry: Option<Instant>,
}
impl Manager {
    pub fn tick(&mut self, shared: &RwLock<AppConfig>, dt: f32) -> Option<u32> {
        let cfg = shared.read();
        if !cfg.dock.enabled {
            watch::discard_open();
            if self.dock.take().is_some() {
                WINDOWS_PINS.write().clear();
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
        if dock.cfg != cfg.dock || dock.index != index {
            dock.dirty = true;
            if dock.cfg.roundness != cfg.dock.roundness {
                dock.tray = None;
            }
            dock.cfg = cfg.dock.clone();
            dock.index = index;
            dock.refresh = None;
            dock.press = None;
            dock.popup = None;
            if !dock.cfg.genie {
                dock.genie = Default::default();
            }
        }
        drop(cfg);
        let moving = unsafe { dock.tick(shared, dt) };
        moving.then(|| crate::frame_rate::target_fps(&shared.read()))
    }
}
struct Dock {
    reservation: work_area::Reservation,
    layer: Layer,
    tray: Option<(Layer, RECT)>,
    tray_check: Option<Instant>,
    last_front: HWND,
    settled: bool,
    last_pointer: POINT,
    applied: apps::Pins,
    worker: Worker,
    waiting: bool,
    cfg: Config,
    index: usize,
    area: RECT,
    scale: f32,
    items: Vec<Item>,
    lifts: Vec<f32>,
    layout: Option<Layout>,
    dirty: bool,
    hidden: bool,
    refresh: Option<Instant>,
    press: Option<(usize, POINT)>,
    popup: Option<menu::Popup>,
    selected: Option<usize>,
    genie: genie::Genie,
    watch: watch::Watch,
}

unsafe fn tray_bounds() -> Option<RECT> {
    let task = FindWindowW(w!("Shell_TrayWnd"), None).ok()?;
    let notify = FindWindowExW(task, None, w!("TrayNotifyWnd"), None).ok()?;
    if !IsWindowVisible(notify).as_bool() {
        return None;
    }
    let mut r = RECT::default();
    GetWindowRect(notify, &mut r).ok()?;
    if r.right - r.left < 32 || r.bottom - r.top < 12 {
        return None;
    }
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !GetMonitorInfoW(MonitorFromWindow(task, MONITOR_DEFAULTTONEAREST), &mut info).as_bool() {
        return None;
    }
    // Explorer can report transient bounds during auto-hide and monitor
    // changes. Never stretch the tray frame over the entire work area.
    valid_tray(r, info.rcMonitor).then_some(r)
}

fn valid_tray(r: RECT, screen: RECT) -> bool {
    r.left >= screen.left
        && r.right <= screen.right
        && r.top >= screen.top
        && r.bottom <= screen.bottom
        && r.right - r.left <= (screen.right - screen.left) / 2
        && r.bottom - r.top <= (screen.bottom - screen.top) / 4
}

impl Dock {
    unsafe fn new() -> windows::core::Result<Self> {
        INPUT.with(|q| q.borrow_mut().clear());
        Ok(Self {
            reservation: Default::default(),
            layer: Layer::new(false)?,
            tray: None,
            tray_check: None,
            last_front: HWND::default(),
            settled: false,
            last_pointer: POINT::default(),
            applied: Vec::new(),
            worker: Worker::new(),
            waiting: false,
            cfg: Config::default(),
            index: 0,
            area: Default::default(),
            scale: 1.,
            items: vec![],
            lifts: vec![],
            layout: None,
            dirty: true,
            hidden: false,
            refresh: None,
            press: None,
            popup: None,
            selected: None,
            genie: Default::default(),
            watch: Default::default(),
        })
    }

    unsafe fn refresh(&mut self) {
        self.refresh = Some(Instant::now());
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
                let area = self
                    .reservation
                    .area(self.layer.hwnd, info, self.cfg.size, scale);
                if self.area != area || self.scale != scale {
                    self.area = area;
                    self.scale = scale;
                    self.dirty = true;
                }
            }
        }
        let hide = window::foreground_fills_monitor(self.layer.hwnd);
        if hide != self.hidden {
            self.hidden = hide;
            self.dirty = true;
            if hide {
                self.layer.hide();
                self.popup = None;
                self.press = None;
            }
        }
        let front = GetForegroundWindow();
        if self.last_front != front {
            self.last_front = front;
            self.dirty = true;
        }
        self.tray_check = None;
        if !self.waiting && !hide {
            self.waiting = self.worker.request.send(self.cfg.pins.clone()).is_ok();
        }
    }

    unsafe fn tick(&mut self, shared: &RwLock<AppConfig>, dt: f32) -> bool {
        if self.refresh.is_none_or(|r| r.elapsed().as_millis() > 850) {
            self.refresh();
        }
        let enabled = self.cfg.genie && !self.hidden;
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
        let mut anim = self.genie.tick(enabled, front, |hwnd| {
            let l = self.layout.as_ref()?;
            let i = self
                .items
                .iter()
                .position(|item| item.windows.contains(&(hwnd.0 as isize)))?;
            Some(Self::icon_rect(l, i))
        });
        if self.cfg.tray && !self.hidden {
            if self
                .tray_check
                .is_none_or(|t| t.elapsed().as_millis() >= 32)
            {
                self.tray_check = Some(Instant::now());
                if let Some(r) = tray_bounds() {
                    if self.tray.is_none() {
                        self.tray = Layer::new(true).ok().map(|layer| (layer, RECT::default()));
                    }
                    if let Some((layer, prev)) = &mut self.tray {
                        if *prev != r && layer.tray(r, &self.cfg).is_ok() {
                            *prev = r;
                            anim = true;
                            self.tray_check = None;
                        }
                    }
                } else {
                    self.tray = None;
                }
            }
        } else {
            self.tray = None;
        }
        let paths = DROPS.with(|q| std::mem::take(&mut *q.borrow_mut()));
        if !paths.is_empty() {
            self.edit(shared, |cfg| {
                for path in paths {
                    cfg.pin(path);
                }
            });
        }

        if self.press.is_none() {
            if let Ok((pins, items)) = self.worker.result.try_recv() {
                self.waiting = false;
                if enabled && pins == self.cfg.pins {
                    self.watch.sync(&items);
                }
                if pins != self.cfg.pins {
                    self.refresh = None;
                } else if items.len() != self.items.len()
                    || !items.iter().zip(&self.items).all(|(a, b)| a.same(b))
                {
                    self.popup = None;
                    self.applied = pins;
                    *WINDOWS_PINS.write() = items
                        .iter()
                        .filter(|it| it.system)
                        .map(|it| (it.path.clone(), it.name.clone()))
                        .collect();
                    self.items = items;
                    self.lifts = vec![0.; self.items.len()];
                    self.layout = None;
                    self.selected = None;
                    self.layer.invalidate();
                    self.dirty = true;
                }
            }
        }
        let input = INPUT.with(|q| std::mem::take(&mut *q.borrow_mut()));
        if self.hidden || self.items.is_empty() || self.area.right <= self.area.left {
            if self.dirty {
                self.layer.hide();
                self.dirty = false;
            }
            return anim;
        }
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let wheel = WHEEL.with(|v| v.replace(0));
        if let Some(menu) = &mut self.popup {
            if wheel != 0 && menu.contains(p) {
                menu.scroll(wheel);
            }
        }
        for (msg, pos) in input {
            if let Some(menu) = &mut self.popup {
                if menu.contains(pos) {
                    if msg == WM_LBUTTONDOWN {
                        menu.down(pos);
                    }
                    if msg == WM_LBUTTONUP {
                        if let Some(action) = menu.up(pos) {
                            let menu = self.popup.take().unwrap();
                            self.dispatch(shared, menu, action);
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
                WM_LBUTTONDOWN => self.press = hit.map(|i| (i, pos)),
                WM_LBUTTONUP => {
                    if let Some((i, from)) = self.press.take() {
                        if (from.x - pos.x).abs() > 6 || (from.y - pos.y).abs() > 6 {
                            if let (Some(a), Some(b)) =
                                (self.items[i].pin, hit.and_then(|j| self.items[j].pin))
                            {
                                self.edit(shared, |cfg| {
                                    let pin = cfg.pins.remove(a);
                                    cfg.pins.insert(b, pin);
                                });
                            }
                        } else if hit == Some(i) || (from.x == pos.x && from.y == pos.y) {
                            if self.popup.as_ref().is_some_and(|m| m.double(Some(i))) {
                                self.popup = None;
                                self.activate(i);
                            } else if self.popup.as_ref().is_some_and(|m| m.index == Some(i)) {
                                self.popup = None;
                            } else {
                                self.show_menu(Some(i), pos, true);
                            }
                        }
                    }
                }
                WM_RBUTTONUP => self.show_menu(hit, pos, false),
                _ => self.press = None,
            }
        }
        if let Some(menu) = &mut self.popup {
            if menu.active(p, self.layer.hwnd) && menu.update(p, &self.cfg).is_ok() {
                return anim;
            }
            self.popup = None;
            self.dirty = true;
        }
        if self.settled && !self.dirty && self.last_pointer == p && self.press.is_none() {
            return anim;
        }
        self.last_pointer = p;
        let hit = self.layout.as_ref().and_then(|l| l.hit(p));
        if hit.is_none() && self.selected.is_none() && self.settled && !self.dirty {
            return anim;
        }

        let base = self.cfg.size.clamp(32, 72) as f32;
        let resting = Layout::new(&self.items, self.area, base, self.scale, &[]);
        let mut moving = false;
        for (i, v) in self.lifts.iter_mut().enumerate() {
            let r = resting.rects[i];
            let dist = ((p.x - resting.at.x) as f32 - (r.left + r.right) * 0.5).abs()
                / ((r.right - r.left) * 3.).max(1.);
            let target = if hit.is_some() && !self.items[i].divider() && dist < 1. {
                0.5 + 0.5 * (std::f32::consts::PI * dist).cos()
            } else {
                0.
            };
            if *v != target {
                *v += (target - *v) * (1. - (-dt * 32.).exp());
                if (*v - target).abs() < 0.003 {
                    *v = target;
                } else {
                    moving = true;
                }
                self.dirty = true;
            }
        }
        if self.dirty || self.selected != hit {
            let layout = Layout::new(&self.items, self.area, base, self.scale, &self.lifts);
            self.selected = layout.hit(p);
            if self
                .layer
                .draw(
                    &layout,
                    &self.items,
                    &self.cfg,
                    self.selected,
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
            cfg.save();
        }
    }

    unsafe fn activate(&mut self, i: usize) {
        let item = &self.items[i];
        if item.divider() {
            return;
        }
        let front = GetForegroundWindow();
        let windows = item
            .windows
            .iter()
            .map(|&h| HWND(h as _))
            .filter(|&h| IsWindow(h).as_bool());
        let Some(h) = windows.min_by_key(|&h| (h != front, !IsIconic(h).as_bool())) else {
            shelf::open(&item.path);
            return;
        };
        let target = Self::icon_rect(self.layout.as_ref().unwrap(), i);
        self.genie.click(h, target, self.cfg.genie);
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
    unsafe fn show_menu(&mut self, hit: Option<usize>, pos: POINT, left: bool) {
        let Some(layout) = self.layout.as_ref() else {
            return;
        };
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
        // Keep the magnified slots still under the pointer for the second
        // click, but remove the pressed tint and the tooltip behind the menu.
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
            left,
            anchor,
            self.area,
            self.scale,
        )
        .ok();
    }
    unsafe fn dispatch(
        &mut self,
        shared: &RwLock<AppConfig>,
        popup: menu::Popup,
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
                        d.pins.remove(i);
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
            Separator => self.edit(shared, |d| {
                d.pins.insert(pin.map_or(d.pins.len(), |i| i + 1), None)
            }),
            Settings => {
                OPEN_SETTINGS.store(true, std::sync::atomic::Ordering::Release);
                crate::tray::request_settings_window();
            }
            Window(id) if popup.valid(id) => {
                if let (Some(i), Some(layout)) = (hit, &self.layout) {
                    let h = HWND(id as _);
                    if h != GetForegroundWindow() {
                        self.genie
                            .click(h, Self::icon_rect(layout, i), self.cfg.genie);
                    }
                }
            }
            Close(id) => popup.close(id),
            Exit => popup.exit(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
