pub mod d2d_renderer;
pub(crate) mod gpu_strip;
pub mod win32_window;

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::config::{AppConfig, ColorConfig, EdgeSelection, FontConfig, PaddingConfig};
use crate::frame_rate;
use d2d_renderer::Edge;
use gpu_strip::Compositor;
use win32_window::Win32OverlayWindow;

/// How often the strips are re-laid-out when nothing in the settings has
/// changed. Only the screen resolution can move them from underneath us, and
/// that is not a per-frame event — but it does have to be picked up without a
/// restart.
const RELAYOUT_INTERVAL: Duration = Duration::from_secs(2);

/// How long to wait before asking again for a graphics device this PC could
/// not provide.
const COMPOSITOR_RETRY: Duration = Duration::from_secs(60);

/// The settings that decide where the strips sit and how they behave. Compared
/// against the last applied copy so the layout is not rebuilt — four Win32
/// calls per strip — on every frame.
#[derive(Debug, Clone, Copy, PartialEq)]
struct LayoutKey {
    enabled: bool,
    edges: EdgeSelection,
    padding: PaddingConfig,
    thickness: u32,
    always_on_top: bool,
    click_through: bool,
}

impl LayoutKey {
    fn of(config: &AppConfig) -> Self {
        Self {
            enabled: config.overlay_enabled,
            edges: config.edges,
            padding: config.padding,
            thickness: config.thickness,
            always_on_top: config.always_on_top,
            click_through: config.click_through,
        }
    }
}

/// The settings that decide what is drawn on a strip, whatever its position.
#[derive(Debug, Clone, PartialEq)]
struct Look {
    text: String,
    font: FontConfig,
    phrase_spacing: u32,
    colors: ColorConfig,
}

impl Look {
    fn of(config: &AppConfig) -> Self {
        Self {
            text: config.text.clone(),
            font: config.font.clone(),
            phrase_spacing: config.phrase_spacing,
            colors: config.colors.clone(),
        }
    }

    /// Checked on every tick, so it compares in place rather than cloning.
    fn same_picture(&self, config: &AppConfig) -> bool {
        self.phrase_spacing == config.phrase_spacing
            && self.colors == config.colors
            && self.font == config.font
            && self.text == config.text
    }
}

/// Whether a strip may be moved by the desktop compositor. Such a window
/// takes clicks over its whole area, so a clickable strip with a see-through
/// background, which has to let clicks between the letters pass, may not.
fn composited(config: &AppConfig) -> bool {
    config.click_through || config.colors.bg_color[3] * 255.0 >= 0.5
}

/// Whether the text moves at the screen's own rate, the only one the
/// compositor offers. A lower chosen rate is stepped by Venu.
fn smooth(config: &AppConfig) -> bool {
    let hz = frame_rate::screen_hz(config.notch.monitor_index);
    config.frame_rate.target_fps(hz) >= crate::config::FrameRateConfig::screen_fps(hz)
}

pub struct OverlayManager {
    windows: HashMap<Edge, Win32OverlayWindow>,
    layout: Option<LayoutKey>,
    laid_out_at: Instant,
    last_look: Option<Look>,
    compositor: Option<Compositor>,
    compositor_failed_at: Option<Instant>,
    /// Settings the compositor could not show, such as a phrase wider than a
    /// texture can be. Tried again once they change.
    refused: Option<(Look, LayoutKey)>,
}

impl OverlayManager {
    pub fn new() -> Self {
        Self {
            windows: HashMap::new(),
            layout: None,
            laid_out_at: Instant::now(),
            last_look: None,
            compositor: None,
            compositor_failed_at: None,
            refused: None,
        }
    }

    /// The compositor to put strips on, or `None` to draw them frame by frame.
    fn pick_compositor(&mut self, config: &AppConfig, layout: LayoutKey) -> Option<Compositor> {
        if self.compositor.as_ref().is_some_and(|c| !c.alive()) {
            eprintln!("[OverlayManager] Graphics device lost, making a new one");
            self.compositor = None;
            self.windows.retain(|_, win| !win.is_composited());
        }
        let refused = self
            .refused
            .as_ref()
            .is_some_and(|(look, at)| *at == layout && look.same_picture(config));
        if refused || !composited(config) {
            return None;
        }
        self.refused = None;
        let waiting = self
            .compositor_failed_at
            .is_some_and(|at| at.elapsed() < COMPOSITOR_RETRY);
        if self.compositor.is_none() && !waiting {
            match Compositor::new() {
                Ok(compositor) => {
                    self.compositor = Some(compositor);
                    self.compositor_failed_at = None;
                }
                Err(e) => {
                    eprintln!("[OverlayManager] No graphics device for the banner: {e:?}");
                    self.compositor_failed_at = Some(Instant::now());
                }
            }
        }
        self.compositor.clone()
    }

