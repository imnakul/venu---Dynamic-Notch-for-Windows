use super::*;
use crate::notch::text::TextEngine;
use render::{color, radius, rect, round};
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
struct Canvas<'a> {
    h24: bool,
    target: ID2D1DCRenderTarget,
    engine: &'a TextEngine,
    brush: ID2D1SolidColorBrush,
    scale: f32,
    hover: Option<Action>,
    spots: Vec<Spot>,
    title: IDWriteTextFormat,
    body: IDWriteTextFormat,
    small: IDWriteTextFormat,
    glyph: IDWriteTextFormat,
}
const ACCENT: D2D1_COLOR_F = D2D1_COLOR_F {
    r: 0.34,
    g: 0.72,
    b: 1.,
    a: 1.,
};
impl Canvas<'_> {
    unsafe fn fill(&self, area: [f32; 4], r: f32, c: D2D1_COLOR_F) {
        let [x, y, w, h] = area.map(|n| n * self.scale);
        self.brush.SetColor(&c);
        self.target
            .FillRoundedRectangle(&round(rect(x, y, w, h), r * self.scale), &self.brush);
    }
    unsafe fn card(&self, area: [f32; 4]) {
        self.fill(area, 16., color(1., 0.078));
    }
    unsafe fn spot(&mut self, action: Action, area: [f32; 4]) {
        let [x, y, w, h] = area;
        self.spots.push(Spot { action, x, y, w, h });
        if self.hover == Some(action) {
            self.fill(area, 11., color(1., 0.105));
        }
    }
    unsafe fn text(
        &self,
        value: &str,
        font: &IDWriteTextFormat,
        region: [f32; 3],
        center: bool,
        alpha: f32,
    ) -> Result<()> {
        let [x, cy, width] = region.map(|n| n * self.scale);
        let line = value.split(['\r', '\n']).next().unwrap_or("");
        let layout = self.engine.layout(line, font, width, 30. * self.scale)?;
        let (w, h) = TextEngine::measure(&layout);
        self.brush.SetColor(&color(1., alpha));
        self.target.DrawTextLayout(
            D2D_POINT_2F {
                x: if center {
                    x + (width - w).max(0.) * 0.5
                } else {
                    x
                },
                y: cy - h * 0.5,
            },
            &layout,
            &self.brush,
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
        );
        Ok(())
    }
    unsafe fn label(&self, name: &str, x: f32, y: f32, w: f32) -> Result<()> {
        self.text(name, &self.body, [x, y, w], false, 0.98)
    }
    unsafe fn sub(&self, name: &str, x: f32, y: f32, w: f32) -> Result<()> {
        self.text(name, &self.small, [x, y, w], false, 0.73)
    }
    unsafe fn symbol(&self, name: &str, x: f32, y: f32) -> Result<()> {
        self.text(name, &self.glyph, [x - 16., y, 32.], true, 0.96)
    }
    unsafe fn button(&mut self, a: Action, symbol: &str, x: f32, y: f32) -> Result<()> {
        self.spot(a, [x - 16., y - 16., 32., 32.]);
        self.symbol(symbol, x, y)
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
        if loading {
            self.symbol(icon, 48., y + 10.)?;
            self.label(title, 78., y, 190.)?;
            return self.sub("Checking device…", 78., y + 21., 246.);
        }
        if v.is_some() && a == Action::Volume {
            self.button(Action::Mute, icon, 48., y + 10.)?;
        } else {
            self.symbol(icon, 48., y + 10.)?;
        }
        self.label(title, 78., y, 190.)?;
        if let Some(value) = v {
            self.sub(&format!("{value}%"), 299., y, 48.)?;
            self.spot(a, [78., y + 9., 251., 26.]);
            let end = 251. * value as f32 / 100.;
            self.fill([78., y + 19., 251., 6.], 3., color(1., 0.19));
            self.fill([78., y + 19., end, 6.], 3., ACCENT);
            self.fill([71. + end, y + 15., 14., 14.], 7., color(1., 1.));
        } else {
            self.spot(Action::Settings(fallback), [28., y - 13., 320., 48.]);
            self.sub("Open Windows settings", 78., y + 21., 246.)?;
            self.symbol("\u{e76c}", 325., y + 10.)?;
        }
        Ok(())
    }
    unsafe fn footer(&mut self, action: Action, text: &str, prev: bool, next: bool) -> Result<()> {
        self.spot(action, [22., 490., 244., 38.]);
        self.label(text, 32., 509., 230.)?;
        if prev {
            self.button(Action::Page(-1), "\u{e70e}", 296., 509.)?;
        }
        if next {
            self.button(Action::Page(1), "\u{e70d}", 336., 509.)?;
        }
        if !prev && !next {
            self.button(action, "\u{e8a7}", 336., 509.)?;
        }
        Ok(())
    }
    unsafe fn controls(&mut self, state: &State, media: Option<&MediaWatcher>) -> Result<()> {
        self.card([22., 112., 163., 89.]);
        self.spot(Action::Wifi, [22., 112., 163., 89.]);
        self.symbol("\u{e701}", 47., 139.)?;
        self.label("Wi-Fi", 68., 139., 82.)?;
        self.symbol("\u{e76c}", 161., 139.)?;
        self.sub("View networks", 38., 180., 139.)?;
        self.card([195., 112., 163., 89.]);
        if !state.switching && !state.loading_bluetooth {
            self.spot(Action::Bluetooth, [195., 112., 163., 54.]);
        }
        if state.bluetooth == Some(true) {
            self.fill(
                [195., 112., 163., 89.],
                16.,
                D2D1_COLOR_F { a: 0.20, ..ACCENT },
            );
        }
        self.symbol("\u{e702}", 217., 139.)?;
        self.label(
            if state.loading_bluetooth {
                "Checking…"
            } else if state.switching {
                "Updating…"
            } else {
                "Bluetooth"
            },
            236.,
            139.,
            77.,
        )?;
        let on = state.bluetooth == Some(true);
        if state.bluetooth.is_some() {
            self.fill(
                [312., 130., 34., 18.],
                9.,
                if on { ACCENT } else { color(1., 0.23) },
            );
            self.fill(
                [if on { 330. } else { 314. }, 132., 14., 14.],
                7.,
                color(1., 1.),
            );
        }
        self.spot(
            Action::Settings("ms-settings:bluetooth"),
            [195., 166., 163., 35.],
        );
        self.sub("Pair a device", 211., 180., 122.)?;
        self.symbol("\u{e76c}", 336., 180.)?;
        self.card([22., 211., 336., 141.]);
        let muted = state.sound.is_some_and(|(_, m)| m);
        self.slider(
            Action::Volume,
            if muted { "Muted" } else { "Volume" },
            if muted { "\u{e74f}" } else { "\u{e767}" },
            237.,
            (state.loading_sound, state.sound.map(|v| v.0)),
            "ms-settings:sound",
        )?;
        self.slider(
            Action::Brightness,
            "Brightness",
            "\u{e706}",
            302.,
            (state.loading_brightness, state.brightness),
            "ms-settings:display",
        )?;
        self.card([22., 362., 336., 116.]);
        let now = media.filter(|m| m.has_session()).map(|m| m.snapshot());
        self.symbol("\u{e8d6}", 48., 394.)?;
        if let Some(song) = now {
            self.label(&song.title, 74., 385., 261.)?;
            self.sub(
                if song.artist.is_empty() {
                    &song.source
                } else {
                    &song.artist
                },
                74.,
                405.,
                261.,
            )?;
            self.button(Action::Media(-1), "\u{e892}", 132., 445.)?;
            self.button(
                Action::Media(0),
                if song.playing { "\u{e769}" } else { "\u{e768}" },
                190.,
                445.,
            )?;
            self.button(Action::Media(1), "\u{e893}", 248., 445.)?;
        } else {
            self.label("Nothing playing", 74., 394., 256.)?;
            self.sub("Play music or video to see controls here.", 39., 441., 305.)?;
        }
        self.footer(
            Action::Native(Control::Quick),
            "Windows quick settings",
            false,
            false,
        )
    }
    unsafe fn networks(&mut self, state: &State, start: usize, limit: usize) -> Result<()> {
        let networks = state.networks.as_deref();
        self.label(
            if state.joining.is_some() {
                "Connecting…"
            } else if state.join_failed {
                "Unable to connect. Try Windows."
            } else {
                "Wi-Fi networks"
            },
            30.,
            135.,
            278.,
        )?;
        if state.joining.is_none() && networks.is_some() {
            self.button(Action::Refresh, "\u{e72c}", 332., 135.)?;
        }
        if networks.is_none_or(|v| v.is_empty()) {
            self.sub(
                if networks.is_none() {
                    "Looking for networks…"
                } else {
                    "No networks available. Check Wi-Fi in Windows."
                },
                30.,
                195.,
                323.,
            )?;
        }
        for (i, n) in networks
            .unwrap_or_default()
            .iter()
            .enumerate()
            .skip(start)
            .take(6)
        {
            let y = 164. + 52. * (i - start) as f32;
            if state.joining.is_none() {
                self.spot(Action::Network(i), [22., y, 336., 50.]);
            }
            self.symbol("\u{e701}", 46., y + 24.)?;
            self.label(&n.name, 71., y + 15., 222.)?;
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
                71.,
                y + 34.,
                215.,
            )?;
            self.sub(&format!("{}%", n.signal), 300., y + 24., 48.)?;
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
        self.label("Tray apps", 30., 137., 288.)?;
        self.sub(hint, 30., 160., 322.)?;
        if icons.is_none_or(|v| v.is_empty()) {
            self.sub(
                if icons.is_none() {
                    "Finding tray apps…"
                } else {
                    "Use Windows to view hidden icons."
                },
                30.,
                218.,
                322.,
            )?;
        }
        for (i, entry) in icons
            .unwrap_or_default()
            .iter()
            .enumerate()
            .skip(start * 4)
            .take(16)
        {
            let x = 25. + 83. * (i % 4) as f32;
            let y = 179. + 74. * ((i - start * 4) / 4) as f32;
            let area = [x, y, 78., 69.];
            self.card(area);
            self.spot(Action::Icon(i), area);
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
                    Some(&rect((x + 27.) * s, (y + 11.) * s, 24. * s, 24. * s)),
                    1.,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                );
            } else {
                self.symbol("\u{e71d}", x + 39., y + 23.)?;
            }
            self.text(&entry.name, &self.small, [x + 4., y + 51., 70.], true, 0.92)?;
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
    unsafe fn detail(&mut self, item: &notify::Notification) -> Result<()> {
        self.button(Action::Tab(Control::Clock), "\u{e72b}", 41., 135.)?;
        self.label("Notifications", 68., 135., 226.)?;
        self.card([22., 164., 336., 312.]);
        self.sub(
            &format!("{}   {}", item.app, local_time(&item.time_str, self.h24)),
            38.,
            191.,
            258.,
        )?;
        self.button(Action::Dismiss(item.id), "\u{e711}", 332., 191.)?;
        let format = self
            .engine
            .format("Segoe UI", 15. * self.scale, DWRITE_FONT_WEIGHT_NORMAL)?;
        TextEngine::set_wrapping(&format, DWRITE_WORD_WRAPPING_WRAP);
        self.engine.set_ellipsis(&format);
        let value = format!("{}\n\n{}", item.title, item.body);
        let layout =
            self.engine
                .layout(value.trim(), &format, 301. * self.scale, 244. * self.scale)?;
        self.brush.SetColor(&color(1., 0.96));
        self.target.DrawTextLayout(
            D2D_POINT_2F {
                x: 38. * self.scale,
                y: 214. * self.scale,
            },
            &layout,
            &self.brush,
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
        );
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
        self.card([22., 112., 336., 224.]);
        self.spot(Action::Month(0), [32., 119., 216., 30.]);
        self.label(&title, 40., 135., 204.)?;
        self.button(Action::Month(-1), "\u{e76b}", 290., 135.)?;
        self.button(Action::Month(1), "\u{e76c}", 330., 135.)?;
        for (i, name) in ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"]
            .iter()
            .enumerate()
        {
            self.text(
                name,
                &self.small,
                [32.5 + 45. * i as f32, 166., 45.],
                true,
                0.63,
            )?;
        }
        let (first, count) = calendar(year, month + 1);
        for day in 1..=count {
            let index = day + first - 1;
            let x = 55. + (index % 7) as f32 * 45.;
            let y = 191. + (index / 7) as f32 * 25.;
            if day == today.wDay as i32 && delta == 0 {
                self.fill(
                    [x - 12., y - 12., 24., 24.],
                    12.,
                    D2D1_COLOR_F {
                        r: 0.12,
                        g: 0.46,
                        b: 0.9,
                        a: 1.,
                    },
                );
            }
            self.text(&day.to_string(), &self.small, [x - 20., y, 40.], true, 0.95)?;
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
        if entries.is_empty() {
            self.label("No notifications", 35., 393., 300.)?;
            self.sub(
                if crate::native_notifications::is_connected() {
                    "You're all caught up."
                } else {
                    "Enable Windows alerts in Venu settings."
                },
                35.,
                421.,
                305.,
            )?;
        }
        for (i, item) in entries.iter().enumerate() {
            let y = 346. + 68. * i as f32;
            self.card([22., y, 336., 62.]);
            self.spot(Action::Read(item.id), [22., y, 292., 62.]);
            self.sub(
                &format!("{}   {}", item.app, local_time(&item.time_str, self.h24)),
                36.,
                y + 18.,
                265.,
            )?;
            self.label(
                if item.title.is_empty() {
                    &item.body
                } else {
                    &item.title
                },
                36.,
                y + 40.,
                273.,
            )?;
            self.button(Action::Dismiss(item.id), "\u{e711}", 332., y + 31.)?;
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
    pub(super) unsafe fn draw(&mut self, cfg: &Config) -> Result<()> {
        let t = self.layer.begin(self.size)?;
        let s = self.scale;
        let border = round(
            rect(7. * s, 6. * s, (WIDTH - 14.) * s, (HEIGHT - 14.) * s),
            radius(48. * s, cfg.roundness),
        );
        self.layer.glass(
            &t,
            self.at,
            self.size,
            &border,
            0.63 + cfg.opacity.min(90) as f32 * 0.002,
        )?;
        let engine = &self.layer.text;
        let font = |family: &str, size: f32, weight| -> Result<IDWriteTextFormat> {
            let f = engine.format(family, size * s, weight)?;
            engine.set_ellipsis(&f);
            Ok(f)
        };
        let mut c = Canvas {
            h24: self.state.h24,
            brush: t.CreateSolidColorBrush(&color(1., 1.), None)?,
            title: font("Segoe UI", 19., DWRITE_FONT_WEIGHT_SEMI_BOLD)?,
            body: font("Segoe UI", 14., DWRITE_FONT_WEIGHT_SEMI_BOLD)?,
            small: font("Segoe UI", 12., DWRITE_FONT_WEIGHT_NORMAL)?,
            glyph: font("Segoe MDL2 Assets", 16., DWRITE_FONT_WEIGHT_NORMAL)?,
            target: t,
            engine,
            scale: s,
            hover: self.hover,
            spots: vec![],
        };
        c.text("Control Center", &c.title, [27., 36., 205.], false, 1.)?;
        if let Some(v) = self.state.battery {
            c.symbol("\u{e83f}", 248., 37.)?;
            c.sub(&format!("{v}%"), 266., 36., 50.)?;
        }
        c.button(Action::Close, "\u{e711}", 337., 36.)?;
        c.fill([22., 60., 336., 39.], 14., color(0., 0.19));
        c.fill(
            [25. + 110. * self.indicator_pos, 63., 110., 33.],
            11.,
            color(1., 0.17),
        );
        for (i, (tab, name)) in [
            (Control::Quick, "Controls"),
            (Control::Tray, "Tray"),
            (Control::Clock, "Notifications"),
        ]
        .iter()
        .enumerate()
        {
            let x = 25. + 110. * i as f32;
            let area = [x, 63., 110., 33.];
            let emphasis = (1. - (self.indicator_pos - i as f32).abs()).max(0.);
            c.spot(Action::Tab(*tab), area);
            c.text(name, &c.body, [x, 79., 110.], true, 0.75 + 0.25 * emphasis)?;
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
                    c.detail(&n)?;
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
