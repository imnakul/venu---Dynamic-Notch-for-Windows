use super::super::render::{color, ink, rect, round};
use super::*;
use crate::notch::text::TextEngine;
use windows::Win32::{
    Graphics::{
        Direct2D::{Common::*, *},
        DirectWrite::*,
        Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
    },
    System::SystemInformation::GetLocalTime,
};

fn local_time(text: &str, h24: bool) -> String {
    if h24 {
        if let Some((value, period)) = text.split_once(' ') {
            if let Some((hh, mm)) = value.split_once(':') {
                if let Ok(hour @ 1..=12) = hh.parse::<u8>() {
                    if matches!(period, "AM" | "PM") {
                        return format!(
                            "{:02}:{mm}",
                            hour % 12 + if period == "PM" { 12 } else { 0 }
                        );
                    }
                }
            }
        }
    }
    text.into()
}
#[test]
fn clock_preference_handles_midnight_and_noon() {
    assert_eq!(local_time("12:48 AM", true), "00:48");
    assert_eq!(local_time("12:48 PM", true), "12:48");
    assert_eq!(local_time("07:22 PM", true), "19:22");
    assert_eq!(local_time("07:22 PM", false), "07:22 PM");
    assert_eq!(local_time("--:--", true), "--:--");
}
/// The panel's grid, in design pixels. Cards span `CARD_X`, and everything
/// inside them, titles and footers included, lines up on `LEFT` and `RIGHT`.
const CARD_X: f32 = 23.;
const CARD_W: f32 = 334.;
const LEFT: f32 = CARD_X + 16.;
const RIGHT: f32 = CARD_X + CARD_W - 16.;
const INNER: f32 = RIGHT - LEFT;
/// Centre of an icon that starts at `LEFT`, and the text that follows it.
const ICON_X: f32 = LEFT + design::ICON * 0.5;
const TEXT_X: f32 = LEFT + design::ICON + 8.;
/// Centre of a button whose icon ends at `RIGHT`, and of the one before it.
const LAST: f32 = RIGHT - design::ICON * 0.5;
const PREV: f32 = LAST - 36.;
const TOP: f32 = 110.;
const BOTTOM: f32 = 478.;

