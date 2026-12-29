//! Settings draws the same drawer, with no live worker, input handler or notification store.
use super::*;
use crate::dock::stage::Picture;
use crate::notch::shelf;

/// Size, roundness, opacity, clock style, tab and tab animation.
type Settings = (SIZE, u32, u32, bool, usize, f32);

pub(crate) struct Sample {
    panel: Center,
    wheel: f32,
    icons: Option<std::sync::mpsc::Receiver<Vec<tray::Entry>>>,
    last: Option<(Settings, design::Look)>,
}

impl Sample {
    pub fn new() -> Result<Self> {
        let mut panel = unsafe {
            Center::with_layer(
                Control::Quick,
                RECT::default(),
                1.,
                true,
                Layer::offscreen()?,
            )?
        };
        panel.state.sound = Some((64, false));
        panel.state.brightness = Some(78);
        panel.state.battery = Some(86);
        panel.state.bluetooth = Some(true);
        panel.state.sample_alerts = Some(
            [
                ("Calendar", "Design review in 15 minutes", "10:15 AM"),
                ("Venu", "Your weekly summary is ready", "9:41 AM"),
                ("Mail", "Project notes from Sam", "9:18 AM"),
                ("Photos", "Album sync complete", "9:02 AM"),
                ("Clock", "Focus session complete", "8:50 AM"),
            ]
            .into_iter()
            .enumerate()
            .map(|(i, (app, title, time))| notify::Notification {
                id: i as u64,
                app: app.into(),
                title: title.into(),
                body: String::new(),
                level: Default::default(),
                timestamp_secs: 0,
                time_str: time.into(),
                read: false,
                source_key: None,
            })
            .collect(),
        );
        let (tx, rx) = std::sync::mpsc::channel();
        // Only local Windows icons. Keep shell lookups off the Settings thread.
        std::thread::spawn(move || {
            use windows::Win32::System::Com::*;
            let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            let root = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
            let icons = [
                ("Explorer", "explorer"),
                ("Notes", "System32\\notepad"),
                ("Terminal", "System32\\cmd"),
                ("Audio", "System32\\sndvol"),
                ("Info", "System32\\msinfo32"),
                ("Remote", "System32\\mstsc"),
                ("Monitor", "System32\\Taskmgr"),
                ("Cleanup", "System32\\cleanmgr"),
                ("Registry", "regedit"),
                ("Settings", "System32\\control"),
                ("Services", "System32\\services.msc"),
                ("Calculator", "System32\\calc"),
                ("Keyboard", "System32\\osk"),
                ("Magnifier", "System32\\Magnify"),
                ("Symbols", "System32\\charmap"),
                ("Narrator", "System32\\Narrator"),
                ("Printer", "System32\\printui"),
                ("Network", "System32\\rasphone"),
                ("Fonts", "System32\\fontview"),
                ("Resources", "System32\\resmon"),
            ]
            .into_iter()
            .map(|(name, path)| {
                let ext = if path.ends_with(".msc") { "" } else { ".exe" };
                tray::Entry {
                    identity: Default::default(),
                    venu: false,
                    window: None,
                    task: None,
                    can_invoke: false,
                    button: None,
                    name: name.into(),
                    icon: shelf::icon_for(&format!(r"{root}\{path}{ext}"), 48),
                }
            })
            .collect();
            if com.is_ok() {
                unsafe { CoUninitialize() };
            }
            let _ = tx.send(icons);
        });
        Ok(Self {
            panel,
            wheel: 0.,
            icons: Some(rx),
            last: None,
        })
    }
    pub fn tab_at(&self, p: POINT) -> Option<usize> {
        match self.panel.hit(p)?.action {
            Action::Tab(tab) => Some(tab_index(tab) as usize),
            _ => None,
        }
    }
    pub fn page_at(&self, p: POINT) -> Option<i32> {
        match self.panel.hit(p)?.action {
            Action::Page(n) => Some(n),
            _ => None,
        }
    }
    pub fn page(&mut self, n: i32) {
        self.panel.page(n);
        self.wheel = 0.;
        self.last = None;
    }
    // Let the whole panel body scroll, including gaps and the calendar.
    // At either end the wheel goes back to the surrounding Settings page.
    pub fn scroll_at(&mut self, p: POINT, lines: f32) -> bool {
        let c = &self.panel;
        if !c.inside(p)
            || c.point(p).1 < 99.
            || (lines > 0. && c.scroll == c.limit)
            || (lines < 0. && c.scroll == 0)
        {
            self.wheel = 0.;
            return false;
        }
        if self.wheel.signum() != lines.signum() {
            self.wheel = 0.;
        }
        self.wheel += lines;
        if self.wheel.abs() >= 1. {
            self.page(self.wheel.signum() as i32);
        }
        true
    }
    pub fn draw(
        &mut self,
        cfg: &crate::config::AppConfig,
        area: SIZE,
        dpi: f32,
        tab: usize,
        indicator: f32,
    ) -> Result<Option<Picture>> {
        let c = &mut self.panel;
        if let Some(rx) = &self.icons {
            match rx.try_recv() {
                Ok(icons) => {
                    c.state.icons = Some(icons);
                    self.icons = None;
                    self.last = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.icons = None;
                    c.state.icons = Some(vec![]);
                    self.last = None;
                }
                _ => {}
            }
        }
        let s = dpi
            .min(area.cx as f32 / (WIDTH + 12.))
            .min(area.cy as f32 / (HEIGHT + 12.))
            .max(0.1);
        let size = SIZE {
            cx: (WIDTH * s).ceil() as i32,
            cy: (HEIGHT * s).ceil() as i32,
        };
        let key = (
            area,
            cfg.dock.opacity,
            cfg.dock.roundness,
            cfg.notch.clock_24h,
            tab,
            indicator,
        );
        if c.scale == s
            && self
                .last
                .as_ref()
                .is_some_and(|(last, look)| *last == key && look.matches(&cfg.notch))
        {
            return Ok(None);
        }
        c.scale = s;
        c.size = size;
        c.at = POINT {
            x: (area.cx - size.cx) / 2,
            y: (area.cy - size.cy) / 2,
        };
        let next = [Control::Quick, Control::Tray, Control::Clock][tab];
        if c.tab != next {
            c.tab = next;
            c.scroll = 0;
            c.limit = 0;
            self.wheel = 0.;
        }
        c.state.h24 = cfg.notch.clock_24h;
        c.indicator_pos = indicator;
        unsafe {
            c.draw(&cfg.into())?;
        }
        self.last = Some((key, (&cfg.notch).into()));
        Ok(Some(Picture::read(
            &c.layer,
            c.at,
            c.size,
            [7. * s, 6. * s, (WIDTH - 7.) * s, (HEIGHT - 8.) * s],
            crate::design::panel_corner(cfg.dock.roundness) * s,
        )))
    }
    pub fn loading(&self) -> bool {
        self.icons.is_some()
    }
}

