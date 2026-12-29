//! The notch overlay: a collapsed pill fused to the top bezel that springs
//! open on hover into a wide panel of slides.
//!
//! Module layout:
//!
//! * [`anim`]     — springs and easing, no Win32
//! * [`backdrop`] — the desktop capture behind the frosted theme
//! * [`battery`]  — charging and low-battery toasts
//! * [`calendar`] — the iCal feed behind the Calendar slide
//! * [`effects`]  — the periodic border effects
//! * [`frame`]    — the silhouette, segments and pods for one frame
//! * [`state`]   — what is shown, how open it is, what is being typed
//! * [`geom`]    — the silhouette and its path
//! * [`hook`]    — the wheel hook, parked on its own thread
//! * [`media`]   — the Now Playing poller, on its own thread
//! * [`theme`]   — colour and type tokens
//! * [`timer`]   — the focus timer
//! * [`toggles`] — the Quick Toggles switches
//! * [`text`]    — DirectWrite, including the bundled private fonts
//! * [`text_strip`] — moving text that Windows scrolls by itself
//! * [`surface`] — the Direct2D target behind the layered window
//! * [`paint`]   — every slide, drawn
//! * [`preview`] — the notch drawn off screen for the Settings stage
//! * [`window`]  — the layered window, hit-testing and input

pub mod anim;
pub mod audio;
pub mod backdrop;
pub mod battery;
pub mod calendar;
pub mod clipboard;
pub mod effects;
pub mod frame;
pub mod geom;
pub mod hook;
pub mod keys;
pub mod layout;
pub mod media;
pub mod menu;
pub mod notify;
pub mod paint;
pub mod preview;
pub mod shelf;
pub mod state;
pub mod surface;
pub mod text;
pub mod text_strip;
pub mod theme;
pub mod timer;
pub mod toggles;
pub mod usage;
pub mod window;

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Arc;

use parking_lot::RwLock;

use crate::config::AppConfig;
use window::NotchWindow;

/// Quiet period after the last change before the config is written to disk, so
/// a burst of typing or scrolling produces one write rather than dozens.
const SAVE_DEBOUNCE: f32 = 0.9;

/// Requests from outside the notch — the tray menu — carried out on the
/// next tick. The way back from a setup the notch itself cannot be used to
/// undo, such as click-through on with hover-only opening.
pub mod rescue {
    use super::*;

    pub const OPEN: u8 = 1;
    pub const TOGGLE_CLICK_THROUGH: u8 = 2;
    pub const RESET_CONTROLS: u8 = 4;

    static PENDING: AtomicU8 = AtomicU8::new(0);
    static CLICK_THROUGH_ON: AtomicBool = AtomicBool::new(false);

    pub fn request(what: u8) {
        PENDING.fetch_or(what, Ordering::AcqRel);
    }

    pub(super) fn take() -> u8 {
        PENDING.swap(0, Ordering::AcqRel)
    }

    /// Whether clicks pass through right now, for the tray menu's tick mark.
    pub fn click_through_on() -> bool {
        CLICK_THROUGH_ON.load(Ordering::Acquire)
    }

    pub(super) fn publish(on: bool) {
        CLICK_THROUGH_ON.store(on, Ordering::Release);
    }
}

pub struct NotchManager {
    config: Arc<RwLock<AppConfig>>,
    window: Option<NotchWindow>,
    save_countdown: Option<f32>,
    /// Creating the window is only retried on the next config change, not every
    /// frame, so a hard failure does not spam the log at 60Hz.
    create_failed: bool,
}

/// Settings shows the same config, so have it draw what just changed here.
fn show_change_in_settings() {
    if let Some(ctx) = crate::gui::get_egui_context() {
        ctx.request_repaint();
    }
}

