mod autostart;
mod config;
mod design;
mod dock;
mod flash;
mod font_families;
mod fonts;
mod frame_rate;
mod gui;
mod launch;
mod native_notifications;
mod notch;
mod overlay;
mod startup_log;
mod stats;
mod stats_math;
mod swipe;
mod tray;
mod underlay;
mod updates;

use parking_lot::RwLock;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows::Win32::System::Console::FreeConsole;
use windows::Win32::System::Threading::CreateMutexW;

/// Interval the overlay thread falls back to once nothing is animating.
///
/// Venu spends nearly all of its life like this: a collapsed pill showing the
/// same thing it showed a second ago. A tick at this rate reads the cursor,
/// drains the input bus and advances the springs — all of it arithmetic and a
/// syscall or two — and paints nothing, so the notch still opens the instant
/// the cursor reaches it without the process drawing identical frames at the
/// screen's refresh rate to sit still. While something moves, the thread
/// runs at the rate from Preferences › Animation instead (see
/// [`frame_rate`]).
const IDLE_POLL: Duration = Duration::from_millis(32);

use config::AppConfig;
use flash::FlashManager;
use gui::SettingsApp;
use launch::{settings_visible_from_args, waits_for_previous_copy};
use notch::NotchManager;
use overlay::OverlayManager;
use tray::SystemTray;

/// The Venu logo, for the Settings window title bar and taskbar button.
///
/// Decoded from the same PNG that `scripts/gen-icon.ps1` builds the exe icon
/// from, and scaled to 64px: large enough for the taskbar at 200% scaling,
/// small enough not to hand winit a megabyte of pixels it would shrink anyway.
fn create_app_icon_data() -> Option<egui::IconData> {
    const SIZE: u32 = 64;
    let logo = image::load_from_memory(include_bytes!("../assets/icon.png")).ok()?;
    let rgba = logo
        .resize_exact(SIZE, SIZE, image::imageops::FilterType::Lanczos3)
        .into_rgba8()
        .into_raw();
    Some(egui::IconData {
        rgba,
        width: SIZE,
        height: SIZE,
    })
}

/// The single-instance mutex, while this copy holds it.
static SINGLE_INSTANCE: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// Named mutex held for the life of the process. A second launch — say, the
/// user double-clicking the exe while the tray copy is already running —
/// finds it taken and quietly exits instead of fighting over the notch.
pub(crate) fn acquire_single_instance() -> bool {
    unsafe {
        let name = HSTRING::from("Local\\Venu.SingleInstance");
        match CreateMutexW(None, false, PCWSTR(name.as_ptr())) {
            Ok(handle) => {
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    // Let go at once: a handle kept here would keep the
                    // mutex alive after the other copy exits, and a copy
                    // waiting for it (`--updated`) would wait forever.
                    let _ = CloseHandle(handle);
                    return false;
                }
                // Kept for the life of the process; only an update lets go
                // early, see [`release_single_instance`].
                SINGLE_INSTANCE.store(handle.0 as isize, std::sync::atomic::Ordering::SeqCst);
                true
            }
            // If the mutex cannot be created, assume we are alone rather than
            // refusing to start for everyone.
            Err(_) => true,
        }
    }
}

/// Hand the notch to the updated copy just started, right before exiting.
pub(crate) fn release_single_instance() {
    let raw = SINGLE_INSTANCE.swap(0, std::sync::atomic::Ordering::SeqCst);
    if raw != 0 {
        unsafe {
            let _ = CloseHandle(HANDLE(raw as *mut core::ffi::c_void));
        }
    }
}

/// Keep launch-on-startup and the saved preference in step.
///
/// Store build: Windows owns the startup task, so the preference simply
/// follows what Windows says — including the user switching Venu off in
/// Settings › Apps › Startup. Nothing is ever switched on from here.
///
/// Registry build:
/// - Preference on: rewrite the entry, so an updated or moved `venu.exe`
///   never leaves a stale path registered for sign-in.
/// - Preference off but an entry exists: the installer wrote it, or the
///   config file was reset. Adopt it, so the toggle in Preferences matches
///   what actually happens at sign-in.
/// - Either way, an entry that starts another copy which still exists is
///   left alone: running a second copy from a download or build folder must
///   not quietly move sign-in to it. Switching the toggle on in that copy
///   still does, on purpose.
fn reconcile_autostart(config: &RwLock<AppConfig>) {
    if autostart::managed_by_windows() {
        match autostart::store_state() {
            Ok(state) => {
                let mut cfg = config.write();
                if cfg.launch_on_startup != state.is_on() {
                    cfg.launch_on_startup = state.is_on();
                    cfg.save();
                }
            }
            Err(e) => eprintln!("[startup] could not read the Store startup task: {e}"),
        }
        return;
    }

    let owner = autostart::entry_owner();
    if owner == autostart::EntryOwner::OtherCopy {
        return;
    }
    let mut cfg = config.write();
    if cfg.launch_on_startup {
        if let Err(e) = autostart::enable() {
            eprintln!("[startup] could not refresh the autostart entry: {e}");
        }
    } else if owner != autostart::EntryOwner::Nobody {
        match autostart::enable() {
            Ok(_) => {
                cfg.launch_on_startup = true;
                cfg.save();
            }
            Err(e) => eprintln!("[startup] could not adopt the autostart entry: {e}"),
        }
    }
}