    fn sync_windows(&mut self, config: &AppConfig, layout: LayoutKey) {
        // The master switch is folded in here rather than short-circuiting the
        // caller, so turning it off takes the existing strips down through the
        // same path that unticking every edge would.
        let on = config.overlay_enabled;
        let edges_state = [
            (Edge::Top, on && config.edges.top),
            (Edge::Bottom, on && config.edges.bottom),
            (Edge::Left, on && config.edges.left),
            (Edge::Right, on && config.edges.right),
        ];
        if !edges_state.iter().any(|(_, enabled)| *enabled) {
            self.windows.clear();
            // Holds graphics memory that nothing is using now.
            self.compositor = None;
            return;
        }
        let compositor = self.pick_compositor(config, layout);

        for (edge, enabled) in edges_state {
            if !enabled {
                if self.windows.remove(&edge).is_some() {
                    eprintln!("[OverlayManager] Removed window for {:?}", edge);
                }
                continue;
            }
            // How a window reaches the screen is fixed when it is created.
            if let Some(win) = self.windows.get_mut(&edge) {
                if win.is_composited() == compositor.is_some() {
                    win.recalculate_geometry(config);
                    continue;
                }
            }
            match Win32OverlayWindow::create(edge, config, compositor.as_ref()) {
                Ok(win) => {
                    eprintln!("[OverlayManager] Created window for {:?}", edge);
                    self.windows.insert(edge, win);
                }
                Err(e) => {
                    eprintln!(
                        "[OverlayManager] Failed to create window for {:?}: {:?}",
                        edge, e
                    );
                    if compositor.is_some() {
                        self.refused = Some((Look::of(config), layout));
                    }
                }
            }
        }
    }

    /// Bring every strip that is up to date with the settings. Returns whether
    /// Venu has to keep calling this at the animation rate to move the text:
    /// not when it stands still, nor when the compositor scrolls it.
    pub fn render_tick(&mut self, config: &AppConfig, dt: f32) -> bool {
        // Laying the strips out means `SetWindowLongW` and `SetWindowPos` per
        // strip. Neither the settings nor the screen resolution change between
        // frames, so this runs on change and on a slow heartbeat instead.
        let layout = LayoutKey::of(config);
        let changed = !self
            .last_look
            .as_ref()
            .is_some_and(|look| look.same_picture(config));
        let relayout = changed
            || self.layout != Some(layout)
            || self.laid_out_at.elapsed() >= RELAYOUT_INTERVAL;
        if relayout {
            self.sync_windows(config, layout);
            self.layout = Some(layout);
            self.laid_out_at = Instant::now();
        }
        if changed {
            self.last_look = Some(Look::of(config));
        }
        if self.windows.is_empty() {
            return false;
        }

        let smooth = smooth(config);
        let mut moving = false;
        let mut failed = false;
        for (edge, win) in self.windows.iter_mut() {
            match win.update_and_render(config, dt, smooth, relayout) {
                Ok(steps) => moving |= steps,
                Err(e) => {
                    eprintln!("[OverlayManager] Render error for {:?}: {:?}", edge, e);
                    failed |= win.is_composited();
                }
            }
        }
        if failed {
            // A lost device gets replaced; anything else is these settings.
            if self.compositor.as_ref().is_some_and(|c| c.alive()) {
                self.refused = Some((Look::of(config), layout));
            }
            // Lay out again on the next tick, with whichever path is left.
            self.layout = None;
        }

        if config.always_on_top {
            let own: Vec<_> = self.windows.values().map(|win| win.hwnd()).collect();
            for win in self.windows.values_mut() {
                win.stay_on_top(&own);
            }
        }
        moving
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::FrameRateMode;

    #[test]
    fn only_settings_that_change_the_picture_redraw_the_strip() {
        let mut config = AppConfig::default();
        let look = Look::of(&config);
        config.animation.speed += 10.0;
        config.notch.always_on_top = !config.notch.always_on_top;
        assert!(look.same_picture(&config));
        config.colors.text_color[0] *= 0.5;
        assert!(!look.same_picture(&config));
    }

    #[test]
    fn a_clickable_see_through_strip_is_not_composited() {
        let mut config = AppConfig::default();
        config.colors.bg_color[3] = 0.0;
        config.click_through = false;
        assert!(!composited(&config));
        config.click_through = true;
        assert!(composited(&config));
        config.click_through = false;
        config.colors.bg_color[3] = 0.85;
        assert!(composited(&config));
    }

    #[test]
    fn a_lower_chosen_frame_rate_is_stepped() {
        let mut config = AppConfig::default();
        config.frame_rate.mode = FrameRateMode::MatchScreen;
        config.frame_rate.save_battery = false;
        assert!(smooth(&config));
        config.frame_rate.mode = FrameRateMode::Custom;
        config.frame_rate.custom_fps = crate::config::FrameRateConfig::MIN_FPS;
        assert!(!smooth(&config));
    }

    /// Red text on a black strip, as columns that hold any text.
    fn text_columns(x: i32, y: i32, w: i32, h: i32) -> Vec<bool> {
        use windows::Win32::Graphics::Gdi::*;
        let mut pixels = vec![0u32; (w * h) as usize];
        unsafe {
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, w, h);
            let old = SelectObject(dc, bitmap);
            BitBlt(dc, 0, 0, w, h, screen, x, y, SRCCOPY | CAPTUREBLT).unwrap();
            SelectObject(dc, old);
            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            GetDIBits(
                dc,
                bitmap,
                0,
                h as u32,
                Some(pixels.as_mut_ptr().cast()),
                &mut info,
                DIB_RGB_COLORS,
            );
            let _ = DeleteObject(bitmap);
            let _ = DeleteDC(dc);
            ReleaseDC(None, screen);
        }
        (0..w as usize)
            .map(|cx| (0..h as usize).any(|cy| pixels[cy * w as usize + cx] >> 16 & 0xff > 120))
            .collect()
    }