#[derive(Clone, Copy, PartialEq)]
enum Align {
    Left,
    Center,
    Right,
}
struct Canvas<'a> {
    h24: bool,
    target: ID2D1DCRenderTarget,
    engine: &'a TextEngine,
    brush: ID2D1SolidColorBrush,
    scale: f32,
    hover: Option<Action>,
    spots: Vec<Spot>,
    accent: design::Rgba,
    /// The user's roundness.
    roundness: u32,
    title: IDWriteTextFormat,
    heading: IDWriteTextFormat,
    body: IDWriteTextFormat,
    plain: IDWriteTextFormat,
    small: IDWriteTextFormat,
    glyph: IDWriteTextFormat,
    mark: IDWriteTextFormat,
}
impl Canvas<'_> {
    unsafe fn fill(&self, area: [f32; 4], corner: f32, c: D2D1_COLOR_F) {
        let [x, y, w, h] = area.map(|n| n * self.scale);
        self.brush.SetColor(&c);
        self.target
            .FillRoundedRectangle(&round(rect(x, y, w, h), corner * self.scale), &self.brush);
    }
    fn corner(&self, corner: f32) -> f32 {
        design::inner_corner(corner, self.roundness)
    }
    unsafe fn card(&self, area: [f32; 4]) {
        self.fill(
            area,
            self.corner(design::CARD),
            color(1., design::CARD_FILL),
        );
    }
    unsafe fn spot(&mut self, action: Action, area: [f32; 4]) {
        self.push_spot(action, area);
        if self.hover == Some(action) {
            self.fill(
                area,
                self.corner(design::CONTROL),
                color(1., design::HOVER_FILL),
            );
        }
    }
    /// A spot covering all or part of `card`. Its highlight follows the card's
    /// own corners.
    unsafe fn card_spot(&mut self, action: Action, area: [f32; 4], card: [f32; 4]) {
        self.push_spot(action, area);
        if self.hover == Some(action) {
            let [x, y, w, h] = area.map(|n| n * self.scale);
            self.target
                .PushAxisAlignedClip(&rect(x, y, w, h), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            self.fill(
                card,
                self.corner(design::CARD),
                color(1., design::HOVER_FILL),
            );
            self.target.PopAxisAlignedClip();
        }
    }
    fn push_spot(&mut self, action: Action, [x, y, w, h]: [f32; 4]) {
        self.spots.push(Spot { action, x, y, w, h });
    }
    /// One line in `[x, centre y, width]`. Returns the width it used.
    unsafe fn text(
        &self,
        value: &str,
        font: &IDWriteTextFormat,
        region: [f32; 3],
        align: Align,
        ink: D2D1_COLOR_F,
    ) -> Result<f32> {
        let [x, cy, width] = region.map(|n| n * self.scale);
        let line = value.split(['\r', '\n']).next().unwrap_or("");
        let layout = self.engine.layout(line, font, width, 30. * self.scale)?;
        let (w, h) = TextEngine::measure(&layout);
        let room = (width - w).max(0.);
        self.brush.SetColor(&ink);
        self.target.DrawTextLayout(
            D2D_POINT_2F {
                x: match align {
                    Align::Left => x,
                    Align::Center => x + room * 0.5,
                    Align::Right => x + room,
                },
                y: cy - h * 0.5,
            },
            &layout,
            &self.brush,
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
        );
        Ok(w / self.scale)
    }
    unsafe fn label(&self, name: &str, x: f32, y: f32, w: f32) -> Result<()> {
        let ink = color(1., design::HIGH);
        self.text(name, &self.body, [x, y, w], Align::Left, ink)?;
        Ok(())
    }
    unsafe fn heading(&self, name: &str, x: f32, y: f32, w: f32) -> Result<()> {
        let ink = color(1., design::HIGH);
        self.text(name, &self.heading, [x, y, w], Align::Left, ink)?;
        Ok(())
    }
    unsafe fn sub(&self, name: &str, x: f32, y: f32, w: f32) -> Result<()> {
        let ink = color(1., design::MID);
        self.text(name, &self.small, [x, y, w], Align::Left, ink)?;
        Ok(())
    }
    /// A percentage that ends at `right`. Returns the width it used.
    unsafe fn percent(&self, value: u32, right: f32, y: f32) -> Result<f32> {
        let ink = color(1., design::MID);
        let area = [right - 48., y, 48.];
        self.text(&format!("{value}%"), &self.small, area, Align::Right, ink)
    }
    unsafe fn symbol(&self, name: &str, x: f32, y: f32) -> Result<()> {
        let ink = color(1., design::HIGH);
        self.icon(name, &self.glyph, x, y, ink)
    }
    unsafe fn icon(
        &self,
        name: &str,
        font: &IDWriteTextFormat,
        x: f32,
        y: f32,
        ink: D2D1_COLOR_F,
    ) -> Result<()> {
        self.text(name, font, [x - 16., y, 32.], Align::Center, ink)?;
        Ok(())
    }
    /// The arrow that says a row opens something, ending at `right`.
    unsafe fn chevron(&self, right: f32, y: f32) -> Result<()> {
        let x = right - design::ICON_SMALL * 0.5;
        self.icon("\u{e76c}", &self.mark, x, y, color(1., design::MID))
    }
    unsafe fn button(&mut self, a: Action, symbol: &str, x: f32, y: f32) -> Result<()> {
        self.spot(a, [x - 16., y - 16., 32., 32.]);
        self.symbol(symbol, x, y)
    }
    /// A quiet cross. It only has to be noticed when you look for it.
    unsafe fn cross(&mut self, a: Action, x: f32, y: f32) -> Result<()> {
        self.spot(a, [x - 16., y - 16., 32., 32.]);
        let ink = if self.hover == Some(a) {
            design::HIGH
        } else {
            design::MID
        };
        self.icon("\u{e711}", &self.mark, x, y, color(1., ink))
    }
    /// A switch whose right edge is at `right`.
    unsafe fn switch(&self, right: f32, cy: f32, on: bool) {
        use design::switch::{HEIGHT, KNOB, WIDTH};
        let x = right - WIDTH;
        self.fill(
            [x, cy - HEIGHT * 0.5, WIDTH, HEIGHT],
            HEIGHT * 0.5,
            if on {
                ink(self.accent, 1.)
            } else {
                color(1., design::TRACK_FILL)
            },
        );
        let gap = (HEIGHT - KNOB) * 0.5;
        let left = if on { right - gap - KNOB } else { x + gap };
        let knob = if on {
            design::knob_on(self.accent)
        } else {
            [1.; 4]
        };
        let top = cy - KNOB * 0.5;
        self.fill([left, top + 1., KNOB, KNOB], KNOB * 0.5, color(0., 0.22));
        self.fill([left, top, KNOB, KNOB], KNOB * 0.5, ink(knob, 1.));
    }
    /// A slider between `TEXT_X` and `RIGHT`.
    unsafe fn rail(&mut self, a: Action, cy: f32, value: u32) {
        use design::slider::{HALO, KNOB, RAIL};
        let width = RIGHT - TEXT_X;
        self.push_spot(a, [TEXT_X, cy - 13., width, 26.]);
        let end = KNOB + (width - 2. * KNOB) * value.min(100) as f32 / 100.;
        let track = [TEXT_X, cy - RAIL * 0.5, width, RAIL];
        self.fill(track, RAIL * 0.5, color(1., design::TRACK_FILL));
        self.fill(
            [track[0], track[1], end, RAIL],
            RAIL * 0.5,
            ink(self.accent, 1.),
        );
        let dot = |r: f32| [TEXT_X + end - r, cy - r, 2. * r, 2. * r];
        if self.hover == Some(a) {
            let r = KNOB + HALO;
            self.fill(dot(r), r, color(1., design::TRACK_FILL));
        }
        self.fill(dot(KNOB), KNOB, color(1., 1.));
    }
    /// A centred message for a card with nothing in it.
    unsafe fn empty(&self, card: [f32; 4], symbol: &str, title: &str, note: &str) -> Result<()> {
        self.card(card);
        let [_, y, _, h] = card;
        let cy = y + h * 0.5;
        let quiet = color(1., design::MID);
        let centre = CARD_X + CARD_W * 0.5;
        self.icon(symbol, &self.glyph, centre, cy - 28., quiet)?;
        self.text(
            title,
            &self.body,
            [LEFT, cy, INNER],
            Align::Center,
            color(1., design::HIGH),
        )?;
        self.text(
            note,
            &self.small,
            [LEFT, cy + 20., INNER],
            Align::Center,
            quiet,
        )?;
        Ok(())
    }
    unsafe fn slider(
        &mut self,
        a: Action,
        title: &str,
        icon: &str,
        y: f32,
        level: (bool, Option<u32>),
        fallback: &'static str,
    ) -> Result<()> {
        let (loading, v) = level;
        let middle = y + 11.;
        let width = RIGHT - TEXT_X;
        if let Some(value) = v.filter(|_| !loading) {
            if a == Action::Volume {
                self.button(Action::Mute, icon, ICON_X, middle)?;
            } else {
                self.symbol(icon, ICON_X, middle)?;
            }
            self.label(title, TEXT_X, y, width - 48.)?;
            self.percent(value, RIGHT, y)?;
            self.rail(a, y + 22., value);
            return Ok(());
        }
        if !loading {
            let row = [CARD_X + 8., middle - 26., CARD_W - 16., 52.];
            self.spot(Action::Settings(fallback), row);
            self.chevron(RIGHT, middle)?;
        }
        self.symbol(icon, ICON_X, middle)?;
        self.label(title, TEXT_X, middle - 9., width - 24.)?;
        self.sub(
            if loading {
                "Checking device…"
            } else {
                "Open Windows settings"
            },
            TEXT_X,
            middle + 9.,
            width - 24.,
        )
    }
    unsafe fn footer(&mut self, action: Action, text: &str, prev: bool, next: bool) -> Result<()> {
        let y = 508.;
        let paging = prev || next;
        let width = if paging { 250. } else { CARD_W };
        self.spot(action, [CARD_X, y - 18., width, 36.]);
        self.label(text, LEFT, y, width - 52.)?;
        if prev {
            self.button(Action::Page(-1), "\u{e70e}", PREV, y)?;
        }
        if next {
            self.button(Action::Page(1), "\u{e70d}", LAST, y)?;
        }
        if !paging {
            let ink = color(1., design::MID);
            self.icon("\u{e8a7}", &self.glyph, LAST, y, ink)?;
        }
        Ok(())
    }
    unsafe fn controls(&mut self, state: &State, media: Option<&MediaWatcher>) -> Result<()> {
        const HALF: f32 = (CARD_W - 12.) * 0.5;
        let (first, second) = (136., 172.);
        let wifi = [CARD_X, TOP, HALF, 84.];
        self.card(wifi);
        self.card_spot(Action::Wifi, wifi, wifi);
        self.symbol("\u{e701}", ICON_X, first)?;
        self.label("Wi-Fi", TEXT_X, first, 96.)?;
        self.sub("View networks", LEFT, second, 108.)?;
        self.chevron(CARD_X + HALF - 16., second)?;

        let left = CARD_X + HALF + 12.;
        let inner = left + 16.;
        let bluetooth = [left, TOP, HALF, 84.];
        let on = state.bluetooth == Some(true);
        self.card(bluetooth);
        if on {
            self.fill(bluetooth, self.corner(design::CARD), ink(self.accent, 0.20));
        }
        if !state.switching && !state.loading_bluetooth {
            self.card_spot(Action::Bluetooth, [left, TOP, HALF, 46.], bluetooth);
        }
        self.symbol("\u{e702}", inner + design::ICON * 0.5, first)?;
        self.label(
            if state.loading_bluetooth {
                "Checking…"
            } else if state.switching {
                "Updating…"
            } else {
                "Bluetooth"
            },
            inner + design::ICON + 8.,
            first,
            68.,
        )?;
        if state.bluetooth.is_some() {
            self.switch(RIGHT, first, on);
        }
        self.card_spot(
            Action::Settings("ms-settings:bluetooth"),
            [left, TOP + 46., HALF, 38.],
            bluetooth,
        );
        self.sub("Pair a device", inner, second, 108.)?;
        self.chevron(RIGHT, second)?;

        self.card([CARD_X, 206., CARD_W, 132.]);
        let muted = state.sound.is_some_and(|(_, m)| m);
        self.slider(
            Action::Volume,
            if muted { "Muted" } else { "Volume" },
            if muted { "\u{e74f}" } else { "\u{e767}" },
            232.,
            (state.loading_sound, state.sound.map(|v| v.0)),
            "ms-settings:sound",
        )?;
        self.slider(
            Action::Brightness,
            "Brightness",
            "\u{e706}",
            292.,
            (state.loading_brightness, state.brightness),
            "ms-settings:display",
        )?;

        let card = [CARD_X, 350., CARD_W, BOTTOM - 350.];
        let now = media.filter(|m| m.has_session()).map(|m| m.snapshot());
        if let Some(song) = now {
            self.card(card);
            self.symbol("\u{e8d6}", ICON_X, 383.)?;
            let width = RIGHT - TEXT_X;
            self.label(&song.title, TEXT_X, 374., width)?;
            self.sub(
                if song.artist.is_empty() {
                    &song.source
                } else {
                    &song.artist
                },
                TEXT_X,
                392.,
                width,
            )?;
            let (x, y) = (CARD_X + CARD_W * 0.5, 440.);
            self.button(Action::Media(-1), "\u{e892}", x - 56., y)?;
            self.fill(
                [x - 18., y - 18., 36., 36.],
                18.,
                color(1., design::CARD_FILL),
            );
            self.push_spot(Action::Media(0), [x - 18., y - 18., 36., 36.]);
            if self.hover == Some(Action::Media(0)) {
                let ink = color(1., design::HOVER_FILL);
                self.fill([x - 18., y - 18., 36., 36.], 18., ink);
            }
            self.symbol(if song.playing { "\u{e769}" } else { "\u{e768}" }, x, y)?;
            self.button(Action::Media(1), "\u{e893}", x + 56., y)?;
        } else {
            self.empty(
                card,
                "\u{e8d6}",
                "Nothing playing",
                "Play music or video to see controls here.",
            )?;
        }
        self.footer(
            Action::Native(Control::Quick),
            "Windows quick settings",
            false,
            false,
        )
    }
    /// The heading of a page opened from a tab, with a way back.
    unsafe fn page(&mut self, back: Control, title: &str) -> Result<()> {
        self.button(Action::Tab(back), "\u{e72b}", ICON_X, 126.)?;
        self.heading(title, TEXT_X + 8., 126., 230.)
    }
    unsafe fn networks(&mut self, state: &State, start: usize, limit: usize) -> Result<()> {
        let networks = state.networks.as_deref();
        self.page(
            Control::Quick,
            if state.joining.is_some() {
                "Connecting…"
            } else if state.join_failed {
                "Unable to connect. Try Windows."
            } else {
                "Wi-Fi networks"
            },
        )?;
        if state.joining.is_none() && networks.is_some() {
            self.button(Action::Refresh, "\u{e72c}", LAST, 126.)?;
        }
        let card = [CARD_X, 146., CARD_W, BOTTOM - 146.];
        match networks {
            None => self.empty(
                card,
                "\u{e701}",
                "Looking for networks…",
                "This can take a few seconds.",
            )?,
            Some([]) => self.empty(
                card,
                "\u{e701}",
                "No networks available",
                "Check Wi-Fi in Windows.",
            )?,
            Some(_) => self.card(card),
        }
        for (i, n) in networks
            .unwrap_or_default()
            .iter()
            .enumerate()
            .skip(start)
            .take(6)
        {
            let y = 156. + 52. * (i - start) as f32;
            if state.joining.is_none() {
                self.spot(Action::Network(i), [CARD_X + 8., y, CARD_W - 16., 52.]);
            }
            let tint = if n.connected {
                ink(self.accent, 1.)
            } else {
                color(1., design::HIGH)
            };
            self.icon("\u{e701}", &self.glyph, ICON_X, y + 26., tint)?;
            self.label(&n.name, TEXT_X, y + 17., 222.)?;
            self.sub(
                if state.joining.as_ref() == Some(&n.name) {
                    "Connecting…"
                } else if n.connected {
                    "Connected"
                } else if n.saved() {
                    "Saved · Click to connect"
                } else {
                    "Join in Windows"
                },
                TEXT_X,
                y + 35.,
                222.,
            )?;
            self.percent(n.signal, RIGHT, y + 26.)?;
        }
        self.footer(
            Action::Settings("ms-settings:network-wifi"),
            "Windows Wi-Fi settings",
            start > 0,
            start < limit,
        )
    }
    unsafe fn tray(
        &mut self,
        icons: Option<&[tray::Entry]>,
        start: usize,
        limit: usize,
        hint: &str,
    ) -> Result<()> {
        const TILE: [f32; 2] = [(CARD_W - 24.) * 0.25, 74.];
        self.heading("Tray apps", LEFT, 122., INNER)?;
        self.sub(hint, LEFT, 141., INNER)?;
        let card = [CARD_X, 158., CARD_W, BOTTOM - 158.];
        match icons {
            None => self.empty(
                card,
                "\u{e71d}",
                "Finding tray apps…",
                "This can take a few seconds.",
            )?,
            Some([]) => self.empty(
                card,
                "\u{e71d}",
                "No tray apps found",
                "Use Windows to view hidden icons.",
            )?,
            Some(_) => {}
        }
        for (i, entry) in icons
            .unwrap_or_default()
            .iter()
            .enumerate()
            .skip(start * 4)
            .take(16)
        {
            let x = CARD_X + (TILE[0] + 8.) * (i % 4) as f32;
            let y = 158. + (TILE[1] + 8.) * ((i - start * 4) / 4) as f32;
            let area = [x, y, TILE[0], TILE[1]];
            let middle = x + TILE[0] * 0.5;
            self.card(area);
            self.card_spot(Action::Icon(i), area, area);
            if let Some(img) = &entry.icon {
                let bitmap = self.target.CreateBitmap(
                    D2D_SIZE_U {
                        width: img.width,
                        height: img.height,
                    },
                    Some(img.bgra.as_ptr().cast()),
                    img.width * 4,
                    &D2D1_BITMAP_PROPERTIES {
                        pixelFormat: D2D1_PIXEL_FORMAT {
                            format: DXGI_FORMAT_B8G8R8A8_UNORM,
                            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                        },
                        dpiX: 96.,
                        dpiY: 96.,
                    },
                )?;
                let s = self.scale;
                self.target.DrawBitmap(
                    &bitmap,
                    Some(&rect((middle - 12.) * s, (y + 14.) * s, 24. * s, 24. * s)),
                    1.,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                );
            } else {
                self.symbol("\u{e71d}", middle, y + 26.)?;
            }
            self.text(
                &entry.name,
                &self.small,
                [x + 6., y + 56., TILE[0] - 12.],
                Align::Center,
                color(1., design::HIGH),
            )?;
        }
        self.footer(
            Action::Native(Control::Tray),
            "Open Windows tray",
            start > 0,
            start < limit,
        )
    }
}