fn run_overlay_thread(overlay_config: Arc<RwLock<AppConfig>>) {
    startup_log::record_event("overlay_thread_started");
    // WIC (used for notch wallpapers) needs an initialised apartment on
    // whichever thread decodes the image.
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        );
    }

    // Before any glass surface exists; each picks its kind of blur once.
    underlay::init();

    let _tray = match SystemTray::new() {
        Ok(tray) => Some(tray),
        Err(_) => {
            // A tray window is the normal Settings entry point. If Windows
            // refuses to create it, show Settings so the failure is visible
            // and the user can still reach the app controls.
            tray::request_settings_window();
            None
        }
    };
    let mut manager = OverlayManager::new();
    let mut notch = NotchManager::new(Arc::clone(&overlay_config));
    let mut flash = FlashManager::new();
    let mut dock = dock::Manager::default();
    let mut swipe = swipe::Manager::default();
    let timer = frame_rate::FrameTimer::new();
    let mut last_instant = Instant::now();
    let mut next_tick = last_instant;
    // Set while Venu itself moves the banner text. It has its own clock so
    // the notch and dock do not run at the animation rate along with it.
    let mut next_banner: Option<Instant> = None;
    let mut last_banner = last_instant;

    loop {
        // Process Win32 Message Queue for layered windows & System Tray
        unsafe {
            let mut msg = windows::Win32::UI::WindowsAndMessaging::MSG::default();
            while windows::Win32::UI::WindowsAndMessaging::PeekMessageW(
                &mut msg,
                None,
                0,
                0,
                windows::Win32::UI::WindowsAndMessaging::PM_REMOVE,
            )
            .as_bool()
            {
                let _ = windows::Win32::UI::WindowsAndMessaging::TranslateMessage(&msg);
                windows::Win32::UI::WindowsAndMessaging::DispatchMessageW(&msg);
            }
        }

        let now = Instant::now();
        // Input wakes the message pump, not the renderer. Rendering on
        // every wake lets mouse traffic (or our own window messages) run
        // the animation faster than the intended frame rate.
        if (dock::take_input_wake() | swipe::take_input_wake()) && next_tick > now {
            // Idle sleeps are much longer than a frame at 120+ Hz. Mouse
            // traffic may shorten that sleep, but never bypass the FPS cap.
            let interval =
                frame_rate::frame_interval(frame_rate::target_fps(&overlay_config.read()));
            next_tick = next_tick.min(last_instant + interval);
        }
        if next_banner.unwrap_or(next_tick) <= now {
            let dt = now.duration_since(last_banner).as_secs_f32();
            last_banner = now;
            let cfg = overlay_config.read();
            next_banner = manager.render_tick(&cfg, dt).then(|| {
                let interval = frame_rate::frame_interval(frame_rate::target_fps(&cfg));
                frame_rate::next_deadline(next_banner.unwrap_or(now), now, interval)
            });
        }
        if now < next_tick {
            timer.wait_until(next_banner.map_or(next_tick, |due| due.min(next_tick)));
            continue;
        }
        let dt = now.duration_since(last_instant).as_secs_f32();
        last_instant = now;

        underlay::tick();

        // Each of these reports whether it still has something in flight.
        // None of them do while Venu sits in the tray with the notch shut,
        // which is the state it is in almost all of the time.
        let (mut animating, mut fps) = {
            let cfg = overlay_config.read();
            let flashing = flash.tick(&cfg, dt);
            let swiping = swipe.tick(&cfg);
            let fps = swiping.unwrap_or_else(|| frame_rate::target_fps(&cfg));
            (flashing || swiping.is_some(), fps)
        };

        // Takes its own lock: inline editing writes back into the config.
        animating |= notch.tick(dt);
        if let Some(rate) = dock.tick(&overlay_config, dt) {
            fps = if animating { fps.max(rate) } else { rate };
            animating = true;
        }

        next_tick = if animating {
            frame_rate::next_deadline(next_tick, now, frame_rate::frame_interval(fps))
        } else {
            now + IDLE_POLL
        };
    }
}

