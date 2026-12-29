//! A row of window snapshots above a Dock icon, one per window of the app.
//! Each snapshot is taken once, in the background, after the pointer rests;
//! nothing polls a window for video frames or writes pixels to disk.
use super::{
    apps::Item,
    genie,
    render::{color, rect, round},
    Dock, Layer, Layout, Styled,
};
use crate::{
    design,
    notch::{shelf::Icon, text::TextEngine},
};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
        Arc,
    },
    time::Instant,
};
use windows::{
    core::Result,
    Foundation::Numerics::Matrix3x2,
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::DWRITE_FONT_WEIGHT_SEMI_BOLD,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
        },
        UI::WindowsAndMessaging::*,
    },
};

static BUSY: AtomicBool = AtomicBool::new(false);
/// At most this many snapshots side by side; the rest scroll sideways.
const VISIBLE: usize = 4;
/// Retries for a window whose snapshot failed, before it shows its icon.
const TRIES: u8 = 2;
/// The row stays this long after the pointer leaves it and its icon, so a
/// quick or slanted move between them doesn't close it.
const LINGER_MS: u128 = 250;

enum Pic {
    Waiting,
    Loading(Receiver<Option<Icon>>),
    Ready(Arc<Icon>),
    /// No snapshot: protected, hung, minimized without a saved image, or failed.
    Missing,
}
impl Pic {
    fn resolved(&self) -> bool {
        matches!(self, Self::Ready(_) | Self::Missing)
    }
}

struct Slot {
    id: isize,
    pid: u32,
    minimized: bool,
    title: String,
    pic: Pic,
    tries: u8,
    bitmap: Option<ID2D1Bitmap>,
}

unsafe fn eligible(id: isize) -> Option<(u32, bool)> {
    let h = HWND(id as _);
    let mut pid = 0;
    if GetWindowThreadProcessId(h, Some(&mut pid)) == 0
        || !IsWindowVisible(h).as_bool()
        || !genie::allowed(h)
    {
        return None;
    }
    Some((pid, IsIconic(h).as_bool()))
}

unsafe fn title(id: isize) -> String {
    let mut buf = [0u16; 256];
    let n = GetWindowTextW(HWND(id as _), &mut buf).max(0) as usize;
    String::from_utf16_lossy(&buf[..n])
}

/// Sizes of the row, in physical pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Grid {
    shown: usize,
    slot: f32,
    thumb: f32,
    pad: f32,
    gap: f32,
    size: SIZE,
}
impl Grid {
    fn new(count: usize, aspect: Option<f32>, area: RECT, s: f32) -> Self {
        let (pad, gap) = (12. * s, 12. * s);
        let single = count == 1;
        let room = (area.right - area.left) as f32 - 2. * pad;
        let mut slot = if single { 228. * s } else { 176. * s };
        let fits = ((room + gap) / (slot + gap)).floor().max(1.) as usize;
        let shown = count.clamp(1, VISIBLE).min(fits);
        slot = slot.min((room - gap * (shown - 1) as f32) / shown as f32);
        let thumb = match aspect.filter(|_| single) {
            Some(k) => (slot * k).min(146. * s),
            None => 104. * s,
        };
        let bar = if count > shown { 8. * s } else { 0. };
        Self {
            shown,
            slot,
            thumb,
            pad,
            gap,
            size: SIZE {
                cx: (2. * pad + shown as f32 * slot + (shown - 1) as f32 * gap).ceil() as i32,
                cy: (pad + thumb + 38. * s + bar).ceil() as i32,
            },
        }
    }
    /// Which visible column `x` (relative to the row) falls in.
    fn column(&self, x: f32) -> Option<usize> {
        let x = x - self.pad + self.gap * 0.5;
        let j = (x / (self.slot + self.gap)).floor();
        (j >= 0. && (j as usize) < self.shown).then_some(j as usize)
    }
}

