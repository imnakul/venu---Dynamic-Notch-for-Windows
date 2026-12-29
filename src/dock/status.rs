//! Separate, non-magnifying system controls. Explorer owns the flyouts.
use super::{
    render::{color, divider, flush_plate, radius, rect, round},
    Layer, Styled,
};
use crate::{
    design,
    notch::{text::TextEngine, toggles},
};
use std::sync::atomic::{AtomicBool, Ordering};
use windows::{
    core::{w, Result, VARIANT},
    Networking::Connectivity::NetworkInformation,
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
        },
        System::{Com::*, Power::*, SystemInformation::GetLocalTime},
        UI::{Accessibility::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

fn shortcut(key: Option<VIRTUAL_KEY>) {
    unsafe {
        if [VK_LWIN, VK_RWIN, VK_CONTROL, VK_MENU, VK_SHIFT]
            .iter()
            .any(|k| GetAsyncKeyState(k.0 as i32) < 0)
        {
            return;
        }
        let event = |vk, flags| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        };
        let mut events = vec![event(VK_LWIN, KEYBD_EVENT_FLAGS(0))];
        if let Some(vk) = key {
            events.extend([event(vk, KEYBD_EVENT_FLAGS(0)), event(vk, KEYEVENTF_KEYUP)]);
        }
        events.push(event(VK_LWIN, KEYEVENTF_KEYUP));
        SendInput(&events, std::mem::size_of::<INPUT>() as i32);
    }
}
pub fn start() {
    shortcut(None)
}

fn overflow_name(name: &str) -> bool {
    [
        "Show hidden icons",
        "Show hidden icons Hide",
        "Show hidden icons Show",
    ]
    .iter()
    .any(|value| name.eq_ignore_ascii_case(value))
}

#[test]
fn recognize_expanded_and_collapsed_overflow() {
    assert!(overflow_name("Show Hidden Icons"));
    assert!(overflow_name("Show Hidden Icons Hide"));
    assert!(!overflow_name("Tray Input Indicator English"));
}

// Use the system button, never replay a click at a guessed screen position.
unsafe fn chevron(uia: &IUIAutomation) -> Result<IUIAutomationElement> {
    let task = FindWindowW(w!("Shell_TrayWnd"), None)?;
    let root = uia.ElementFromHandle(task)?;
    // On Windows 11, the input switcher and the overflow arrow both use
    // SystemTray.NormalButton / SystemTrayIcon. Never just pick the first.
    let buttons = uia.CreatePropertyCondition(
        UIA_ClassNamePropertyId,
        &VARIANT::from("SystemTray.NormalButton"),
    )?;
    let items = root.FindAll(TreeScope_Descendants, &buttons)?;
    for i in 0..items.Length()? {
        let button = items.GetElement(i)?;
        // Explorer appends " Hide" to the accessible name while the flyout is open.
        if button.CurrentAutomationId()? == "SystemTrayIcon"
            && overflow_name(&button.CurrentName()?.to_string())
        {
            return Ok(button);
        }
    }
    for class in [
        "SystemTray.ChevronIconView",
        "SystemTray.ChevronIcon",
        "SystemTray.OverflowButton",
    ] {
        let condition =
            uia.CreatePropertyCondition(UIA_ClassNamePropertyId, &VARIANT::from(class))?;
        if let Ok(button) = root.FindFirst(TreeScope_Descendants, &condition) {
            return Ok(button);
        }
    }
    // Classic Explorer uses a normal button in the notification area.
    let tray = FindWindowExW(task, None, w!("TrayNotifyWnd"), None)?;
    let button = FindWindowExW(tray, None, w!("Button"), None)?;
    uia.ElementFromHandle(button)
}
pub(super) unsafe fn invoke() -> Result<()> {
    let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
    let button = chevron(&uia)?;
    let invoke: IUIAutomationInvokePattern = button.GetCurrentPatternAs(UIA_InvokePatternId)?;
    invoke.Invoke()
}
fn overflow() {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let spawned=std::thread::Builder::new()
        .name("Dock tray".into())
        .spawn(||unsafe {
            let com = CoInitializeEx(None, COINIT_MULTITHREADED);
            let opened = com.is_ok() && invoke().is_ok();
            if com.is_ok() {CoUninitialize();}
            if !opened {
                let _ = MessageBoxW(
                    None,
                    w!("Venu couldn’t find the hidden icons button. Check the hidden icon menu in Windows taskbar settings."),
                    w!("Venu Dock"),
                    MB_OK | MB_ICONINFORMATION,
                );
            }
            BUSY.store(false, Ordering::Release);
        });
    if spawned.is_err() {
        BUSY.store(false, Ordering::Release);
    }
}

