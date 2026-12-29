//! A non-activating right-click menu using the Dock's glass surface.
use super::{
    apps::Item,
    pins, recent,
    render::{color, ink, rect, round},
    shelf, task, Layer, Styled,
};
use crate::design::{
    self,
    menu::{GLYPH, INSET, LABEL, ROW},
};
use crate::gui::motion::{Policy, Tween, FEEDBACK, PRESS_SECS};
use crate::notch::text::TextEngine;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Instant;
use windows::Foundation::Numerics::Matrix3x2;
use windows::{
    core::Result,
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
        },
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Center(super::center::Action),
    Heading,
    Direct,
    New,
    Window(isize),
    File(String),
    Reveal,
    Pin,
    Unpin,
    Separator,
    ToggleLock,
    Settings,
    Close(isize),
    ExitVenu,
    EndTask,
}
struct Row {
    label: String,
    glyph: &'static str,
    action: Action,
}
impl Row {
    fn new(label: &str, glyph: &'static str, action: Action) -> Self {
        Self {
            label: label.to_owned(),
            glyph,
            action,
        }
    }
    fn heading(label: &str) -> Self {
        Self::new(label, "", Action::Heading)
    }
}

pub struct Popup {
    pub index: Option<usize>,
    pub layer: Layer,
    pub at: POINT,
    pub size: SIZE,
    scale: f32,
    anchor: POINT,
    area: RECT,
    title: String,
    task: Option<task::Task>,
    usage: Option<Receiver<String>>,
    summary: Option<String>,
    rows: Vec<Row>,
    history: Option<Receiver<Vec<String>>>,
    hover: Option<usize>,
    pressed: Option<usize>,
    scroll: usize,
    capacity: usize,
    dirty: bool,
    front: HWND,
    owners: Vec<(isize, u32)>,
    clock: Instant,
    phase: Tween,
    highlight: Tween,
    strength: Tween,
    policy: Policy,
    pub closing: bool,
    pub moving: bool,
}