#[derive(Default)]
pub struct Preview {
    app: Option<(String, usize)>,
    since: Option<Instant>,
    left: Option<Instant>,
    slots: Vec<Slot>,
    layer: Option<Layer>,
    grid: Option<Grid>,
    at: POINT,
    anchor: Option<POINT>,
    hover: Option<usize>,
    scroll: usize,
    dirty: bool,
}
impl Preview {
    pub fn visible(&self) -> bool {
        self.layer.is_some()
    }
    /// Open, but about to close because the pointer left. Keep ticking.
    pub fn lingering(&self) -> bool {
        self.left.is_some() && self.layer.is_some()
    }
    pub fn clear(&mut self) -> bool {
        self.app = None;
        self.since = None;
        self.left = None;
        self.slots.clear();
        self.anchor = None;
        self.grid = None;
        self.hover = None;
        self.scroll = 0;
        self.layer.take().is_some()
    }
    fn bounds(&self) -> Option<RECT> {
        let g = self.grid.filter(|_| self.layer.is_some())?;
        Some(RECT {
            left: self.at.x,
            top: self.at.y,
            right: self.at.x + g.size.cx,
            bottom: self.at.y + g.size.cy,
        })
    }
    pub fn contains(&self, p: POINT) -> bool {
        self.bounds()
            .is_some_and(|r| p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom)
    }
    /// The app whose row is open, while the pointer is on the row or on the
    /// bridge between the row and the icon, so moving up to it keeps it open.
    pub fn holding(&self, p: POINT, dock: &[Item]) -> Option<usize> {
        let r = self.bounds()?;
        let anchor = self.anchor?;
        let (path, i) = self.app.as_ref()?;
        let m = (r.bottom - r.top) / 12;
        let bottom = anchor.y.max(r.bottom) + 2;
        (p.x >= r.left - m && p.x < r.right + m && p.y >= r.top - m && p.y < bottom)
            .then_some(*i)
            .filter(|&i| dock.get(i).is_some_and(|item| &item.path == path))
    }
    pub fn scroll(&mut self, delta: isize) {
        let Some(g) = self.grid else { return };
        let max = self.slots.len().saturating_sub(g.shown);
        let next = (self.scroll as isize + delta).clamp(0, max as isize) as usize;
        if next != self.scroll {
            self.scroll = next;
            self.hover = None;
            self.dirty = true;
        }
    }
    /// The window under `p`, and the Dock icon it belongs to.
    pub fn pick(&self, p: POINT) -> Option<(HWND, usize)> {
        let (_, i) = self.app.as_ref()?;
        let g = self.grid.filter(|_| self.contains(p))?;
        let slot = self
            .slots
            .get(self.scroll + g.column((p.x - self.at.x) as f32)?)?;
        Some((HWND(slot.id as _), *i))
    }

    /// Match the slots to the app's windows, keeping snapshots already taken.
    unsafe fn sync(&mut self, app: &Item, genie: &genie::Genie) {
        let mut slots = Vec::with_capacity(app.windows.len());
        for &id in &app.windows {
            let Some((pid, minimized)) = eligible(id) else {
                continue;
            };
            let old = self
                .slots
                .iter()
                .position(|s| s.id == id && s.pid == pid && s.minimized == minimized);
            let mut slot = match old {
                Some(k) => self.slots.swap_remove(k),
                None => {
                    self.dirty = true;
                    Slot {
                        id,
                        pid,
                        minimized,
                        title: String::new(),
                        pic: Pic::Waiting,
                        tries: 0,
                        bitmap: None,
                    }
                }
            };
            let name = title(id);
            if slot.title != name {
                slot.title = name;
                self.dirty = true;
            }
            if minimized && !slot.pic.resolved() {
                slot.pic = match genie.minimized_snapshot(HWND(id as _)) {
                    Some(pic) => Pic::Ready(pic),
                    None => Pic::Missing,
                };
                self.dirty = true;
            }
            slots.push(slot);
        }
        self.dirty |= !self.slots.is_empty();
        self.slots = slots;
    }