#[derive(Clone, Copy, PartialEq, Default)]
pub struct Indicators {
    network: Option<bool>,
    sound: Option<bool>,
    pub(super) battery: Option<u8>,
}
impl Indicators {
    pub fn read() -> Self {
        let network = NetworkInformation::GetInternetConnectionProfile()
            .and_then(|p| p.IsWlanConnectionProfile())
            .ok();
        let mut power = SYSTEM_POWER_STATUS::default();
        let battery = (unsafe { GetSystemPowerStatus(&mut power) }.is_ok()
            && power.BatteryFlag & 128 == 0
            && power.BatteryLifePercent <= 100)
            .then_some(power.BatteryLifePercent);
        Self {
            network,
            sound: toggles::states().sound,
            battery,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Control {
    Tray,
    Quick,
    Clock,
}
impl Control {
    pub(super) fn open(self) {
        match self {
            Self::Tray => overflow(),
            Self::Quick => shortcut(Some(VK_A)),
            Self::Clock => shortcut(Some(VK_N)),
        }
    }
}

/// Width of the clock part at 100%, in device-independent pixels.
const CLOCK: f32 = 126.;

#[derive(Clone, PartialEq)]
pub(super) struct View {
    pub(super) at: POINT,
    pub(super) size: SIZE,
    /// Tray symbols and battery text.
    scale: f32,
    /// Clock and date text, and the clock part of the panel.
    clock: f32,
    gap: f32,
    minute: [u16; 5],
    h24: bool,
    icons: Indicators,
    hover: Option<Control>,
    pressed: Option<Control>,
    /// On the screen's bottom edge: square bottom corners.
    pub(super) flush: bool,
}
impl View {
    pub(super) fn new(
        area: RECT,
        scale: f32,
        cfg: &super::Config,
        icons: Indicators,
        h24: bool,
    ) -> Self {
        let now = unsafe { GetLocalTime() };
        let gap = match cfg.spacing {
            super::Spacing::Compact => -5.,
            super::Spacing::Standard => 0.,
            super::Spacing::Spacious => 7.,
        };
        let width = if icons.battery.is_some() {
            284. + 4. * gap
        } else {
            240. + 3. * gap
        };
        let dpi = scale;
        let icon = scale * cfg.icon_scale.clamp(60, 120) as f32 / 100.;
        let clock = scale * cfg.clock_scale.clamp(60, 120) as f32 / 100.;
        // Both parts shrink together when the panel would be too wide.
        let wanted = (width - CLOCK) * icon + CLOCK * clock;
        let room = ((area.right - area.left) as f32 * 0.45 / wanted).min(1.);
        let scale = (icon * room).max(0.1);
        let clock = (clock * room).max(0.1);
        let base = cfg.size.clamp(32, 72) as f32;
        let size = SIZE {
            cx: ((width - CLOCK) * scale + CLOCK * clock).ceil() as i32,
            cy: (base * dpi * 1.48).round() as i32 + 2,
        };
        let at = POINT {
            x: area.right - size.cx - (10. * dpi) as i32,
            y: area.bottom - size.cy + 1,
        };
        Self {
            at,
            size,
            scale,
            clock,
            gap,
            minute: [now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute],
            h24,
            icons,
            hover: None,
            pressed: None,
            flush: false,
        }
    }
    pub(super) fn fit(
        &mut self,
        area: RECT,
        scale: f32,
        cfg: &super::Config,
        items: &[super::Item],
    ) -> RECT {
        let mut slots = area;
        let gap = area.right - self.at.x + (10. * scale) as i32;
        slots.right -= gap;
        let base = cfg.size.clamp(32, 72) as f32;
        let desired = (items.len() as f32 * (1. + cfg.spacing.gap()) + 2.8) * base * scale;
        slots.left += (slots.right - slots.left - desired.ceil() as i32).clamp(0, gap);
        let (_, b) =
            super::render::plate_metrics(items, slots, base, scale, cfg.spacing, cfg.padding);
        self.size.cy = (b * 1.48).round() as i32 + 2;
        self.at.y = area.bottom - self.size.cy + 1;
        // Preserve the resting height even when many pins force a smaller Dock.
        let cap = (self.size.cy - 2) as f32 / 46.;
        if self.scale > cap || self.clock > cap {
            let right = self.at.x + self.size.cx;
            let tray = (self.size.cx as f32 - CLOCK * self.clock) / self.scale;
            self.scale = self.scale.min(cap);
            self.clock = self.clock.min(cap);
            self.size.cx = (tray * self.scale + CLOCK * self.clock).ceil() as i32;
            self.at.x = right - self.size.cx;
        }
        slots
    }
    fn split(&self) -> f32 {
        self.size.cx as f32 - CLOCK * self.clock
    }
    fn hit(&self, p: POINT) -> Option<Control> {
        let x = p.x - self.at.x;
        let y = p.y - self.at.y;
        if x < 0 || x >= self.size.cx || y < 0 || y >= self.size.cy {
            return None;
        }
        Some(if (x as f32) < (44. + self.gap * 0.5) * self.scale {
            Control::Tray
        } else if (x as f32) < self.split() {
            Control::Quick
        } else {
            Control::Clock
        })
    }
}

pub struct Panel {
    layer: Layer,
    last: Option<View>,
    pressed: Option<Control>,
}
impl Panel {
    pub unsafe fn new() -> Result<Self> {
        Ok(Self {
            layer: Layer::new(true)?,
            last: None,
            pressed: None,
        })
    }
    pub fn hwnd(&self) -> HWND {
        self.layer.hwnd
    }
    pub fn lowest(&self) -> HWND {
        self.layer.lowest()
    }
    pub unsafe fn update(&mut self, mut v: View, cfg: &Styled, p: POINT) -> Result<()> {
        v.hover = v.hit(p).filter(|_| super::mouse_hover());
        v.pressed = self.pressed;
        if self.last.as_ref() != Some(&v) {
            Self::draw(&mut self.layer, &v, cfg)?;
            self.layer.present(v.at, v.size)?;
            self.last = Some(v);
        }
        Ok(())
    }
    pub(super) fn top(&self) -> Option<i32> {
        self.last.as_ref().map(|v| v.at.y)
    }
    pub(super) fn input(&mut self, msg: u32, p: POINT) -> (bool, Option<Control>) {
        let hit = self.last.as_ref().and_then(|v| v.hit(p));
        if msg == WM_LBUTTONUP && self.pressed.is_some() {
            return (true, self.pressed.take().filter(|c| Some(*c) == hit));
        }
        if msg == WM_CAPTURECHANGED {
            self.pressed = None;
            return (false, None);
        }
        if hit.is_none() {
            return (false, None);
        }
        if msg == WM_LBUTTONDOWN {
            self.pressed = hit;
        }
        (true, None)
    }
    pub(super) unsafe fn draw(layer: &mut Layer, v: &View, cfg: &Styled) -> Result<()> {
        let s = v.scale;
        let w = v.size.cx as f32;
        let h = v.size.cy as f32;
        let t = layer.begin(v.size)?;
        let b = t.CreateSolidColorBrush(&color(1., 0.18), None)?;
        let rad = radius(h - 2., cfg.roundness);
        let r = round(flush_plate(rect(1., 1., w - 2., h - 2.), rad, v.flush), rad);
        layer.glass(
            &t,
            v.at,
            v.size,
            &r,
            (cfg.opacity.clamp(36, 90) as f32) / 100.,
        )?;
        let split = v.split();
        let mid = h * 0.5;
        let a = (44. + v.gap * 0.5) * s;
        let half = (20. * s).min(mid - 4.);
        if let Some(hit) = v.hover {
            let (x, end) = match hit {
                Control::Tray => (6. * s, a),
                Control::Quick => (a, split - 3. * s),
                Control::Clock => (split + 3. * v.clock, w - 6. * v.clock),
            };
            b.SetColor(&color(
                1.,
                if v.pressed == Some(hit) { 0.19 } else { 0.095 },
            ));
            t.FillRoundedRectangle(
                &round(
                    rect(x, mid - half, end - x, half * 2.),
                    radius(half * 2., cfg.roundness),
                ),
                &b,
            );
        }
        divider(&t, &b, split, [1., h - 1.], s, design::DIVIDER);
        let engine = &layer.text;
        let text =
            |value: &str, font: &str, pt: f32, x: f32, cy: f32, alpha: f32, s: f32| -> Result<()> {
                let fmt = engine.format(
                    font,
                    pt * s,
                    if font == engine.icons {
                        DWRITE_FONT_WEIGHT_NORMAL
                    } else {
                        DWRITE_FONT_WEIGHT_SEMI_BOLD
                    },
                )?;
                let l = engine.layout(value, &fmt, 128. * s, 34. * s)?;
                let (width, height) = TextEngine::measure(&l);
                b.SetColor(&color(1., alpha));
                t.DrawTextLayout(
                    D2D_POINT_2F {
                        x: x - width * 0.5,
                        y: cy - height * 0.5,
                    },
                    &l,
                    &b,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
                Ok(())
            };
        let (glyphs, font) = (engine.icons, cfg.look.font.as_str());
        text(
            "\u{e70e}",
            glyphs,
            design::ICON_SMALL,
            25. * s,
            mid,
            design::HIGH,
            s,
        )?;
        text(
            match v.icons.network {
                Some(true) => "\u{e701}",
                Some(false) => "\u{e839}",
                None => "\u{e774}",
            },
            glyphs,
            18.,
            (60. + v.gap) * s,
            mid,
            design::HIGH,
            s,
        )?;
        text(
            toggles::Toggle::Sound.glyph(v.icons.sound != Some(false)),
            glyphs,
            18.,
            (91. + 2. * v.gap) * s,
            mid,
            design::HIGH,
            s,
        )?;
        if let Some(level) = v.icons.battery {
            text(
                &format!("{level}%"),
                font,
                design::BODY,
                (131. + 3. * v.gap) * s,
                mid,
                design::HIGH,
                s,
            )?;
        }
        let c = v.clock;
        let x = (split + w) * 0.5 - 2. * c;
        let [year, month, day, h, minute] = v.minute;

        let clock = if v.h24 {
            format!("{h:02}:{:02}", minute)
        } else {
            format!(
                "{}:{:02} {}",
                (h + 11) % 12 + 1,
                minute,
                if h < 12 { "AM" } else { "PM" }
            )
        };
        let months = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let date = format!("{} {} {}", day, months[month as usize - 1], year);
        text(
            &clock,
            font,
            design::TITLE,
            x,
            mid - 9. * c,
            design::HIGH,
            c,
        )?;
        text(&date, font, design::BODY, x, mid + 11. * c, design::MID, c)?;
        t.EndDraw(None, None)
    }
}

#[test]
#[ignore = "read-only Windows overflow button discovery"]
fn chevron_probe() {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
        let uia: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
        let b = chevron(&uia).unwrap();
        let _: IUIAutomationInvokePattern = b.GetCurrentPatternAs(UIA_InvokePatternId).unwrap();
    }
}

#[test]
fn status_targets_do_not_move_on_hover() {
    let area = RECT {
        left: -1920,
        top: 0,
        right: 0,
        bottom: 1080,
    };
    for scale in [1., 1.25, 1.5, 2.] {
        for battery in [None, Some(100)] {
            let v = View::new(
                area,
                scale,
                &Styled::default(),
                Indicators {
                    battery,
                    ..Default::default()
                },
                true,
            );
            let hit = |x: f32| {
                v.hit(POINT {
                    x: v.at.x + (x * scale) as i32,
                    y: v.at.y + v.size.cy / 2,
                })
            };
            assert_eq!(hit(24.), Some(Control::Tray));
            assert_eq!(hit(60.), Some(Control::Quick));
            assert_eq!(hit(91.), Some(Control::Quick));
            assert_eq!(hit(190.), Some(Control::Clock));
            assert!(v.at.x + v.size.cx < area.right);
        }
    }
}

#[test]
#[ignore = "offscreen clock panel preview"]
fn panel_probe() {
    unsafe {
        let mut panel = Panel::new().unwrap();
        for (name, level, spacing, (clock_scale, icon_scale), size) in [
            ("clock", None, super::Spacing::Standard, (100, 100), 48),
            (
                "battery",
                Some(100),
                super::Spacing::Spacious,
                (120, 120),
                32,
            ),
            ("compact", Some(42), super::Spacing::Compact, (60, 60), 32),
            (
                "small-clock",
                Some(80),
                super::Spacing::Standard,
                (60, 110),
                48,
            ),
        ] {
            let area = RECT {
                left: -32000,
                top: -32000,
                right: -30000,
                bottom: -30000,
            };
            let cfg = super::Config {
                size,
                spacing,
                clock_scale,
                icon_scale,
                ..Default::default()
            };
            let mut v = View::new(
                area,
                1.5,
                &cfg,
                Indicators {
                    network: Some(true),
                    sound: Some(true),
                    battery: level,
                },
                false,
            );
            v.fit(area, 1.5, &cfg, &[]);
            v.minute = [2026, 12, 18, 23, 58];
            Panel::draw(&mut panel.layer, &v, &cfg.into()).unwrap();
            let mut data = vec![];
            let (w, h) = (v.size.cx as u32, v.size.cy as u32);
            panel.layer.surface.read_rgba(w, h, &mut data);
            image::save_buffer(
                std::env::temp_dir().join(format!("venu-dock-{name}.png")),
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
fn tray_and_plate_use_identical_visible_pixel_bounds() {
    use super::{Item, Layout};
    for width in [900, 1920, 2560] {
        let area = RECT {
            left: -width,
            right: 0,
            top: 0,
            bottom: 1080,
        };
        for scale in [1., 1.25, 1.5, 2.] {
            for count in [5, 16, 32] {
                let items = vec![Item::start(); count];
                for (spacing, (clock_scale, icon_scale)) in [
                    (super::Spacing::Compact, (60, 60)),
                    (super::Spacing::Standard, (100, 100)),
                    (super::Spacing::Spacious, (120, 120)),
                    (super::Spacing::Standard, (60, 120)),
                ] {
                    for size in [32, 48, 72] {
                        let cfg = super::Config {
                            size,
                            spacing,
                            clock_scale,
                            icon_scale,
                            ..super::Config::default()
                        };
                        let mut v = View::new(area, scale, &cfg, Indicators::default(), true);
                        let slots = v.fit(area, scale, &cfg, &items);
                        let layout = Layout::new(
                            &items,
                            slots,
                            size as f32,
                            scale,
                            cfg.spacing,
                            &[],
                            cfg.padding,
                        );
                        assert_eq!(layout.at.y + layout.plate.top as i32, v.at.y + 1);
                        assert_eq!(
                            layout.at.y + layout.plate.bottom as i32,
                            v.at.y + v.size.cy - 1
                        );
                    }
                }
            }
        }
    }
}