impl NotchManager {
    pub fn new(config: Arc<RwLock<AppConfig>>) -> Self {
        let (port, allowed, windows_listener_enabled, toast_duration_secs) = {
            let cfg = config.read();
            (
                cfg.notch.notifications.webhook_port,
                cfg.notch.notifications.allowed_apps.clone(),
                cfg.notch.notifications.windows_listener_enabled,
                cfg.notch.notifications.toast_duration_secs,
            )
        };
        notify::start_webhook_server(port, allowed);
        crate::native_notifications::set_toast_duration(toast_duration_secs);
        crate::native_notifications::set_enabled(windows_listener_enabled);

        Self {
            config,
            window: None,
            save_countdown: None,
            create_failed: false,
        }
    }

    /// Advance the notch by one frame. Returns whether it wants the next one
    /// at full rate; when it does not, the overlay thread drops to a slow
    /// poll instead of driving sixty frames a second into a picture that is
    /// not changing.
    pub fn tick(&mut self, dt: f32) -> bool {
        let requests = rescue::take();
        if requests & (rescue::TOGGLE_CLICK_THROUGH | rescue::RESET_CONTROLS) != 0 {
            let mut cfg = self.config.write();
            if requests & rescue::RESET_CONTROLS != 0 {
                cfg.notch.reset_controls();
            } else {
                cfg.notch.click_through = !cfg.notch.click_through;
            }
            cfg.save();
            drop(cfg);
            show_change_in_settings();
        }
        let enabled = {
            let cfg = self.config.read();
            rescue::publish(cfg.notch.click_through);
            cfg.notch.enabled
        };

        if !enabled {
            if self.window.is_some() {
                self.window = None;
            }
            self.create_failed = false;
            // The hook thread outlives the window, so tell it there is nothing
            // on screen; otherwise a stale bound rect would keep swallowing
            // chords over empty desktop.
            hook::silence();
            // Nothing runs for a notch that is not there: no folder watcher,
            // and above all no clipboard history being collected unseen.
            shelf::sync(&Default::default(), false, false);
            clipboard::sync(false, 0);
            return false;
        }

        if self.window.is_none() && !self.create_failed {
            let cfg = self.config.read();
            match NotchWindow::create(&cfg) {
                Ok(w) => self.window = Some(w),
                Err(e) => {
                    eprintln!("[notch] failed to create window: {e:?}");
                    self.create_failed = true;
                }
            }
        }

        let Some(window) = self.window.as_mut() else {
            return false;
        };
        if requests & rescue::OPEN != 0 {
            window.state.open_sticky();
        }
        if requests & rescue::TOGGLE_CLICK_THROUGH != 0 {
            window.state.flash_click_through();
        }

        // The write lock is held for the frame because inline editing and slide
        // changes mutate the config in place. Contention is with the settings
        // window only, which touches it at human speed.
        let outcome = {
            let mut cfg = self.config.write();
            window.tick(&mut cfg, dt)
        };

        // Raising the Settings window happens here, with the lock released.
        //
        // `window.tick` runs while this thread holds the config write lock, and
        // the foreground calls in `tray::restore_settings_window` are
        // synchronous: they make the Settings window's thread service a message
        // before returning. That thread takes the same config write lock at the
        // top of its own update, so calling them under the lock closed a cycle
        // -- the overlay thread waiting on the Settings thread, the Settings
        // thread waiting on the lock the overlay thread held -- and the window
        // hung as "Not Responding" until the app was killed.
        if outcome.open_settings {
            crate::tray::restore_settings_window();
        }

        // Quit from the notch's menu: save anything still waiting on the
        // debounce, then go — the same exit the tray's Exit takes.
        if outcome.quit {
            self.config.read().save();
            crate::dock::prepare_exit();
            std::process::exit(0);
        }

        if outcome.config_dirty {
            self.save_countdown = Some(SAVE_DEBOUNCE);
            show_change_in_settings();
        }

        if let Some(remaining) = self.save_countdown.as_mut() {
            *remaining -= dt;
            if *remaining <= 0.0 {
                self.save_countdown = None;
                self.config.read().save();
            }
        }

        outcome.animating
    }
}