    /// Collect a finished snapshot, or start the next one. One at a time.
    unsafe fn capture(&mut self) {
        for slot in &mut self.slots {
            let Pic::Loading(rx) = &slot.pic else {
                continue;
            };
            match rx.try_recv() {
                Err(TryRecvError::Empty) => return,
                Ok(Some(pic)) => slot.pic = Pic::Ready(Arc::new(pic)),
                _ => {
                    slot.tries += 1;
                    slot.pic = if slot.tries >= TRIES {
                        Pic::Missing
                    } else {
                        Pic::Waiting
                    };
                }
            }
            self.dirty = true;
            return;
        }
        // Visible windows first, then the ones scrolled out of view.
        let order = (self.scroll..self.slots.len()).chain(0..self.scroll);
        let Some(k) = order
            .into_iter()
            .find(|&k| matches!(self.slots[k].pic, Pic::Waiting))
        else {
            return;
        };
        if BUSY.swap(true, Ordering::AcqRel) {
            return;
        }
        let (id, pid) = (self.slots[k].id, self.slots[k].pid);
        let (tx, rx) = mpsc::channel();
        if std::thread::Builder::new()
            .name("Dock preview".into())
            .spawn(move || {
                let h = HWND(id as _);
                let mut owner = 0;
                GetWindowThreadProcessId(h, Some(&mut owner));
                let frame =
                    if owner == pid && !IsIconic(h).as_bool() && !IsHungAppWindow(h).as_bool() {
                        genie::snapshot(h, true).map(|(_, pic)| pic)
                    } else {
                        None
                    };
                BUSY.store(false, Ordering::Release);
                let _ = tx.send(frame);
            })
            .is_err()
        {
            BUSY.store(false, Ordering::Release);
            self.slots[k].pic = Pic::Missing;
            self.dirty = true;
        } else {
            self.slots[k].pic = Pic::Loading(rx);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub unsafe fn tick(
        &mut self,
        slot: Option<usize>,
        dock: &[Item],
        layout: Option<&Layout>,
        area: RECT,
        cfg: &Styled,
        genie: &genie::Genie,
        p: POINT,
    ) -> bool {
        let Some((i, l)) = slot.zip(layout) else {
            if self.layer.is_some()
                && self
                    .left
                    .get_or_insert_with(Instant::now)
                    .elapsed()
                    .as_millis()
                    < LINGER_MS
            {
                return false;
            }
            return self.clear();
        };
        self.left = None;
        let app = &dock[i];
        if app.windows.is_empty() {
            return self.clear();
        }
        if self.app.as_ref().is_none_or(|(path, _)| path != &app.path) {
            let dirty = self.clear();
            self.app = Some((app.path.clone(), i));
            self.since = Some(Instant::now());
            return dirty;
        }
        self.app = Some((app.path.clone(), i));
        if self.since.is_some_and(|t| t.elapsed().as_millis() < 200) {
            return false;
        }
        self.sync(app, genie);
        if self.slots.is_empty() {
            self.anchor = None;
            self.grid = None;
            return self.layer.take().is_some();
        }
        self.capture();
        // Wait for the first snapshot so the row doesn't open empty.
        if self.layer.is_none() && !self.slots.iter().any(|s| s.pic.resolved()) {
            return false;
        }
        let icon = Dock::icon_rect(l, i);
        let anchor = POINT {
            x: (icon.left + icon.right) / 2,
            y: l.at.y + l.rects.iter().map(|r| r.top).fold(l.plate.top, f32::min) as i32,
        };
        let aspect = match self.slots.first().map(|s| &s.pic) {
            Some(Pic::Ready(pic)) => Some(pic.height as f32 / pic.width.max(1) as f32),
            _ => None,
        };
        let grid = Grid::new(self.slots.len(), aspect, area, l.scale);
        self.scroll = self.scroll.min(self.slots.len() - grid.shown);
        let at = position(anchor, grid.size, area, l.scale);
        let hover = self
            .contains(p)
            .then(|| grid.column((p.x - at.x) as f32))
            .flatten()
            .map(|j| j + self.scroll)
            .filter(|&k| k < self.slots.len());
        let appeared = self.layer.is_none();
        if hover != self.hover || Some(grid) != self.grid || appeared {
            self.hover = hover;
            self.dirty = true;
        }
        if self.dirty {
            self.dirty = false;
            if Some(grid) != self.grid || self.layer.is_none() {
                self.layer = Layer::new(true).ok();
                for s in &mut self.slots {
                    s.bitmap = None;
                }
            }
            self.grid = Some(grid);
            self.at = at;
            self.anchor = Some(anchor);
            let ok = match &mut self.layer {
                Some(layer) => draw(
                    layer,
                    &mut self.slots,
                    &app.name,
                    app.icon.as_deref(),
                    grid,
                    self.scroll,
                    self.hover,
                    at,
                    l.scale,
                    cfg,
                )
                .is_ok(),
                None => false,
            };
            if !ok {
                self.layer = None;
                self.grid = None;
            }
            return appeared && self.layer.is_some();
        }
        if self.anchor != Some(anchor) || self.at != at {
            if let Some(layer) = &self.layer {
                layer.move_to(at);
            }
            self.at = at;
            self.anchor = Some(anchor);
        }
        false
    }
}

fn position(anchor: POINT, size: SIZE, area: RECT, s: f32) -> POINT {
    POINT {
        x: (anchor.x - size.cx / 2).clamp(area.left, (area.right - size.cx).max(area.left)),
        y: (anchor.y - size.cy - (8. * s) as i32).max(area.top),
    }
}

unsafe fn bitmap(t: &ID2D1DCRenderTarget, img: &Icon, alpha: bool) -> Result<ID2D1Bitmap> {
    t.CreateBitmap(
        D2D_SIZE_U {
            width: img.width,
            height: img.height,
        },
        Some(img.bgra.as_ptr().cast()),
        img.width * 4,
        &D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                // GDI does not guarantee an alpha channel for window captures.
                alphaMode: if alpha {
                    D2D1_ALPHA_MODE_PREMULTIPLIED
                } else {
                    D2D1_ALPHA_MODE_IGNORE
                },
            },
            dpiX: 96.,
            dpiY: 96.,
        },
    )
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw(
    layer: &mut Layer,
    slots: &mut [Slot],
    app: &str,
    icon: Option<&Icon>,
    g: Grid,
    scroll: usize,
    hover: Option<usize>,
    at: POINT,
    s: f32,
    cfg: &Styled,
) -> Result<()> {
    let (width, height) = (g.size.cx as f32, g.size.cy as f32);
    let t = layer.begin(g.size)?;
    let rad = design::panel_corner(cfg.roundness) * s;
    layer.glass(
        &t,
        at,
        g.size,
        &round(rect(1., 1., width - 2., height - 2.), rad),
        design::BACKDROP,
    )?;
    let inner = design::inner_corner(design::CONTROL, cfg.roundness) * s;
    let edge = 6. * s;
    let b = t.CreateSolidColorBrush(&color(1., 0.96), None)?;
    let fmt = layer.text.format(
        &cfg.look.font,
        design::BODY * s,
        DWRITE_FONT_WEIGHT_SEMI_BOLD,
    )?;
    layer.text.set_ellipsis(&fmt);
    let single = slots.len() == 1;
    let app_icon = match icon {
        Some(icon) => bitmap(&t, icon, true).ok(),
        None => None,
    };
    for j in 0..g.shown {
        let k = scroll + j;
        let Some(slot) = slots.get_mut(k) else { break };
        let x0 = g.pad + j as f32 * (g.slot + g.gap);
        if hover == Some(k) && !single {
            b.SetColor(&color(1., design::HOVER_FILL));
            t.FillRoundedRectangle(
                &round(
                    rect(
                        x0 - edge,
                        g.pad - edge,
                        g.slot + 2. * edge,
                        g.thumb + 32. * s + edge,
                    ),
                    design::inner_corner(design::CARD, cfg.roundness) * s,
                ),
                &b,
            );
        }
        let top = g.pad;
        if !single {
            // Every window gets the same frame, whatever its shape.
            b.SetColor(&color(1., 0.06));
            t.FillRoundedRectangle(&round(rect(x0, top, g.slot, g.thumb), inner), &b);
        }
        match &slot.pic {
            Pic::Ready(img) => {
                if slot.bitmap.is_none() {
                    slot.bitmap = bitmap(&t, img, false).ok();
                }
                if let Some(bmp) = &slot.bitmap {
                    let k = (g.slot / img.width as f32).min(g.thumb / img.height as f32);
                    let (w, h) = (img.width as f32 * k, img.height as f32 * k);
                    let (x, y) = (x0 + (g.slot - w) * 0.5, top + (g.thumb - h) * 0.5);
                    let brush = t.CreateBitmapBrush(bmp, None, None)?;
                    brush.SetTransform(&Matrix3x2 {
                        M11: k,
                        M22: k,
                        M31: x,
                        M32: y,
                        ..Default::default()
                    });
                    t.FillRoundedRectangle(&round(rect(x, y, w, h), inner), &brush);
                }
            }
            pic => {
                // A quiet card while the snapshot loads, or the app's icon
                // when there is no snapshot to show.
                if single {
                    b.SetColor(&color(1., 0.06));
                    t.FillRoundedRectangle(&round(rect(x0, top, g.slot, g.thumb), inner), &b);
                }
                if matches!(pic, Pic::Missing) {
                    if let Some(bmp) = &app_icon {
                        let size = (40. * s).min(g.thumb * 0.6);
                        t.DrawBitmap(
                            bmp,
                            Some(&rect(
                                x0 + (g.slot - size) * 0.5,
                                top + (g.thumb - size) * 0.5,
                                size,
                                size,
                            )),
                            1.,
                            D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                            None,
                        );
                    }
                }
            }
        }
        let label = if single || slot.title.is_empty() {
            app
        } else {
            &slot.title
        };
        let text = layer.text.layout(label, &fmt, g.slot - 12. * s, 24. * s)?;
        let (tw, th) = TextEngine::measure(&text);
        b.SetColor(&color(
            1.,
            if hover == Some(k) || single {
                design::HIGH
            } else {
                design::MID
            },
        ));
        t.DrawTextLayout(
            D2D_POINT_2F {
                x: x0 + (g.slot - tw) * 0.5,
                y: top + g.thumb + 16. * s - th * 0.5,
            },
            &text,
            &b,
            D2D1_DRAW_TEXT_OPTIONS_NONE,
        );
    }
    if slots.len() > g.shown {
        // Where the visible windows sit among all of them.
        let track = width - 2. * g.pad - 16. * s;
        let k = track / slots.len() as f32;
        b.SetColor(&color(1., design::TRACK_FILL));
        t.FillRoundedRectangle(
            &round(
                rect(g.pad + 8. * s, height - 11. * s, track, 3. * s),
                1.5 * s,
            ),
            &b,
        );
        b.SetColor(&color(1., design::MID));
        t.FillRoundedRectangle(
            &round(
                rect(
                    g.pad + 8. * s + scroll as f32 * k,
                    height - 11. * s,
                    g.shown as f32 * k,
                    3. * s,
                ),
                1.5 * s,
            ),
            &b,
        );
    }
    t.EndDraw(None, None)?;
    layer.present(at, g.size)
}

#[test]
#[ignore = "renders previews from a bundled sample, never a user's window"]
fn preview_probe() {
    let pixels = image::open("assets/settings-dusk.png").unwrap().to_rgba8();
    let mut img = Icon {
        width: pixels.width(),
        height: pixels.height(),
        bgra: pixels.into_raw(),
    };
    for p in img.bgra.chunks_exact_mut(4) {
        p.swap(0, 2);
    }
    let img = Arc::new(img);
    let area = RECT {
        left: -32000,
        top: -32000,
        right: -30000,
        bottom: -30000,
    };
    let slot = |n: isize, pic: Pic| Slot {
        id: n,
        pid: 1,
        minimized: false,
        title: format!("Window {n}"),
        pic,
        tries: 0,
        bitmap: None,
    };
    for (name, mut slots) in [
        ("single", vec![slot(1, Pic::Ready(img.clone()))]),
        (
            "row",
            vec![
                slot(1, Pic::Ready(img.clone())),
                slot(2, Pic::Missing),
                slot(3, Pic::Waiting),
                slot(4, Pic::Ready(img.clone())),
                slot(5, Pic::Ready(img.clone())),
            ],
        ),
    ] {
        unsafe {
            let aspect = Some(img.height as f32 / img.width as f32);
            let g = Grid::new(slots.len(), aspect, area, 1.5);
            let at = position(
                POINT {
                    x: -31000,
                    y: -30100,
                },
                g.size,
                area,
                1.5,
            );
            let scroll = usize::from(slots.len() > g.shown);
            let mut layer = Layer::new(true).unwrap();
            draw(
                &mut layer,
                &mut slots,
                "Venu Settings",
                None,
                g,
                scroll,
                Some(2),
                at,
                1.5,
                &Styled::default(),
            )
            .unwrap();
            let (w, h) = layer.surface.size();
            let mut data = vec![];
            layer.surface.read_rgba(w, h, &mut data);
            image::save_buffer(
                std::env::temp_dir().join(format!("venu-window-preview-{name}.png")),
                &data,
                w,
                h,
                image::ColorType::Rgba8,
            )
            .unwrap();
        }
    }
}

#[test]
fn preview_row_fits_the_screen_and_picks_the_right_column() {
    let wide = RECT {
        left: 0,
        top: 0,
        right: 2560,
        bottom: 1440,
    };
    let narrow = RECT { right: 500, ..wide };
    let one = Grid::new(1, Some(0.6), wide, 1.);
    assert_eq!(one.shown, 1);
    assert_eq!(one.thumb, 228. * 0.6);
    let row = Grid::new(7, None, wide, 1.5);
    assert_eq!(row.shown, VISIBLE);
    assert!(
        row.size.cy > Grid::new(4, None, wide, 1.5).size.cy,
        "room for the scroll bar"
    );
    let tight = Grid::new(6, None, narrow, 1.5);
    assert!(tight.size.cx <= 500);
    assert!(tight.shown >= 1);
    for j in 0..row.shown {
        let x = row.pad + j as f32 * (row.slot + row.gap) + row.slot * 0.5;
        assert_eq!(row.column(x), Some(j));
    }
    assert_eq!(row.column(-50.), None);
    assert_eq!(row.column(row.size.cx as f32 + 50.), None);
}