#[test]
#[ignore = "renders scrollable sample lists to temporary PNGs without opening the live drawer"]
fn sample_lists_probe() -> Result<()> {
    let mut sample = Sample::new()?;
    let icons = sample
        .icons
        .take()
        .unwrap()
        .recv_timeout(std::time::Duration::from_secs(10))
        .unwrap();
    sample.panel.state.icons = Some(icons);
    let cfg = crate::config::AppConfig::default();
    let area = SIZE { cx: 856, cy: 620 };
    let render =
        |s: &mut Sample, tab: usize| s.draw(&cfg, area, 1., tab, tab as f32).map(Option::unwrap);
    for (tab, name) in [(2, "notifications"), (1, "tray")] {
        let initial = render(&mut sample, tab)?;
        let point = |x, y| POINT {
            x: initial.at.x + x,
            y: initial.at.y + y,
        };
        let body = point(190, 254);
        let prev = point(296, 509);
        let next = point(336, 509);
        assert_eq!(sample.panel.scroll, 0);
        assert!(!sample.scroll_at(body, -1.));
        assert!(!sample.scroll_at(point(150, 79), 1.));
        assert_eq!(sample.page_at(next), Some(1));
        assert!(sample.scroll_at(body, 0.5));
        assert_eq!(sample.panel.scroll, 0);
        assert!(sample.scroll_at(body, 0.5));
        let moved = render(&mut sample, tab)?;
        assert_eq!(sample.panel.scroll, 1);
        assert_ne!(initial.rgba, moved.rgba);
        for (pic, suffix) in [(&initial, "start"), (&moved, "scrolled")] {
            image::save_buffer(
                std::env::temp_dir().join(format!("venu-sample-{name}-{suffix}.png")),
                &pic.rgba,
                pic.size.cx as u32,
                pic.size.cy as u32,
                image::ColorType::Rgba8,
            )
            .unwrap();
        }
        sample.page(sample.page_at(prev).unwrap());
        assert_eq!(sample.panel.scroll, 0);
        for _ in 0..sample.panel.limit {
            assert!(sample.scroll_at(body, 1.));
        }
        render(&mut sample, tab)?;
        assert!(!sample.scroll_at(body, 1.));
        assert_eq!(sample.page_at(next), None);
        assert!(sample.scroll_at(body, -1.));
    }
    Ok(())
}
