//! Frame pacing for the overlay thread: how fast to animate, and a timer
//! precise enough to keep that rate.
//!
//! Windows' default sleep resolution is about 15.6 ms. A plain 16 ms wait
//! therefore often lasts 31 ms, so animation ran at 30 fps on many machines
//! and never above 60 on fast screens. The overlay thread now waits on a
//! high-resolution waitable timer and animates at the screen's own refresh
//! rate (or the user's chosen rate, see [`FrameRateConfig`]).

use crate::config::{AppConfig, FrameRateConfig};
use parking_lot::Mutex;
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, EnumDisplaySettingsW, GetMonitorInfoW, DEVMODEW, ENUM_CURRENT_SETTINGS,
    HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
};
use windows::Win32::System::Threading::{
    CreateWaitableTimerExW, SetWaitableTimer, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, INFINITE,
    TIMER_ALL_ACCESS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    MsgWaitForMultipleObjectsEx, MWMO_INPUTAVAILABLE, QS_ALLINPUT,
};

/// How long a read of the screens' refresh rates is trusted. A rate change
/// (a new monitor, a mode switch, a laptop dropping to 60 Hz on battery) is
/// picked up within this, without asking the driver on every frame.
const RATES_REFRESH: Duration = Duration::from_secs(2);

static RATES: Mutex<Option<(Instant, Vec<u32>)>> = Mutex::new(None);

/// The refresh rate of every monitor, in the order `EnumDisplayMonitors`
/// lists them, the same order as [`crate::notch::window::monitor_rects`].
/// `0` where a monitor does not report one.
fn read_refresh_rates() -> Vec<u32> {
    let mut rates: Vec<u32> = Vec::new();

    unsafe extern "system" fn cb(
        monitor: HMONITOR,
        _dc: HDC,
        _rect: *mut RECT,
        data: LPARAM,
    ) -> windows::Win32::Foundation::BOOL {
        let rates = &mut *(data.0 as *mut Vec<u32>);
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        let mut hz = 0;
        if GetMonitorInfoW(
            monitor,
            &mut info as *mut MONITORINFOEXW as *mut MONITORINFO,
        )
        .as_bool()
        {
            let mut mode = DEVMODEW {
                dmSize: std::mem::size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            if EnumDisplaySettingsW(
                PCWSTR(info.szDevice.as_ptr()),
                ENUM_CURRENT_SETTINGS,
                &mut mode,
            )
            .as_bool()
            {
                hz = mode.dmDisplayFrequency;
            }
        }
        rates.push(hz);
        true.into()
    }

    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(cb),
            LPARAM(&mut rates as *mut Vec<u32> as isize),
        );
    }
    rates
}

/// The refresh rate, in Hz, of monitor `index` (the notch's monitor
/// numbering). `0` when it is not known; [`FrameRateConfig::screen_fps`]
/// turns that into a usable rate.
pub fn screen_hz(index: usize) -> u32 {
    let mut cache = RATES.lock();
    let stale = cache
        .as_ref()
        .is_none_or(|(read_at, _)| read_at.elapsed() >= RATES_REFRESH);
    if stale {
        *cache = Some((Instant::now(), read_refresh_rates()));
    }
    let rates = &cache.as_ref().expect("filled above").1;
    // A saved index past the end falls back to the first monitor, as the
    // notch's own placement does.
    rates.get(index).or(rates.first()).copied().unwrap_or(0)
}

/// Frames a second the overlays animate at with `cfg`, on the notch's screen.
pub fn target_fps(cfg: &AppConfig) -> u32 {
    cfg.frame_rate
        .target_fps(screen_hz(cfg.notch.monitor_index))
}

/// Time between two animation frames at `fps`.
pub fn frame_interval(fps: u32) -> Duration {
    Duration::from_secs_f64(1.0 / fps.max(FrameRateConfig::MIN_FPS) as f64)
}

/// Waits for a frame deadline while still waking for window messages.
///
/// Uses a high-resolution waitable timer (Windows 10 1803 and later), which
/// wakes within about half a millisecond of the deadline without raising
/// the timer resolution for the whole system. Where one cannot be made, it
/// falls back to a millisecond wait, which is the old behaviour.
pub struct FrameTimer {
    timer: Option<HANDLE>,
}

impl FrameTimer {
    pub fn new() -> Self {
        let timer = unsafe {
            CreateWaitableTimerExW(
                None,
                PCWSTR::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )
        }
        .ok();
        if timer.is_none() {
            eprintln!("[frame] no high-resolution timer; frame pacing falls back to milliseconds");
        }
        Self { timer }
    }