fn main() {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--dock-taskbar-guard")) {
        dock::taskbar::run_guard();
        return;
    }
    startup_log::install_panic_hook();

    // Immediately detach console when launched from Windows Explorer
    unsafe {
        let _ = FreeConsole();
    }

    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let show_settings = settings_visible_from_args(args.iter());
    startup_log::record_event("process_starting");

    // A second copy would draw a second notch in the same place. A copy
    // started by an update waits for the old one to exit first.
    let mut alone = acquire_single_instance();
    if !alone && waits_for_previous_copy(args.iter()) {
        let deadline = Instant::now() + Duration::from_secs(15);
        while !alone && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(200));
            alone = acquire_single_instance();
        }
    }
    if !alone {
        if show_settings {
            tray::request_existing_settings();
        }
        startup_log::record_event("secondary_instance_exiting");
        return;
    }

    let config = Arc::new(RwLock::new(AppConfig::load()));
    let show_settings =
        show_settings || launch::open_release_news(&args, config.read().settings_window.news_due());
    updates::clean_up_after_update();
    updates::start(Arc::clone(&config));

    // The autostart entry is owned by the saved preference (the toggle under
    // Settings > App > Preferences); reconcile before anything renders.
    reconcile_autostart(&config);

    // Install the wake channel before starting the tray thread so early tray
    // or notch requests remain queued until the main thread is ready.
    let settings_requests = tray::install_settings_request_channel();

    // Spawn Overlay Render, System Tray & Win32 Message Loop thread.
    let overlay_config = Arc::clone(&config);
    let overlay_thread = std::thread::Builder::new()
        .name("Venu overlay".to_owned())
        .spawn(move || {
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run_overlay_thread(overlay_config)
            }))
            .is_err()
            {
                startup_log::record_event("overlay_thread_panicked");
                // The overlay thread's message loop is the tray's lifetime.
                // If it exits unexpectedly, wake Settings rather than leave
                // the main thread blocked with no visible way to recover.
                tray::request_settings_window();
            }
        });
    let overlay_started = overlay_thread.is_ok();
    startup_log::record_event(if overlay_started {
        "overlay_thread_spawned"
    } else {
        "overlay_thread_spawn_failed"
    });

    // Do not create eframe or a Settings window on a normal launch. eframe
    // forces its native viewport visible after the first rendered frame even
    // when NativeOptions requested a hidden window. The tray/notch wake channel
    // creates the GUI only when someone asks to open Settings.
    let show_settings = if show_settings {
        startup_log::record_event("settings_requested_by_launch_argument");
        true
    } else if !overlay_started {
        startup_log::record_event("settings_opening_after_overlay_spawn_failure");
        true
    } else {
        match settings_requests.recv() {
            Ok(()) => {
                startup_log::record_event("settings_request_received_by_main_thread");
                true
            }
            Err(_) => {
                startup_log::record_event("settings_request_channel_closed");
                false
            }
        }
    };
    if !show_settings {
        startup_log::record_event("process_exiting_without_settings");
        return;
    }
    startup_log::record_event("settings_gui_starting");

    // Settings draws its own window controls over the glass.
    let pinned = config.read().settings_window.pinned;
    let mut viewport_builder = eframe::egui::ViewportBuilder::default()
        .with_title("Venu - Settings")
        .with_inner_size(gui::initial_window_size())
        .with_min_inner_size(gui::MIN_WINDOW_SIZE)
        .with_resizable(true)
        .with_maximize_button(true)
        .with_decorations(false)
        .with_transparent(true)
        .with_visible(true)
        .with_active(true);
    if pinned {
        viewport_builder = viewport_builder.with_always_on_top();
    }

    if let Some(icon) = create_app_icon_data() {
        viewport_builder = viewport_builder.with_icon(icon);
    }

    let native_options = eframe::NativeOptions {
        viewport: viewport_builder,
        centered: true,
        ..Default::default()
    };

    let gui_config = Arc::clone(&config);
    if let Err(error) = eframe::run_native(
        "Venu",
        native_options,
        Box::new(move |cc| Ok(Box::new(SettingsApp::new(cc, gui_config, show_settings)))),
    ) {
        startup_log::record_eframe_error(&error);
    }
    startup_log::record_event("settings_gui_event_loop_returned");
}
