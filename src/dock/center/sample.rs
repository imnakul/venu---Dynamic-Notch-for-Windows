//! Settings draws the same drawer, with no live worker, input handler or notification store.
use super::*;
use crate::dock::stage::Picture;
use crate::notch::shelf;

pub(crate) struct Sample {
    panel: Center,
    icons: Option<std::sync::mpsc::Receiver<Vec<tray::Entry>>>,
    last: Option<(SIZE, u32, u32, bool, usize, f32)>,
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
                ("Clock", "System32\\timedate.cpl"),
                ("Display", "System32\\desk.cpl"),
                ("Monitor", "System32\\Taskmgr"),
                ("Paint", "System32\\mspaint"),
            ]
            .into_iter()
            .map(|(name, path)| {
                let ext = if path.ends_with(".cpl") { "" } else { ".exe" };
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
            icons: Some(rx),
            last: None,
        })
    }
    pub fn tab_at(&self, p: POINT) -> Option<usize> {
        let c = &self.panel;
        c.spots.iter().find_map(|spot| match spot.action {
            Action::Tab(tab)
                if spot.contains(
                    (p.x - c.at.x) as f32 / c.scale,
                    (p.y - c.at.y) as f32 / c.scale,
                ) =>
            {
                Some(tab_index(tab) as usize)
            }
            _ => None,
        })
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
        if self.last == Some(key) && c.scale == s {
            return Ok(None);
        }
        c.scale = s;
        c.size = size;
        c.at = POINT {
            x: (area.cx - size.cx) / 2,
            y: (area.cy - size.cy) / 2,
        };
        c.tab = [Control::Quick, Control::Tray, Control::Clock][tab];
        c.state.h24 = cfg.notch.clock_24h;
        c.indicator_pos = indicator;
        unsafe {
            c.draw(&cfg.dock)?;
        }
        self.last = Some(key);
        Ok(Some(Picture::read(
            &c.layer,
            c.at,
            c.size,
            [7. * s, 6. * s, (WIDTH - 7.) * s, (HEIGHT - 8.) * s],
            render::radius(48. * s, cfg.dock.roundness),
        )))
    }
    pub fn loading(&self) -> bool {
        self.icons.is_some()
    }
}