    /// Sleep until `deadline`, or until a message or input arrives,
    /// whichever comes first.
    pub fn wait_until(&self, deadline: Instant) {
        let now = Instant::now();
        if deadline <= now {
            return;
        }
        let left = deadline - now;
        if let Some(timer) = self.timer {
            // Negative: relative to now, in 100 ns units.
            let due = -((left.as_nanos() / 100).max(1) as i64);
            if unsafe { SetWaitableTimer(timer, &due, 0, None, None, false) }.is_ok() {
                unsafe {
                    MsgWaitForMultipleObjectsEx(
                        Some(&[timer]),
                        INFINITE,
                        QS_ALLINPUT,
                        MWMO_INPUTAVAILABLE,
                    );
                }
                return;
            }
        }
        // Rounded up, so the loop never wakes just short of the deadline
        // and spins.
        let ms = left.as_millis() as u32 + 1;
        unsafe {
            MsgWaitForMultipleObjectsEx(None, ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        }
    }
}

impl Drop for FrameTimer {
    fn drop(&mut self) {
        if let Some(timer) = self.timer.take() {
            unsafe {
                let _ = CloseHandle(timer);
            }
        }
    }
}

/// The next frame deadline after a tick at `now` that was due at `due`.
///
/// While animating, deadlines advance by whole intervals from the previous
/// one, so the small lateness of each wake does not add up and drag the rate
/// below the target. A tick that ran more than an interval late (a stall, or
/// the first frame after idling) starts a fresh cadence from `now` instead of
/// rushing to catch up.
pub fn next_deadline(due: Instant, now: Instant, interval: Duration) -> Instant {
    let next = due + interval;
    if next > now {
        next
    } else {
        now + interval
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::FrameRateMode;

    fn rate(mode: FrameRateMode, custom: u32, battery: bool) -> FrameRateConfig {
        FrameRateConfig {
            mode,
            custom_fps: custom,
            save_battery: battery,
        }
    }

    #[test]
    fn frame_rate_match_screen_follows_the_screen() {
        let cfg = FrameRateConfig::default();
        assert_eq!(cfg.mode, FrameRateMode::MatchScreen);
        assert_eq!(cfg.target_fps(144), 144);
        assert_eq!(cfg.target_fps(60), 60);
        assert_eq!(cfg.target_fps(240), 240);
    }

    #[test]
    fn frame_rate_unknown_or_extreme_screens_stay_in_range() {
        let cfg = FrameRateConfig::default();
        assert_eq!(cfg.target_fps(0), 60, "no reported rate is taken as 60 Hz");
        assert_eq!(
            cfg.target_fps(1),
            60,
            "'hardware default' is taken as 60 Hz"
        );
        assert_eq!(cfg.target_fps(360), FrameRateConfig::MAX_FPS);
        assert_eq!(cfg.target_fps(24), FrameRateConfig::MIN_FPS);
    }

    #[test]
    fn frame_rate_custom_is_capped_by_the_screen() {
        let custom = |fps| rate(FrameRateMode::Custom, fps, false);
        assert_eq!(custom(90).target_fps(144), 90);
        assert_eq!(custom(200).target_fps(144), 144, "never above the screen");
        assert_eq!(custom(10).target_fps(144), FrameRateConfig::MIN_FPS);
    }

    #[test]
    fn frame_rate_save_battery_holds_every_mode_at_sixty() {
        assert_eq!(
            rate(FrameRateMode::MatchScreen, 120, true).target_fps(144),
            60
        );
        assert_eq!(rate(FrameRateMode::Custom, 120, true).target_fps(144), 60);
        assert_eq!(
            rate(FrameRateMode::Custom, 45, true).target_fps(144),
            45,
            "a lower custom rate is kept"
        );
        assert_eq!(
            rate(FrameRateMode::MatchScreen, 120, true).target_fps(50),
            50
        );
    }

    #[test]
    fn frame_rate_older_files_and_unknown_modes_load_as_match_screen() {
        let mut value = serde_json::to_value(AppConfig::default()).unwrap();
        value.as_object_mut().unwrap().remove("frame_rate");
        let cfg: AppConfig = serde_json::from_value(value).unwrap();
        assert_eq!(cfg.frame_rate, FrameRateConfig::default());

        let odd: FrameRateConfig =
            serde_json::from_str(r#"{"mode":"Warp","custom_fps":90,"save_battery":true}"#).unwrap();
        assert_eq!(odd.mode, FrameRateMode::MatchScreen);
        assert_eq!(odd.custom_fps, 90);
        assert!(odd.save_battery);
    }

    #[test]
    fn frame_rate_interval_matches_the_rate() {
        let at = |fps| frame_interval(fps).as_secs_f64() * 1000.0;
        assert!((at(60) - 16.667).abs() < 0.01);
        assert!((at(144) - 6.944).abs() < 0.01);
        assert!((at(240) - 4.167).abs() < 0.01);
    }

    #[test]
    fn frame_rate_deadlines_keep_cadence_without_catching_up() {
        let start = Instant::now();
        let step = Duration::from_millis(7);
        // Woke half a millisecond late: the next deadline still lands on
        // the grid, so the rate does not drift down.
        let late = start + Duration::from_micros(500);
        assert_eq!(next_deadline(start, late, step), start + step);
        // A long stall starts again from now rather than firing a burst of
        // frames to make up for it.
        let stalled = start + Duration::from_millis(50);
        assert_eq!(next_deadline(start, stalled, step), stalled + step);
    }

    /// Runs the overlay loop's pacing alone for a second at a few rates and
    /// prints what it achieved. Timing-dependent, so not run by default:
    /// `cargo test --bin venu frame_rate_measured -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn frame_rate_measured_pacing_reaches_the_target() {
        let timer = FrameTimer::new();
        for fps in [60, 144, 240] {
            let interval = frame_interval(fps);
            let start = Instant::now();
            let mut next = start;
            let mut frames = 0u32;
            while start.elapsed() < Duration::from_secs(1) {
                let now = Instant::now();
                if now < next {
                    timer.wait_until(next);
                    continue;
                }
                frames += 1;
                next = next_deadline(next, now, interval);
            }
            println!("target {fps} fps -> measured {frames}");
            assert!(frames as f64 >= fps as f64 * 0.9, "{fps}: {frames}");
        }
    }

    #[test]
    fn frame_rate_timer_waits_until_the_deadline() {
        let timer = FrameTimer::new();
        let start = Instant::now();
        timer.wait_until(start + Duration::from_millis(5));
        // A message can end the wait early, but a test thread has none.
        assert!(start.elapsed() >= Duration::from_millis(4));
    }
}