fn calendar(year: i32, month: i32) -> (i32, i32) {
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    let y = if month < 3 { year - 1 } else { year };
    let offset = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4][month as usize - 1];
    ((y + y / 4 - y / 100 + y / 400 + offset + 1) % 7, days)
}
impl Canvas<'_> {
    fn source(&self, item: &notify::Notification) -> String {
        format!("{} · {}", item.app, local_time(&item.time_str, self.h24))
    }
    /// Wrapped text from `top` down to `bottom`. Returns where it ended.
    unsafe fn paragraph(
        &self,
        value: &str,
        size: f32,
        weight: DWRITE_FONT_WEIGHT,
        [top, bottom]: [f32; 2],
        font: &str,
    ) -> Result<f32> {
        if value.is_empty() || top >= bottom {
            return Ok(top);
        }
        let s = self.scale;
        let format = self.engine.format(font, size * s, weight)?;
        TextEngine::set_wrapping(&format, DWRITE_WORD_WRAPPING_WRAP);
        self.engine.set_ellipsis(&format);
        let layout = self
            .engine
            .layout(value, &format, INNER * s, (bottom - top) * s)?;
        self.brush.SetColor(&color(1., design::HIGH));
        self.target.DrawTextLayout(
            D2D_POINT_2F {
                x: LEFT * s,
                y: top * s,
            },
            &layout,
            &self.brush,
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
        );
        Ok((top + TextEngine::measure(&layout).1 / s).min(bottom))
    }
    unsafe fn detail(&mut self, item: &notify::Notification, font: &str) -> Result<()> {
        self.page(Control::Clock, "Notifications")?;
        self.card([CARD_X, 146., CARD_W, BOTTOM - 146.]);
        self.sub(&self.source(item), LEFT, 172., INNER - 32.)?;
        self.cross(Action::Dismiss(item.id), LAST, 172.)?;
        let (bold, normal) = (DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_FONT_WEIGHT_NORMAL);
        let title = item.title.trim();
        let end = self.paragraph(title, design::HEADING, bold, [192., 300.], font)?;
        let top = if title.is_empty() { end } else { end + 8. };
        self.paragraph(item.body.trim(), design::BODY, normal, [top, 462.], font)?;
        self.footer(
            Action::Native(Control::Clock),
            "Windows notifications",
            false,
            false,
        )
    }
    unsafe fn alerts(
        &mut self,
        delta: i32,
        scroll: &mut usize,
        limit: &mut usize,
        samples: Option<&[notify::Notification]>,
    ) -> Result<()> {
        let today = GetLocalTime();
        let m = today.wMonth as i32 - 1 + delta;
        let year = today.wYear as i32 + m.div_euclid(12);
        let month = m.rem_euclid(12);
        let title = format!(
            "{} {year}",
            [
                "January",
                "February",
                "March",
                "April",
                "May",
                "June",
                "July",
                "August",
                "September",
                "October",
                "November",
                "December"
            ][month as usize]
        );
        self.card([CARD_X, TOP, CARD_W, 218.]);
        self.spot(Action::Month(0), [CARD_X + 8., 118., 232., 32.]);
        self.heading(&title, LEFT, 134., 216.)?;
        self.button(Action::Month(-1), "\u{e76b}", PREV, 134.)?;
        self.button(Action::Month(1), "\u{e76c}", LAST, 134.)?;
        const COLUMN: f32 = INNER / 7.;
        for (i, name) in ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"]
            .iter()
            .enumerate()
        {
            self.text(
                name,
                &self.small,
                [LEFT + COLUMN * i as f32, 163., COLUMN],
                Align::Center,
                color(1., design::LOW),
            )?;
        }
        let (first, count) = calendar(year, month + 1);
        // Four, five or six weeks share the same height, so nothing below moves.
        let weeks = (first + count + 6) / 7;
        let step = 120. / (weeks - 1) as f32;
        for day in 1..=count {
            let index = day + first - 1;
            let x = LEFT + COLUMN * (index % 7) as f32;
            let y = 187. + step * (index / 7) as f32;
            let mut tone = color(1., design::HIGH);
            if day == today.wDay as i32 && delta == 0 {
                let middle = x + COLUMN * 0.5;
                self.fill([middle - 12., y - 12., 24., 24.], 12., ink(self.accent, 1.));
                tone = ink(design::ink_on(self.accent), 1.);
            }
            self.text(
                &day.to_string(),
                &self.plain,
                [x, y, COLUMN],
                Align::Center,
                tone,
            )?;
        }
        let mut visible = |items: &[notify::Notification]| {
            *limit = items.len().saturating_sub(2);
            *scroll = (*scroll).min(*limit);
            items
                .iter()
                .skip(*scroll)
                .take(2)
                .cloned()
                .collect::<Vec<_>>()
        };
        let entries = if let Some(samples) = samples {
            visible(samples)
        } else {
            visible(&notify::global_store().read().items)
        };
        const LIST: f32 = 340.;
        if entries.is_empty() {
            let connected = crate::native_notifications::is_connected();
            self.empty(
                [CARD_X, LIST, CARD_W, BOTTOM - LIST],
                "\u{ea8f}",
                "No notifications",
                if connected {
                    "You're all caught up."
                } else {
                    "Enable Windows alerts in Venu settings."
                },
            )?;
        }
        for (i, item) in entries.iter().enumerate() {
            let y = LIST + 73. * i as f32;
            let card = [CARD_X, y, CARD_W, 65.];
            let width = LAST - 16. - CARD_X;
            self.card(card);
            self.card_spot(Action::Read(item.id), [CARD_X, y, width, 65.], card);
            self.sub(&self.source(item), LEFT, y + 22., width - 24.)?;
            self.label(
                if item.title.is_empty() {
                    &item.body
                } else {
                    &item.title
                },
                LEFT,
                y + 43.,
                width - 24.,
            )?;
            self.cross(Action::Dismiss(item.id), LAST, y + 32.5)?;
        }
        self.footer(
            Action::Native(Control::Clock),
            "Windows notifications",
            *scroll > 0,
            *scroll < *limit,
        )
    }
}
impl Center {
    pub(super) unsafe fn draw(&mut self, cfg: &Styled) -> Result<()> {
        let t = self.layer.begin(self.size)?;
        let s = self.scale;
        let border = round(
            rect(7. * s, 6. * s, (WIDTH - 14.) * s, (HEIGHT - 14.) * s),
            design::panel_corner(cfg.roundness) * s,
        );
        self.layer.glass(
            &t,
            self.at,
            self.size,
            &border,
            design::panel_tint(cfg.opacity),
        )?;
        let engine = &self.layer.text;
        let font = |family: &str, size: f32, weight| -> Result<IDWriteTextFormat> {
            let f = engine.format(family, size * s, weight)?;
            engine.set_ellipsis(&f);
            Ok(f)
        };
        let family = cfg.look.font.as_str();
        let (bold, normal) = (DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_FONT_WEIGHT_NORMAL);
        let mut c = Canvas {
            h24: self.state.h24,
            brush: t.CreateSolidColorBrush(&color(1., 1.), None)?,
            accent: cfg.look.accent,
            roundness: cfg.roundness,
            title: font(family, design::TITLE, bold)?,
            heading: font(family, design::HEADING, bold)?,
            body: font(family, design::BODY, bold)?,
            plain: font(family, design::BODY, normal)?,
            small: font(family, design::SMALL, normal)?,
            glyph: font(engine.icons, design::ICON, normal)?,
            mark: font(engine.icons, design::ICON_SMALL, normal)?,
            target: t,
            engine,
            scale: s,
            hover: self.hover,
            spots: vec![],
        };
        let bright = color(1., design::HIGH);
        let title = [LEFT, 36., 190.];
        c.text("Control Center", &c.title, title, Align::Left, bright)?;
        if let Some(v) = self.state.battery {
            let right = LAST - 24.;
            let width = c.percent(v as u32, right, 36.)?;
            let x = right - width - 6. - design::ICON * 0.5;
            c.icon("\u{e83f}", &c.glyph, x, 36., color(1., design::MID))?;
        }
        c.cross(Action::Close, LAST, 36.)?;
        c.fill(
            [CARD_X, 62., CARD_W, 36.],
            c.corner(design::CONTROL),
            color(0., 0.19),
        );
        const TAB: f32 = (CARD_W - 6.) / 3.;
        let tab = |i: f32| [CARD_X + 3. + TAB * i, 65., TAB, 30.];
        let corner = c.corner(design::CHIP);
        c.fill(
            tab(self.indicator_pos),
            corner,
            color(1., design::TRACK_FILL),
        );
        for (i, (target, name)) in [
            (Control::Quick, "Controls"),
            (Control::Tray, "Tray"),
            (Control::Clock, "Notifications"),
        ]
        .iter()
        .enumerate()
        {
            let area = tab(i as f32);
            let chosen = (1. - (self.indicator_pos - i as f32).abs()).max(0.);
            let action = Action::Tab(*target);
            c.push_spot(action, area);
            if c.hover == Some(action) {
                c.fill(area, corner, color(1., design::HOVER_FILL * (1. - chosen)));
            }
            let tone = design::MID + (design::HIGH - design::MID) * chosen;
            c.text(
                name,
                &c.body,
                [area[0], 80., TAB],
                Align::Center,
                color(1., tone),
            )?;
        }
        match self.tab {
            Control::Quick if self.wifi => {
                self.limit = self
                    .state
                    .networks
                    .as_ref()
                    .map_or(0, |n| n.len().saturating_sub(6));
                self.scroll = self.scroll.min(self.limit);
                c.networks(&self.state, self.scroll, self.limit)?;
            }
            Control::Quick => c.controls(&self.state, self.media.as_deref())?,
            Control::Tray => {
                self.limit = self
                    .state
                    .icons
                    .as_ref()
                    .map_or(0, |v| v.len().div_ceil(4).saturating_sub(4));
                self.scroll = self.scroll.min(self.limit);
                c.tray(
                    self.state.icons.as_deref(),
                    self.scroll,
                    self.limit,
                    if self.state.sample_alerts.is_some() {
                        "Sample tray icons"
                    } else {
                        self.state
                            .tray_status
                            .unwrap_or("Right-click an icon for actions.")
                    },
                )?;
            }
            Control::Clock => {
                let item = self.detail.and_then(|id| {
                    notify::global_store()
                        .read()
                        .items
                        .iter()
                        .find(|n| n.id == id)
                        .cloned()
                });
                if let Some(n) = item {
                    c.detail(&n, family)?;
                } else {
                    self.detail = None;
                    c.alerts(
                        self.month,
                        &mut self.scroll,
                        &mut self.limit,
                        self.state.sample_alerts.as_deref(),
                    )?;
                }
            }
        }
        self.spots = c.spots;
        c.target.EndDraw(None, None)
    }
}
#[test]
fn calendar_starts_on_the_right_weekday() {
    assert_eq!(calendar(2024, 2), (4, 29));
    assert_eq!(calendar(2026, 12), (2, 31));
    assert_eq!(calendar(2100, 2).1, 28);
}