    fn process_cpu() -> Duration {
        use windows::Win32::Foundation::FILETIME;
        use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
        let mut t = [FILETIME::default(); 4];
        let [created, exited, kernel, user] = &mut t;
        unsafe { GetProcessTimes(GetCurrentProcess(), created, exited, kernel, user) }.unwrap();
        let ticks = |t: FILETIME| ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64;
        Duration::from_nanos((ticks(t[2]) + ticks(t[3])) * 100)
    }

    /// Shows a strip a third of the way down the screen for a few seconds and
    /// reads it back, on each way of moving it.
    #[test]
    #[ignore = "shows a strip on a real Windows desktop"]
    fn banner_probe() {
        use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
        let (w, screen_h) =
            unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        let mut config = AppConfig::default();
        config.overlay_enabled = true;
        config.edges = EdgeSelection {
            top: true,
            ..Default::default()
        };
        config.padding = PaddingConfig {
            top: screen_h as u32 / 3,
            ..Default::default()
        };
        config.thickness = 40;
        config.always_on_top = true;
        config.click_through = true;
        config.text = "VENU PROBE".into();
        config.phrase_spacing = 30;
        config.colors = ColorConfig {
            text_color: [1.0, 0.0, 0.0, 1.0],
            bg_color: [0.0, 0.0, 0.0, 1.0],
        };
        config.animation.speed = 120.0;
        let (y, h) = (screen_h / 3, 40);

        for (name, custom_fps, composited, reverse) in [
            ("compositor", None, true, false),
            ("compositor reversed", None, true, true),
            ("stepped", Some(60), true, false),
            ("drawn", None, false, false),
        ] {
            config.animation.reverse = reverse;
            config.frame_rate.mode = match custom_fps {
                Some(_) => FrameRateMode::Custom,
                None => FrameRateMode::MatchScreen,
            };
            config.frame_rate.custom_fps = custom_fps.unwrap_or(120);
            let mut manager = OverlayManager::new();
            if !composited {
                manager.refused = Some((Look::of(&config), LayoutKey::of(&config)));
            }
            let fps = frame_rate::target_fps(&config);
            let mut last = Instant::now();
            let mut ticks = 0;
            let mut run = |manager: &mut OverlayManager, seconds: f32| {
                let until = Instant::now() + Duration::from_secs_f32(seconds);
                while Instant::now() < until {
                    let now = Instant::now();
                    let steps = manager.render_tick(&config, (now - last).as_secs_f32());
                    last = now;
                    ticks += 1;
                    std::thread::sleep(if steps {
                        frame_rate::frame_interval(fps)
                    } else {
                        Duration::from_millis(32)
                    });
                }
            };
            run(&mut manager, 0.6);
            let win = &manager.windows[&Edge::Top];
            assert_eq!(win.is_composited(), composited, "{name}");
            let (at, a) = (Instant::now(), text_columns(0, y, w, h));
            run(&mut manager, 0.4);
            let (gap, b) = (at.elapsed().as_secs_f32(), text_columns(0, y, w, h));
            // The shift that best lines the two pictures up.
            let limit = 200.min(w as usize / 2);
            let shift = (-(limit as i32)..=limit as i32)
                .min_by_key(|s| {
                    (limit..w as usize - limit)
                        .filter(|&x| a[x] != b[(x as i32 + s) as usize])
                        .count()
                })
                .unwrap();
            let (cpu, start) = (process_cpu(), Instant::now());
            run(&mut manager, 3.0);
            let share = (process_cpu() - cpu).as_secs_f64() / start.elapsed().as_secs_f64();
            println!(
                "{name}: {} text columns, moved {shift} px in {gap:.3} s, {:.2}% of one core, {ticks} ticks",
                a.iter().filter(|c| **c).count(),
                share * 100.0
            );
            assert!(a.iter().any(|c| *c), "{name}: no text on screen");
            let expected = if reverse { 120.0 } else { -120.0 } * gap;
            assert!(
                (shift as f32 - expected).abs() < 15.0,
                "{name}: moved {shift}, expected {expected}"
            );
        }
    }
}