unsafe fn pid(h: HWND) -> u32 {
    let mut id = 0;
    GetWindowThreadProcessId(h, Some(&mut id));
    id
}
/// The menu starts at this fraction of its size, at the clicked icon.
const GROW_FROM: f32 = 0.3;
/// The longer travel from the icon needs a little more time than a plain fade.
const GROW_SECS: f64 = 0.22;
const SHRINK_SECS: f64 = 0.18;
/// From the window's edges to the glass, leaving room for its shadow.
const EDGE: [f32; 2] = [7., 6.];
/// From a row's highlight to the window's left edge.
const LEFT: f32 = EDGE[0] + INSET;
/// Headings line up with the icons' left edge.
const HEADING: f32 = LEFT + GLYPH - design::BODY * 0.5;
const BOTTOM: f32 = 8. + INSET;
impl Popup {
    pub unsafe fn new(
        item: Option<&Item>,
        index: Option<usize>,
        anchor: POINT,
        area: RECT,
        scale: f32,
        reduced: bool,
        locked: bool,
    ) -> Result<Self> {
        use Action::*;
        let front = GetForegroundWindow();
        let mut rows = Vec::new();
        let mut history = None;
        let mut title = "Dock".to_owned();
        let mut owners = Vec::new();
        let mut target = None;
        if item.is_some_and(Item::is_start) {
            title = "Start".into();
            rows.push(Row::new("Open Start", "\u{e8a7}", Direct));
        } else if let Some(app) = item.filter(|a| !a.divider()) {
            title = app.name.clone();
            owners = app
                .windows
                .iter()
                .filter_map(|&id| {
                    let process = pid(HWND(id as _));
                    (process != 0).then_some((id, process))
                })
                .collect();
            let current = owners
                .iter()
                .map(|&(id, _)| HWND(id as _))
                .min_by_key(|&h| (h != front, !IsIconic(h).as_bool()));
            if current.is_none() {
                rows.push(Row::new("Open", "\u{e8a7}", Direct));
            }
            let own = owners.iter().any(|&(_, p)| p == std::process::id());
            if current.is_some() && !own {
                rows.push(Row::new("New window", "\u{e710}", New));
            }
            if owners.len() > 1 {
                rows.push(Row::heading("Open windows"));
                for &(id, _) in &owners {
                    let mut buf = [0; 180];
                    let len = GetWindowTextW(HWND(id as _), &mut buf).max(0) as usize;
                    if len > 0 {
                        rows.push(Row::new(
                            &String::from_utf16_lossy(&buf[..len]),
                            "\u{e8a7}",
                            Window(id),
                        ));
                    }
                }
            }
            if !own {
                history = Some(recent::request(app));
            }
            rows.push(Row::heading("Dock"));
            if !app.path.starts_with(pins::APPS) {
                rows.push(Row::new("Show in File Explorer", "\u{e8b7}", Reveal));
            }
            if app.pin.is_some() {
                rows.push(Row::new("Unpin from Dock", "\u{e77a}", Unpin));
            } else {
                rows.push(Row::new(
                    if app.system {
                        "Keep in Venu"
                    } else {
                        "Pin to Dock"
                    },
                    "\u{e718}",
                    Pin,
                ));
            }
            if let Some(h) = current {
                rows.push(Row::new("Close window", "\u{e8bb}", Close(h.0 as isize)));
                if own {
                    rows.push(Row::new("Exit Venu", "\u{e7e8}", ExitVenu));
                } else if let Some(task) = task::Task::for_window(h.0 as isize, &app.target) {
                    target = Some(task);
                    rows.push(Row::new("End task", "\u{e7e8}", EndTask));
                }
            }
        } else if item.is_some_and(|i| i.pin.is_some()) {
            rows.push(Row::new("Remove separator", "\u{e74d}", Unpin));
        }
        let insert = rows
            .iter()
            .position(|r| matches!(r.action, Close(_)))
            .unwrap_or(rows.len());
        rows.insert(insert, Row::new("Add separator", "\u{e90e}", Separator));
        let lock = if locked {
            Row::new("Unlock Dock", "\u{e785}", ToggleLock)
        } else {
            Row::new("Lock Dock", "\u{e72e}", ToggleLock)
        };
        rows.insert(insert + 1, lock);
        rows.insert(insert + 2, Row::new("Dock settings", "\u{e713}", Settings));
        let mut popup = Self::from_rows(title, rows, anchor, area, scale, reduced)?;
        popup.index = index;
        popup.history = history;
        popup.owners = owners;
        popup.track(target);
        Ok(popup)
    }
    pub(super) fn track(&mut self, target: Option<task::Task>) {
        self.usage = target.as_ref().map(task::Task::summary);
        self.task = target;
        self.layout();
    }
    fn rows_top(&self) -> f32 {
        // Reserve both lines before the usage sample arrives so the menu stays put.
        if self.task.is_some() {
            66.
        } else {
            46.
        }
    }
    pub(super) unsafe fn for_center(
        title: String,
        actions: Vec<(&str, &'static str, super::center::Action)>,
        anchor: POINT,
        area: RECT,
        scale: f32,
        reduced: bool,
    ) -> Result<Self> {
        let rows = actions
            .into_iter()
            .map(|(name, glyph, action)| Row::new(name, glyph, Action::Center(action)))
            .collect();
        Self::from_rows(title, rows, anchor, area, scale, reduced)
    }
    unsafe fn from_rows(
        title: String,
        rows: Vec<Row>,
        anchor: POINT,
        area: RECT,
        scale: f32,
        reduced: bool,
    ) -> Result<Self> {
        let layer = Layer::new(false)?;
        let mut popup = Self {
            index: None,
            layer,
            at: POINT::default(),
            size: SIZE::default(),
            scale,
            anchor,
            area,
            title,
            rows,
            task: None,
            usage: None,
            summary: None,
            history: None,
            hover: None,
            pressed: None,
            scroll: 0,
            capacity: 0,
            dirty: true,
            front: GetForegroundWindow(),
            owners: Vec::new(),
            clock: Instant::now(),
            phase: Tween::settled(0.),
            highlight: Tween::settled(0.),
            strength: Tween::settled(0.),
            policy: Policy {
                reduced,
                keyboard: false,
            },
            closing: false,
            moving: true,
        };
        popup.layout();
        popup.open();
        Ok(popup)
    }
    unsafe fn open(&mut self) {
        if self.closing {
            let h = self.layer.hwnd;
            SetWindowLongW(
                h,
                GWL_EXSTYLE,
                GetWindowLongW(h, GWL_EXSTYLE) & !(WS_EX_TRANSPARENT.0 as i32),
            );
            self.closing = false;
            self.dirty = true;
        }
        self.phase.retarget(
            1.,
            self.clock.elapsed().as_secs_f64(),
            self.policy.secs(GROW_SECS, false),
            FEEDBACK,
        );
    }
    pub unsafe fn toggle(&mut self) {
        if self.closing {
            self.open();
        } else {
            self.close_menu();
        }
    }
    pub unsafe fn close_menu(&mut self) {
        if self.closing {
            return;
        }
        self.closing = true;
        self.history = None;
        self.pressed = None;
        self.dirty = true;
        self.phase.retarget(
            0.,
            self.clock.elapsed().as_secs_f64(),
            self.policy.secs(SHRINK_SECS, false),
            FEEDBACK,
        );
        let h = self.layer.hwnd;
        SetWindowLongW(
            h,
            GWL_EXSTYLE,
            GetWindowLongW(h, GWL_EXSTYLE) | WS_EX_TRANSPARENT.0 as i32,
        );
    }
    fn in_center(&self) -> bool {
        self.rows
            .first()
            .is_some_and(|r| matches!(r.action, Action::Center(_)))
    }
    fn layout(&mut self) {
        let s = self.scale;
        let top = self.rows_top();
        let above = self.anchor.y - self.area.top;
        let below = self.area.bottom - self.anchor.y;
        // Open downwards on the first tray row when opening upwards would
        // put the last command under the cursor.
        let down = self.in_center()
            && below > above
            && (above as f32) < (top + BOTTOM + ROW * self.rows.len() as f32) * s;
        let room = (if self.in_center() {
            above + below
        } else {
            above
        }) as f32
            / s;
        self.capacity = (((room - top - BOTTOM) / ROW).floor() as usize)
            .max(1)
            .min(self.rows.len());
        let width = (276. * s).round() as i32;
        let height = ((top + BOTTOM + ROW * self.capacity as f32) * s).ceil() as i32;
        self.size = SIZE {
            cx: width,
            cy: height,
        };
        self.at = POINT {
            x: (self.anchor.x - width / 2).clamp(
                self.area.left,
                (self.area.right - width).max(self.area.left),
            ),
            y: if down {
                self.anchor.y.min(self.area.bottom - height)
            } else {
                (self.anchor.y - height).max(self.area.top)
            },
        };
        self.dirty = true;
    }
    pub fn contains(&self, p: POINT) -> bool {
        !self.closing
            && p.x >= self.at.x
            && p.x < self.at.x + self.size.cx
            && p.y >= self.at.y
            && p.y < self.at.y + self.size.cy
    }
    fn hit(&self, p: POINT) -> Option<usize> {
        if !self.contains(p) {
            return None;
        }
        let y = (p.y - self.at.y) as f32 / self.scale - self.rows_top();
        if y < 0. || y >= ROW * self.capacity as f32 {
            return None;
        }
        let i = self.scroll + (y / ROW) as usize;
        (self.rows[i].action != Action::Heading).then_some(i)
    }
    pub fn down(&mut self, p: POINT) {
        self.pressed = self.hit(p);
    }
    pub fn up(&mut self, p: POINT) -> Option<Action> {
        let i = self.pressed.take()?;
        (self.hit(p) == Some(i)).then(|| self.rows[i].action.clone())
    }
    pub unsafe fn active(&mut self, p: POINT, dock: HWND) -> bool {
        if GetAsyncKeyState(VK_ESCAPE.0 as i32) < 0 {
            self.policy.keyboard = true;
            self.phase = Tween::settled(0.);
            self.strength = Tween::settled(0.);
            self.highlight = Tween::settled(0.);
            return false;
        }
        if GetForegroundWindow() != self.front {
            return false;
        }
        let outside = !self.contains(p) && WindowFromPoint(p) != dock;
        !(outside
            && (GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0
                || GetAsyncKeyState(VK_RBUTTON.0 as i32) < 0))
    }
    pub unsafe fn valid(&self, id: isize) -> bool {
        let h = HWND(id as _);
        self.owners
            .iter()
            .any(|&(old, p)| id == old && pid(h) == p && IsWindowVisible(h).as_bool())
    }
    pub unsafe fn close(&self, id: isize) {
        if let Some(task) = &self.task {
            task.run(task::Command::Close, Some(id));
            return;
        }
        if self.valid(id) {
            let _ = PostMessageW(HWND(id as _), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    pub unsafe fn exit_venu(&self) {
        if self
            .owners
            .iter()
            .any(|&(id, p)| p == std::process::id() && self.valid(id))
        {
            super::prepare_exit();
            std::process::exit(0);
        }
    }
    pub fn end_task(&self) {
        if let Some(task) = &self.task {
            task.run(task::Command::End, None);
        }
    }
    /// The app's windows when the menu opened.
    pub fn windows(&self) -> impl Iterator<Item = isize> + '_ {
        self.owners.iter().map(|&(id, _)| id)
    }
    pub fn scroll(&mut self, delta: isize) {
        let max = self.rows.len() - self.capacity;
        self.scroll = self.scroll.saturating_add_signed(delta).min(max);
        self.pressed = None;
        self.dirty = true;
    }
    pub unsafe fn update(&mut self, p: POINT, cfg: &Styled) -> Result<()> {
        // A new reading arrives every second while the menu is open.
        if let Some(rx) = &self.usage {
            match rx.try_recv() {
                Ok(info) => {
                    self.dirty |= self.summary.as_ref() != Some(&info);
                    self.summary = Some(info);
                }
                Err(TryRecvError::Disconnected) => self.usage = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        // Grow upward when history arrives. Keep the bottom action rows fixed.
        let stable = self
            .hit(p)
            .is_some_and(|i| self.rows[..i].iter().any(|r| r.action == Action::Heading));
        if self.pressed.is_none()
            && (!self.contains(p) || stable && self.capacity == self.rows.len())
        {
            if let Some(rx) = &self.history {
                match rx.try_recv() {
                    Ok(paths) => {
                        self.history = None;
                        if !paths.is_empty() {
                            let index = self
                                .rows
                                .iter()
                                .position(|r| r.action == Action::Heading)
                                .unwrap_or(1);
                            self.rows.insert(index, Row::heading("Recent"));
                            for (n, path) in paths.into_iter().enumerate() {
                                let name = shelf::display_name(&path);
                                self.rows.insert(
                                    index + 1 + n,
                                    Row::new(&name, "\u{e8a5}", Action::File(path)),
                                );
                            }
                            self.layout();
                        }
                    }
                    Err(TryRecvError::Disconnected) => self.history = None,
                    Err(TryRecvError::Empty) => {}
                }
            }
        }
        let now = self.clock.elapsed().as_secs_f64();
        let hover = self.hit(p).filter(|_| super::mouse_hover());
        if self.hover != hover || self.dirty {
            // A slow start on every row leaves the highlight several rows behind.
            // Start moving on the first frame and retarget from what was drawn.
            let travel = self.policy.secs(0.10, true);
            if let Some(i) = hover {
                let y = self.rows_top() + (i - self.scroll) as f32 * ROW;
                if self.strength.value(now) == 0. || travel == 0. {
                    self.highlight = Tween::settled(y);
                } else {
                    self.highlight.retarget(y, now, travel, FEEDBACK);
                }
            }
            self.strength.retarget(
                if hover.is_some() { 1. } else { 0. },
                now,
                self.policy.secs(PRESS_SECS, false),
                FEEDBACK,
            );
            self.dirty = true;
            self.hover = hover;
        }
        let was_moving = self.moving;
        // Closing ends when the panel disappears. A late mouse-leave
        // must never keep an invisible menu alive for a second animation.
        self.moving = !self.phase.done(now)
            || (!self.closing && (!self.strength.done(now) || !self.highlight.done(now)));
        if self.dirty || was_moving || self.moving {
            self.draw(cfg, now)?;
            self.dirty = false;
        }
        Ok(())
    }

    unsafe fn draw(&mut self, cfg: &Styled, now: f64) -> Result<()> {
        let s = self.scale;
        let width = self.size.cx as f32;
        let height = self.size.cy as f32;
        let t = self.layer.begin(self.size)?;
        let progress = self.phase.value(now);
        // Tray menus stay close to full size and pivot at the click.
        let from = if self.in_center() { 0.95 } else { GROW_FROM };
        let k = if self.policy.reduced {
            1.
        } else {
            from + (1. - from) * progress
        };
        // Fade in over the first part of the growth so the small menu is
        // already readable as it leaves the icon.
        let opacity = if self.policy.reduced {
            progress
        } else {
            (progress * 2.5).min(1.)
        };
        let pivot = (self.anchor.x - self.at.x) as f32;
        t.SetTransform(&Matrix3x2 {
            M11: k,
            M22: k,
            M31: pivot * (1. - k),
            M32: (self.anchor.y - self.at.y) as f32 * (1. - k),
            ..Default::default()
        });
        let b = t.CreateSolidColorBrush(&color(0., 0.1), None)?;
        let rad = design::panel_corner(cfg.roundness) * s;
        let [x, y] = EDGE.map(|n| n * s);
        let (w, h) = (width - 2. * x, height - 14. * s);
        for d in [1., 3., 5.].map(|d| d * s) {
            t.FillRoundedRectangle(
                &round(
                    rect(x - d, y + 2. * s - d, w + 2. * d, h - s + 2. * d),
                    rad + d,
                ),
                &b,
            );
        }
        self.layer.glass(
            &t,
            self.at,
            self.size,
            &round(rect(x, y, w, h), rad),
            design::panel_tint(cfg.opacity),
        )?;
        let engine = &self.layer.text;
        let format = |family: &str, size: f32, weight| engine.format(family, size * s, weight);
        let font = &cfg.look.font;
        let heading = format(font, design::HEADING, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
        let body = format(font, design::BODY, DWRITE_FONT_WEIGHT_NORMAL)?;
        let section = format(font, design::SMALL, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
        let symbols = format(engine.icons, design::BODY, DWRITE_FONT_WEIGHT_NORMAL)?;
        TextEngine::center(&symbols);
        engine.set_ellipsis(&heading);
        engine.set_ellipsis(&body);
        engine.set_ellipsis(&section);
        let text =
            |value: &str, fmt: &IDWriteTextFormat, x: f32, cy: f32, max: f32| -> Result<()> {
                let l = engine.layout(value, fmt, max, 26. * s)?;
                let (_, h) = TextEngine::measure(&l);
                t.DrawTextLayout(
                    D2D_POINT_2F { x, y: cy - h * 0.5 },
                    &l,
                    &b,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
                Ok(())
            };
        b.SetColor(&color(1., design::HIGH));
        let top = self.rows_top();
        let line = width - 2. * HEADING * s;
        text(&self.title, &heading, HEADING * s, 24. * s, line)?;
        if let Some(task) = &self.task {
            b.SetColor(&color(1., design::MID));
            text(
                self.summary.as_deref().unwrap_or_else(|| task.name()),
                &section,
                HEADING * s,
                44. * s,
                line,
            )?;
        }
        b.SetColor(&color(1., design::SEPARATOR));
        t.FillRectangle(&rect(x, (top - 4.) * s, w, s), &b);
        let intensity = self.strength.value(now);
        if intensity > 0. {
            b.SetColor(&color(1., design::HOVER_FILL * intensity));
            t.FillRoundedRectangle(
                &round(
                    rect(
                        LEFT * s,
                        self.highlight.value(now) * s,
                        width - 2. * LEFT * s,
                        ROW * s,
                    ),
                    design::inner_corner(design::CONTROL, cfg.roundness) * s,
                ),
                &b,
            );
        }
        for (j, row) in self
            .rows
            .iter()
            .skip(self.scroll)
            .take(self.capacity)
            .enumerate()
        {
            let y = (top + j as f32 * ROW) * s;
            let cy = y + ROW * s * 0.5;
            let selected = self.hover == Some(self.scroll + j);
            if row.action == Action::Heading {
                b.SetColor(&color(1., design::LOW));
                text(&row.label, &section, HEADING * s, cy, line)?;
                continue;
            }
            if matches!(
                row.action,
                Action::EndTask
                    | Action::ExitVenu
                    | Action::Center(super::center::Action::Task(_, task::Command::End))
            ) {
                b.SetColor(&ink(design::DANGER, 1.));
            } else {
                b.SetColor(&color(1., if selected { 1. } else { design::HIGH }));
            }
            let column = 2. * GLYPH * s;
            text(row.glyph, &symbols, LEFT * s, cy, column)?;
            let x = (LEFT + LABEL) * s;
            text(&row.label, &body, x, cy, width - x - (LEFT + INSET) * s)?;
        }
        if self.capacity < self.rows.len() {
            let k = self.capacity as f32 * ROW * s / self.rows.len() as f32;
            b.SetColor(&color(1., 0.48));
            t.FillRoundedRectangle(
                &round(
                    rect(
                        width - 12. * s,
                        top * s + self.scroll as f32 * k,
                        2. * s,
                        self.capacity as f32 * k,
                    ),
                    s,
                ),
                &b,
            );
        }
        t.EndDraw(None, None)?;
        self.layer
            .present_alpha(self.at, self.size, (opacity * 255.).round() as u8)
    }
}

#[test]
#[ignore = "renders a glass menu offscreen and checks its hit targets"]
fn popup_probe() {
    unsafe {
        let app = Item {
            path: "sample.exe".into(),
            target: "sample.exe".into(),
            name: "Photo Viewer".into(),
            icon: None,
            pin: None,
            system: false,
            windows: vec![],
        };
        let area = RECT {
            left: -30000,
            top: -30000,
            right: -28080,
            bottom: -28920,
        };
        let mut menu = Popup::new(
            Some(&app),
            Some(0),
            POINT {
                x: -29980,
                y: -29000,
            },
            area,
            1.25,
            false,
            true,
        )
        .unwrap();
        assert!(menu
            .rows
            .iter()
            .any(|r| r.label == "Unlock Dock" && r.action == Action::ToggleLock));
        let unlocked = Popup::new(None, None, menu.at, area, 1.25, false, false).unwrap();
        assert!(unlocked
            .rows
            .iter()
            .any(|r| r.label == "Lock Dock" && r.action == Action::ToggleLock));
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(vec![
            r"C:\Samples\Snowfall.png".into(),
            r"C:\Samples\Holiday postcard.jpg".into(),
        ])
        .unwrap();
        menu.clock -= std::time::Duration::from_secs(1);
        menu.history = Some(rx);
        menu.rows
            .push(Row::new("Close window", "\u{e8bb}", Action::Close(0)));
        menu.rows
            .push(Row::new("End task", "\u{e7e8}", Action::EndTask));
        menu.track(Some(task::Task::example()));
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send("CPU 12.4%  ·  RAM 1023 MB  ·  GPU 10.5%".into())
            .unwrap();
        menu.usage = Some(rx);
        let cfg = Styled::default();
        menu.update(POINT::default(), &cfg).unwrap();
        assert_eq!(menu.at.x, area.left);
        let p = POINT {
            x: menu.at.x + 32,
            y: menu.at.y + ((menu.rows_top() + ROW * 0.5) * menu.scale) as i32,
        };
        assert_eq!(
            menu.hit(POINT {
                y: menu.at.y + (43. * menu.scale) as i32,
                ..p
            }),
            None
        );
        menu.update(p, &cfg).unwrap();
        menu.clock -= std::time::Duration::from_millis(200);
        menu.update(p, &cfg).unwrap();
        assert!(!menu.moving);
        menu.down(p);
        assert_eq!(menu.up(p), Some(Action::Direct));
        assert!(menu
            .rows
            .iter()
            .any(|r| matches!(r.action, Action::File(_))));
        let mut bytes = vec![];
        let (w, h) = (menu.size.cx as u32, menu.size.cy as u32);
        menu.layer.surface.read_rgba(w, h, &mut bytes);
        image::save_buffer(
            std::env::temp_dir().join("venu-glass-menu.png"),
            &bytes,
            w,
            h,
            image::ColorType::Rgba8,
        )
        .unwrap();
        let end = POINT {
            x: p.x,
            y: menu.at.y + menu.size.cy - 36,
        };
        assert_eq!(menu.rows[menu.hit(end).unwrap()].action, Action::EndTask);
        let y0 = menu.highlight.value(menu.clock.elapsed().as_secs_f64());
        menu.update(end, &cfg).unwrap();
        assert!(menu.moving);
        let start = menu.clock.elapsed().as_secs_f64();
        let y1 = menu.highlight.value(start + 0.035);
        let destination = menu.highlight.value(start + 0.100);
        assert!(y1 > y0 + (destination - y0) * 0.5);
        menu.clock -= std::time::Duration::from_millis(35);
        menu.update(p, &cfg).unwrap();
        menu.close_menu();
        assert!(!menu.contains(p));
        menu.clock -= std::time::Duration::from_millis(40);
        let halfway = menu.phase.value(menu.clock.elapsed().as_secs_f64());
        assert!(halfway > 0. && halfway < 1.);
        menu.toggle();
        assert!(menu.contains(p));
        assert!((menu.phase.value(menu.clock.elapsed().as_secs_f64()) - halfway).abs() < 0.05);
        menu.close_menu();
        menu.clock -= std::time::Duration::from_millis(200);
        menu.update(p, &cfg).unwrap();
        assert!(!menu.moving);
    }
}
