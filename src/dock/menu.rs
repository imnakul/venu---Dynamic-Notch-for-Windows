//! Non-activating Dock menu. Keep the active app in front so a direct
//! double-click can still minimize it. Reuse the Dock's native glass surface.
use super::{
    apps::Item,
    pins, recent,
    render::{color, radius, rect, round},
    shelf, Config, Layer,
};
use crate::notch::text::TextEngine;
use std::{
    sync::mpsc::{Receiver, TryRecvError},
    time::Instant,
};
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
    Heading,
    Direct,
    New,
    Window(isize),
    File(String),
    Reveal,
    Pin,
    Unpin,
    Separator,
    Settings,
    Close(isize),
    Exit,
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
    pub opened: Instant,
    pub left: bool,
    pub layer: Layer,
    pub at: POINT,
    pub size: SIZE,
    scale: f32,
    anchor: POINT,
    area: RECT,
    title: String,
    rows: Vec<Row>,
    history: Option<Receiver<Vec<String>>>,
    hover: Option<usize>,
    pressed: Option<usize>,
    scroll: usize,
    capacity: usize,
    dirty: bool,
    front: HWND,
    owners: Vec<(isize, u32)>,
}

unsafe fn pid(h: HWND) -> u32 {
    let mut id = 0;
    GetWindowThreadProcessId(h, Some(&mut id));
    id
}
const ROW: f32 = 31.;
const TOP: f32 = 44.;
const BOTTOM: f32 = 14.;
impl Popup {
    pub unsafe fn new(
        item: Option<&Item>,
        index: Option<usize>,
        left: bool,
        anchor: POINT,
        area: RECT,
        scale: f32,
    ) -> Result<Self> {
        use Action::*;
        let front = GetForegroundWindow();
        let mut rows = Vec::new();
        let mut history = None;
        let mut title = "Dock".to_owned();
        let mut owners = Vec::new();
        if let Some(app) = item.filter(|a| !a.divider()) {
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
            let (text, icon) = match current {
                None => ("Open", "\u{e8a7}"),
                Some(h) if IsIconic(h).as_bool() => ("Restore", "\u{e923}"),
                Some(h) if h == front => ("Minimize", "\u{e921}"),
                _ => ("Show window", "\u{e8a7}"),
            };
            rows.push(Row::new(text, icon, Direct));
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
                rows.push(Row::new(
                    if own { "Exit Venu" } else { "Exit app" },
                    "\u{e7e8}",
                    Exit,
                ));
            }
        } else if item.is_some_and(|i| i.pin.is_some()) {
            rows.push(Row::new("Remove separator", "\u{e74d}", Unpin));
        }
        let insert = rows
            .iter()
            .position(|r| matches!(r.action, Close(_)))
            .unwrap_or(rows.len());
        rows.insert(insert, Row::new("Add separator", "\u{e90e}", Separator));
        rows.insert(insert + 1, Row::new("Dock settings", "\u{e713}", Settings));
        let layer = Layer::new(false)?;
        let mut popup = Self {
            index,
            opened: Instant::now(),
            left,
            layer,
            at: POINT::default(),
            size: SIZE::default(),
            scale,
            anchor,
            area,
            title,
            rows,
            history,
            hover: None,
            pressed: None,
            scroll: 0,
            capacity: 0,
            dirty: true,
            front,
            owners,
        };
        popup.layout();
        Ok(popup)
    }
    fn layout(&mut self) {
        let s = self.scale;
        let room = (self.anchor.y - self.area.top) as f32 / s;
        self.capacity = (((room - TOP - BOTTOM) / ROW).floor() as usize)
            .max(1)
            .min(self.rows.len());
        let width = (276. * s).round() as i32;
        let height = ((TOP + BOTTOM + ROW * self.capacity as f32) * s).ceil() as i32;
        self.size = SIZE {
            cx: width,
            cy: height,
        };
        self.at = POINT {
            x: (self.anchor.x - width / 2).clamp(
                self.area.left,
                (self.area.right - width).max(self.area.left),
            ),
            y: self.anchor.y - height,
        };
        self.dirty = true;
    }
    pub fn contains(&self, p: POINT) -> bool {
        p.x >= self.at.x
            && p.x < self.at.x + self.size.cx
            && p.y >= self.at.y
            && p.y < self.at.y + self.size.cy
    }
    pub fn double(&self, hit: Option<usize>) -> bool {
        self.left
            && hit == self.index
            && hit.is_some()
            && self.opened.elapsed().as_millis() <= unsafe { GetDoubleClickTime() } as u128
    }
    fn hit(&self, p: POINT) -> Option<usize> {
        if !self.contains(p) {
            return None;
        }
        let y = (p.y - self.at.y) as f32 / self.scale - TOP;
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
    pub unsafe fn active(&self, p: POINT, dock: HWND) -> bool {
        if GetForegroundWindow() != self.front || GetAsyncKeyState(VK_ESCAPE.0 as i32) < 0 {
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
        if self.valid(id) {
            let _ = PostMessageW(HWND(id as _), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    pub unsafe fn exit(&self) {
        for &(id, p) in &self.owners {
            if p == std::process::id() && self.valid(id) {
                super::prepare_exit();
                std::process::exit(0);
            }
            self.close(id);
        }
    }
    pub fn scroll(&mut self, delta: isize) {
        let max = self.rows.len() - self.capacity;
        self.scroll = self.scroll.saturating_add_signed(delta).min(max);
        self.pressed = None;
        self.dirty = true;
    }
    pub unsafe fn update(&mut self, p: POINT, cfg: &Config) -> Result<()> {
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
        let hover = self.hit(p);
        if self.dirty || self.hover != hover {
            self.hover = hover;
            self.draw(cfg)?;
            self.dirty = false;
        }
        Ok(())
    }

    unsafe fn draw(&mut self, cfg: &Config) -> Result<()> {
        let s = self.scale;
        let width = self.size.cx as f32;
        let height = self.size.cy as f32;
        let t = self.layer.begin(self.size)?;
        let b = t.CreateSolidColorBrush(&color(0., 0.1), None)?;
        let rad = radius(48. * s, cfg.roundness);
        for d in [1., 3., 5.] {
            t.FillRoundedRectangle(
                &round(
                    rect(7. - d, 9. - d, width - 14. + 2. * d, height - 15. + 2. * d),
                    rad + d,
                ),
                &b,
            );
        }
        let glass = round(rect(7., 6., width - 14., height - 14.), rad);
        self.layer.glass(
            &t,
            self.at,
            self.size,
            &glass,
            0.63 + cfg.opacity.min(90) as f32 * 0.002,
        )?;
        let engine = &self.layer.text;
        let heading = engine.format("Segoe UI", 14. * s, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
        let body = engine.format("Segoe UI", 13. * s, DWRITE_FONT_WEIGHT_NORMAL)?;
        let section = engine.format("Segoe UI", 11.5 * s, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
        let symbols = engine.format("Segoe MDL2 Assets", 13. * s, DWRITE_FONT_WEIGHT_NORMAL)?;
        engine.set_ellipsis(&heading);
        engine.set_ellipsis(&body);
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
        b.SetColor(&color(1., 0.97));
        text(&self.title, &heading, 23. * s, 25. * s, width - 46. * s)?;
        b.SetColor(&color(1., 0.16));
        t.FillRectangle(&rect(19. * s, 39. * s, width - 38. * s, 1.), &b);
        for (j, row) in self
            .rows
            .iter()
            .skip(self.scroll)
            .take(self.capacity)
            .enumerate()
        {
            let y = (TOP + j as f32 * ROW) * s;
            let cy = y + ROW * s * 0.5;
            let selected = self.hover == Some(self.scroll + j);
            if row.action == Action::Heading {
                b.SetColor(&color(1., 0.64));
                text(&row.label, &section, 23. * s, cy, width - 46. * s)?;
                continue;
            }
            if selected {
                b.SetColor(&color(1., 0.17));
                t.FillRoundedRectangle(
                    &round(rect(13. * s, y, width - 26. * s, ROW * s), rad.min(10. * s)),
                    &b,
                );
            }
            if row.action == Action::Exit {
                b.SetColor(&D2D1_COLOR_F {
                    r: 1.,
                    g: 0.67,
                    b: 0.66,
                    a: 1.,
                });
            } else {
                b.SetColor(&color(1., if selected { 1. } else { 0.93 }));
            }
            text(row.glyph, &symbols, 23. * s, cy, 19. * s)?;
            text(&row.label, &body, 48. * s, cy, width - 69. * s)?;
        }
        if self.capacity < self.rows.len() {
            let k = self.capacity as f32 * ROW * s / self.rows.len() as f32;
            b.SetColor(&color(1., 0.48));
            t.FillRoundedRectangle(
                &round(
                    rect(
                        width - 11. * s,
                        TOP * s + self.scroll as f32 * k,
                        2. * s,
                        self.capacity as f32 * k,
                    ),
                    s,
                ),
                &b,
            );
        }
        t.EndDraw(None, None)?;
        self.layer.present(self.at, self.size)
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
            true,
            POINT {
                x: -29980,
                y: -29000,
            },
            area,
            1.25,
        )
        .unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(vec![
            r"C:\Samples\Snowfall.png".into(),
            r"C:\Samples\Holiday postcard.jpg".into(),
        ])
        .unwrap();
        menu.history = Some(rx);
        menu.rows
            .push(Row::new("Close window", "\u{e8bb}", Action::Close(0)));
        menu.rows
            .push(Row::new("Exit app", "\u{e7e8}", Action::Exit));
        let cfg = Config::default();
        menu.update(POINT::default(), &cfg).unwrap();
        assert_eq!(menu.at.x, area.left);
        assert!(menu.double(Some(0)));
        assert!(!menu.double(Some(1)));
        let p = POINT {
            x: menu.at.x + 32,
            y: menu.at.y + 72,
        };
        menu.update(p, &cfg).unwrap();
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
    }
}
