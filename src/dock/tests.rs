use super::*;
fn sample() -> Vec<Item> {
    [
        "Explorer",
        "Terminal",
        "Notes",
        "",
        "Command Prompt",
        "Pictures",
        "",
        "Browser",
        "Editor",
    ]
    .iter()
    .enumerate()
    .map(|(i, p)| Item {
        path: p.to_string(),
        target: p.to_string(),
        name: p.to_string(),
        icon: None,
        system: false,
        pin: (i < 6).then_some(i),
        windows: if matches!(i, 0 | 2 | 7 | 8) {
            vec![1]
        } else {
            vec![]
        },
    })
    .collect()
}
#[test]
fn a_closed_window_is_noticed_once_and_a_save_prompt_is_not_a_close() {
    let start = Instant::now();
    let later = |s| start + std::time::Duration::from_secs(s);
    let mut closing = vec![(1, start), (2, start)];
    assert!(!any_closed(&mut closing, later(1), |_| true));
    assert!(any_closed(&mut closing, later(2), |id| id == 2));
    assert!(!any_closed(&mut closing, later(3), |id| id == 2));
    assert_eq!(closing.len(), 1);
    // Still asking about unsaved work. Stop watching without calling it closed.
    assert!(!any_closed(&mut closing, later(31), |_| true));
    assert!(closing.is_empty());
}

#[test]
fn a_screenshot_tool_leaves_the_dock_as_it_was() {
    assert!(!hides(false, false, true), "back after a full-screen app");
    assert!(hides(true, false, false), "a full-screen app hides it");
    assert!(!hides(true, true, false), "a screenshot must not hide it");
    assert!(
        hides(true, true, true),
        "a screenshot over a full-screen app"
    );
}
#[test]
fn every_pixel_between_icons_has_one_owner() {
    let items = sample();
    for scale in [1., 1.25, 1.5, 2.] {
        let area = RECT {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1080,
        };
        for i in 0..=30 {
            let lifts = [0.1, i as f32 / 30., 1., 0., 0.2, 0., 0., 0.4, 0.5];
            let l = Layout::new(&items, area, 48., scale, Default::default(), &lifts, 12);
            let y = l.at.y + ((l.plate.top + l.plate.bottom) / 2.) as i32;
            let mut prev = 0;
            for x in l.plate.left.ceil() as i32..l.plate.right.floor() as i32 {
                let next = l.hit(POINT { x: x + l.at.x, y }).unwrap();
                assert!(next == prev || next == prev + 1);
                prev = next;
            }
            assert_eq!(prev, items.len() - 1);
        }
    }
}
#[test]
fn persistent_pins_and_separators() {
    let mut cfg = Config::default();
    assert!(!cfg.enabled);
    cfg.pins.clear();
    assert!(cfg.pin("C:\\Music".into()));
    assert!(!cfg.pin("c:\\music".into()));
    cfg.pins.push(None);
    cfg.pin("C:\\App.lnk".into());
    let copy: Config = serde_json::from_str(&serde_json::to_string(&cfg).unwrap()).unwrap();
    assert_eq!(copy, cfg);
    let mut old = serde_json::to_value(AppConfig::default()).unwrap();
    old.as_object_mut().unwrap().remove("dock");
    assert!(
        !AppConfig::from_saved_json(&old.to_string())
            .unwrap()
            .0
            .dock
            .enabled
    );
    let saved = AppConfig {
        dock: Config {
            enabled: true,
            ..cfg
        },
        ..Default::default()
    };
    let (loaded, _) = AppConfig::from_saved_json(&serde_json::to_string(&saved).unwrap()).unwrap();
    assert_eq!(loaded.dock, saved.dock);
}

#[test]
#[ignore = "exercises drag and lock on an offscreen Dock without writing settings"]
fn dock_drag_probe() {
    unsafe {
        let shared = RwLock::new(AppConfig::default());
        let mut dock = Dock::new().unwrap();
        dock.cfg.tray = false;
        dock.cfg.genie = GenieMode::Instant;
        dock.applied = dock.cfg.pins.clone();
        dock.items = sample();
        dock.lifts = vec![0.; dock.items.len()];
        dock.area = RECT {
            left: -16000,
            top: -16000,
            right: -14000,
            bottom: -15000,
        };
        let tick = |dock: &mut Dock, msg, p| {
            if msg != 0 {
                INPUT.with(|q| q.borrow_mut().push((msg, p)));
            }
            dock.tick_at(&shared, 1. / 120., p);
        };
        DROPS.with(|q| q.borrow_mut().push("locked.txt".into()));
        tick(&mut dock, 0, POINT::default());
        assert_eq!(shared.read().dock.pins, dock.applied);
        let center = |dock: &Dock, i| {
            let r = Dock::icon_rect(dock.layout.as_ref().unwrap(), i);
            POINT {
                x: (r.left + r.right) / 2,
                y: (r.top + r.bottom) / 2,
            }
        };
        for (locked, end) in [
            (true, WM_LBUTTONUP),
            (false, WM_CAPTURECHANGED),
            (false, WM_LBUTTONUP),
            (true, WM_LBUTTONUP),
        ] {
            shared.write().dock.locked = locked;
            dock.cfg.locked = locked;
            let a = center(&dock, 7);
            let b = center(&dock, 8);
            let before = dock.items[7].path.clone();
            dock.show_menu(Some(7), a);
            assert!(dock.popup.is_some());
            tick(&mut dock, WM_LBUTTONDOWN, a);
            tick(&mut dock, 0, b);
            assert!(dock.popup.is_none());
            assert_eq!(dock.drag.is_some(), !locked);
            tick(&mut dock, end, b);
            assert!(dock.drag.is_none() && dock.press.is_none());
            assert_eq!(dock.items[7].path != before, !locked && end == WM_LBUTTONUP);
        }
        assert_eq!(dock.running_order, ["Editor", "Browser"]);
    }
}

#[test]
#[ignore = "Local Windows graphics and timing probe"]
fn dock_probe() {
    use std::{sync::Arc, time::Duration};
    use windows::Win32::System::Com::*;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        eprintln!(
            "process {} tray {:?} refresh {}",
            std::process::id(),
            taskbar::covered(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY)),
            crate::frame_rate::screen_hz(0)
        );
        // Match the app with an existing notch renderer before measuring the Dock.
        let base = AppConfig::default();
        let mut model = crate::notch::preview::Model::new(&base);
        model.settle(
            &base,
            &crate::notch::preview::Drive {
                resting: Some(crate::config::SlideKind::Clock),
                ..Default::default()
            },
        );
        let geo = model.geometry(&base);
        let mut renderer = crate::notch::preview::Renderer::new().unwrap();
        renderer.render(&base, &mut model, &geo, 1.).unwrap();
        std::thread::sleep(Duration::from_secs(3));
        let mut items = sample();
        let dir = std::env::var_os("TEMP").unwrap();
        let out = |file: &str| std::path::PathBuf::from(&dir).join(file);
        let mut layer = Layer::new(false).unwrap();
        let mut data = Vec::new();
        let cfg = Styled::from(Config {
            icon_backgrounds: true,
            christmas: true,
            ..Config::default()
        });
        let area = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 900,
        };
        for (item, path) in items.iter_mut().zip([
            r"C:\Windows\explorer.exe",
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
            r"C:\Windows\system32\notepad.exe",
            "",
            r"C:\Windows\System32\cmd.exe",
            r"C:\Windows\Fonts",
            "",
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
            r"C:\Windows\regedit.exe",
        ]) {
            if !path.is_empty() {
                item.icon = shelf::icon_for(path, 96).map(Arc::new);
            }
        }
        items.insert(0, Item::start());
        let timer = crate::frame_rate::FrameTimer::new();
        let rate = crate::frame_rate::screen_hz(0).clamp(60, 240);
        let interval = crate::frame_rate::frame_interval(rate);
        let mut samples = vec![];
        let mut next = Instant::now();
        let mut started = next;
        for frame in 0..rate * 5 {
            let pos = 4. + (frame as f32 * 0.024).sin() * 3.8;
            let lifts: Vec<_> = (0..items.len())
                .map(|i| (1. - ((i as f32 - pos).abs() / 2.5).min(1.)).powi(2))
                .collect();
            let now = Instant::now();
            let l = Layout::new(&items, area, 48., 1.25, Default::default(), &lifts, 12);
            layer
                .draw(&l, &items, &cfg, Some(pos.round() as usize), None)
                .unwrap();
            // Exercise the real layered-window upload without covering the user's desktop.
            layer
                .present(
                    POINT {
                        x: -30000,
                        y: -30000,
                    },
                    l.size,
                )
                .unwrap();
            if frame == 0 {
                layer
                    .surface
                    .read_rgba(l.size.cx as u32, l.size.cy as u32, &mut data);
                image::save_buffer(
                    out("venu-dock-hover.png"),
                    &data,
                    l.size.cx as u32,
                    l.size.cy as u32,
                    image::ColorType::Rgba8,
                )
                .unwrap();
                let y = (l.plate.top + l.plate.bottom) as usize / 2;
                let x = l.plate.left.floor() as usize - 3;
                assert_eq!(
                    data[(y * l.size.cx as usize + x) * 4 + 3],
                    0,
                    "no dark layer outside the glass"
                );
                next = Instant::now();
                started = next;
            } else {
                samples.push(now.elapsed().as_micros());
            }
            next = crate::frame_rate::next_deadline(next, Instant::now(), interval);
            while Instant::now() < next {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                timer.wait_until(next);
            }
        }
        samples.sort();
        eprintln!(
            "{} draws in {:.3}s median {}us p95 {}us over budget {}",
            samples.len(),
            started.elapsed().as_secs_f64(),
            samples[samples.len() / 2],
            samples[samples.len() * 95 / 100],
            samples
                .iter()
                .filter(|&&v| v > interval.as_micros())
                .count()
        );
        std::thread::sleep(Duration::from_secs(2));
        let mut g = gpu::Gpu::new().unwrap();
        g.set_area(-30000, -30000, 1280, 720).unwrap();
        let img = items[1].icon.as_ref().unwrap();
        let rows: Vec<_> = (0..65)
            .map(|i| (0., 1280., i as f64 * 720. / 64.))
            .collect();
        g.draw_many(&[(img, &rows, gpu::Look::flat(1280., 720.))], (0., 0.), 1.)
            .unwrap();
        g.release_texture();
        g.release_buffers();
        drop(g);
        eprintln!("idle window begins");
        let worker = Worker::new();
        for i in 0..6 {
            worker.request.send((cfg.pins.clone(), true)).unwrap();
            let (_, apps, _) = worker.result.recv_timeout(Duration::from_secs(5)).unwrap();
            if i == 0 {
                eprintln!(
                    "{} slots, {} running",
                    apps.len(),
                    apps.iter().filter(|a| !a.windows.is_empty()).count()
                );
            }
            std::thread::sleep(Duration::from_millis(850));
        }
    }
}

#[test]
#[ignore = "briefly reserves and releases a strip on the primary display"]
fn reservation_probe() {
    unsafe {
        let layer = Layer::new(false).unwrap();
        let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let info = || {
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            assert!(GetMonitorInfoW(monitor, &mut info).as_bool());
            info
        };
        let before = info();
        let mut bar = work_area::Reservation::default();
        let area = bar.area(layer.hwnd, before, 32, 0, 1.);
        let during = info();
        let again = bar.area(layer.hwnd, during, 32, 0, 1.);
        let layout = Layout::new(&sample(), area, 32., 1., Default::default(), &[], 12);
        drop(bar);
        let after = info();
        eprintln!(
            "Desktop bottom before {}, during {}, Dock bottom {}, after {}",
            before.rcWork.bottom, during.rcWork.bottom, area.bottom, after.rcWork.bottom
        );
        assert_eq!(after.rcWork, before.rcWork);
        assert_eq!(area, again);
        assert!(during.rcWork.bottom < before.rcWork.bottom);
        assert!(layout.at.y + layout.plate.top as i32 >= during.rcWork.bottom);
    }
}

#[test]
#[ignore = "requires Photos to be open"]
fn taskbar_window_probe() {
    let worker = Worker::new();
    worker
        .request
        .send((Config::default().pins, false))
        .unwrap();
    let (_, items, _) = worker
        .result
        .recv_timeout(std::time::Duration::from_secs(10))
        .unwrap();
    let label = "photos";
    {
        let matches: Vec<_> = items
            .iter()
            .filter(|i| i.target.to_lowercase().contains(label) && !i.windows.is_empty())
            .collect();
        eprintln!(
            "{label}: {} slots, {} icons",
            matches.len(),
            matches.iter().filter(|i| i.icon.is_some()).count()
        );
        assert_eq!(matches.len(), 1);
        assert!(matches.iter().all(|i| i.icon.is_some()));
    }
}

#[test]
#[ignore = "creates an offscreen Settings stand-in and Dock surface"]
fn settings_probe() {
    unsafe {
        let window = CreateWindowExW(
            WS_EX_APPWINDOW | WS_EX_NOACTIVATE,
            w!("STATIC"),
            w!("Venu - Settings"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            -30000,
            -30000,
            750,
            600,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        let layer = Layer::new(false).unwrap();
        let _ = ShowWindow(layer.hwnd, SW_SHOWNOACTIVATE);
        assert!(apps::app_path_for(layer.hwnd, Some(window)).is_none());
        assert!(apps::app_path_for(window, Some(window)).is_some());
        assert!(apps::app_path_for(window, None).is_none());
        // Exercise the same down/up queue as the real Dock, without sending
        // mouse events to a user's app or taking over the Windows taskbar.
        let shared = RwLock::new(AppConfig::default());
        let mut dock = Dock::new().unwrap();
        dock.cfg.genie = GenieMode::Instant;
        dock.cfg.tray = false;
        dock.area = RECT {
            left: -32000,
            top: -32000,
            right: -30000,
            bottom: -30000,
        };
        let mut example = sample().remove(0);
        example.windows = vec![window.0 as isize];
        dock.items = vec![Item::start(), example];
        dock.lifts = vec![0.; 2];
        let frame = |dock: &mut Dock| {
            dock.refresh = Some(Instant::now());
            dock.tick(&shared, 1. / 60.);
        };
        frame(&mut dock);
        let icon = Dock::icon_rect(dock.layout.as_ref().unwrap(), 1);
        let pos = POINT {
            x: (icon.left + icon.right) / 2,
            y: (icon.top + icon.bottom) / 2,
        };
        let _ = ShowWindow(window, SW_SHOWMINNOACTIVE);
        assert!(IsIconic(window).as_bool());
        INPUT.with(|q| {
            q.borrow_mut().extend([
                (WM_LBUTTONDOWN, pos),
                (WM_LBUTTONUP, pos),
                (WM_CAPTURECHANGED, pos),
            ])
        });
        frame(&mut dock);
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&msg);
        }
        assert!(dock.popup.is_none());
        assert!(!IsIconic(window).as_bool(), "one click restores the app");
        INPUT.with(|q| q.borrow_mut().push((WM_RBUTTONUP, pos)));
        frame(&mut dock);
        assert!(dock.popup.is_some(), "only right-click opens the menu");
        drop(dock);
        let _ = ShowWindow(window, SW_HIDE);
        assert!(apps::app_path_for(window, Some(window)).is_none());
        let _ = DestroyWindow(window);
    }
}

#[test]
fn shape_and_snow_preferences_round_trip() {
    let old: Config = serde_json::from_str(r#"{"size":32}"#).unwrap();
    assert!(!old.christmas && !old.icon_backgrounds);
    assert_eq!(render::radius(48., 0), 0.);
    assert_eq!(render::radius(48., 120), 24.);
    let edited = Config {
        icon_backgrounds: true,
        christmas: true,
        roundness: 77,
        ..old
    };
    assert_eq!(
        serde_json::from_str::<Config>(&serde_json::to_string(&edited).unwrap()).unwrap(),
        edited
    );
}

#[test]
#[ignore = "uses two overlapping offscreen Windows surfaces without changing the taskbar"]
fn magnified_icons_stay_in_front() {
    unsafe {
        crate::underlay::init();
        let shared = RwLock::new(AppConfig::default());
        let mut dock = Dock::new().unwrap();
        dock.cfg.tray = false;
        dock.cfg.previews = false;
        dock.cfg.genie = GenieMode::Instant;
        dock.cfg.size = 48;
        dock.area = RECT {
            left: -16000,
            top: -16000,
            right: -14000,
            bottom: -15000,
        };
        dock.items = vec![Item::start()];
        dock.lifts = vec![0.];
        let away = POINT::default();
        dock.tick_at(&shared, 1. / 120., away);
        let layout = dock.layout.as_ref().unwrap();
        let icon = Dock::icon_rect(layout, 0);
        let pointer = POINT {
            x: (icon.left + icon.right) / 2,
            y: (icon.top + icon.bottom) / 2,
        };
        let boundary = layout.at.y + layout.plate.top as i32 - 4;
        assert!(icon.top > boundary);
        // Reproduce a window above the plate that covers only the lifted icon.
        let app = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            w!("STATIC"),
            w!("Dock overlap test"),
            WS_POPUP | WS_VISIBLE,
            dock.area.left,
            dock.area.top,
            dock.area.right - dock.area.left,
            boundary - dock.area.top,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        let plate = dock.layer.hwnd;
        let foreground = GetForegroundWindow();
        assert_eq!(floor::lower(plate, app), plate);
        for _ in 0..40 {
            dock.tick_at(&shared, 1. / 120., pointer);
        }
        let lifted = Dock::icon_rect(dock.layout.as_ref().unwrap(), 0);
        assert!(lifted.top < boundary);
        assert_eq!(
            floor::lower(plate, app),
            app,
            "the lifted icon is behind the app"
        );
        assert_eq!(
            floor::lower(dock.layer.lowest(), app),
            app,
            "the glass stayed behind the app"
        );
        let cover = || {
            SetWindowPos(
                app,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            )
            .unwrap();
            assert_eq!(floor::lower(plate, app), plate);
        };
        cover();
        dock.tick_at(&shared, 1. / 120., pointer);
        assert_eq!(
            floor::lower(plate, app),
            plate,
            "no repeated raises on a steady hover"
        );
        // Simulate a different previous foreground without activating a
        // test window on the user's desktop. The pointer stays still.
        dock.hover_front = Some(app);
        dock.tick_at(&shared, 1. / 120., pointer);
        assert_eq!(floor::lower(plate, app), app, "app switch during hover");
        cover();
        dock.tick_at(&shared, 1. / 120., away);
        dock.tick_at(&shared, 1. / 120., pointer);
        assert_eq!(floor::lower(plate, app), app, "second hover");
        let mut bounds = RECT::default();
        GetWindowRect(app, &mut bounds).unwrap();
        assert_eq!(
            bounds,
            RECT {
                bottom: boundary,
                ..dock.area
            }
        );
        assert_eq!(GetForegroundWindow(), foreground);
        let _ = DestroyWindow(app);
    }
}

#[test]
#[ignore = "live frame timing through Dock tick including the separate panel, no taskbar changes"]
fn hover_probe() {
    use crate::frame_rate::*;
    use std::time::Duration;
    unsafe {
        // Set VENU_SAMPLED_BLUR to time the older blur instead.
        if std::env::var_os("VENU_SAMPLED_BLUR").is_none() {
            assert!(crate::underlay::init());
        }
        let shared = RwLock::new(AppConfig::default());
        let mut dock = Dock::new().unwrap();
        dock.area = RECT {
            left: -32000,
            top: -32000,
            right: -29440,
            bottom: -30560,
        };
        dock.cfg.size = 32;
        dock.cfg.opacity = 18;
        dock.worker
            .request
            .send((dock.cfg.pins.clone(), true))
            .unwrap();
        let (pins, items, icons) = dock
            .worker
            .result
            .recv_timeout(Duration::from_secs(8))
            .unwrap();
        dock.items = items;
        dock.applied = pins;
        dock.icons = icons;
        dock.lifts = vec![0.; dock.items.len()];
        let hz = target_fps(&shared.read());
        let interval = frame_interval(hz);
        let timer = FrameTimer::new();
        let cursor = |x| POINT { x, y: -30585 };
        let cx = -30720;
        dock.tick_at(&shared, 1. / 60., cursor(cx));
        assert!(dock.tray.is_some());
        let mut durations = vec![];
        let start = Instant::now();
        let mut next = start;
        let mut last = start;
        let mut moving = 0;
        for i in 0..hz * 4 {
            let now = Instant::now();
            let p = cursor(cx + (160. * (i as f32 * 0.04).sin()) as i32);
            if dock.tick_at(&shared, (now - last).as_secs_f32(), p) {
                moving += 1;
            }
            last = now;
            durations.push(now.elapsed().as_micros());
            next = next_deadline(next, now, interval);
            while Instant::now() < next {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
                timer.wait_until(next);
            }
        }
        durations.sort();
        eprintln!(
            "{} Hz, {} slots, {moving} active ticks in {:.3}s, median {}us p95 {}us over budget {}",
            hz,
            dock.items.len(),
            start.elapsed().as_secs_f64(),
            durations[durations.len() / 2],
            durations[durations.len() * 95 / 100],
            durations
                .iter()
                .filter(|&&d| d > interval.as_micros())
                .count()
        );
        assert!(moving > hz * 3);
    }
}

#[test]
fn dock_modes_load_old_switch_and_preserve_new_choices() {
    for (flag, mode) in [(true, GenieMode::MacDock), (false, GenieMode::Instant)] {
        let mut json = serde_json::to_value(AppConfig::default()).unwrap();
        json["dock"]["genie"] = serde_json::json!(flag);
        json["dock"]["enabled"] = serde_json::json!(true);
        for key in ["spacing", "clock_scale", "icon_scale"] {
            json["dock"].as_object_mut().unwrap().remove(key);
        }
        json["dock"]["tray_scale"] = serde_json::json!(71);
        let (mut saved, _) = AppConfig::from_saved_json(&json.to_string()).unwrap();
        assert!(saved.dock.enabled);
        assert_eq!(saved.dock.genie, mode);
        assert_eq!(saved.dock.spacing, Spacing::Standard);
        assert_eq!((saved.dock.clock_scale, saved.dock.icon_scale), (71, 71));
        assert!(!serde_json::to_string(&saved)
            .unwrap()
            .contains("tray_scale"));
        saved.dock.genie = GenieMode::Quick;
        saved.dock.spacing = Spacing::Spacious;
        saved.dock.clock_scale = 65;
        saved.dock.icon_scale = 115;
        assert_eq!(
            AppConfig::from_saved_json(&serde_json::to_string(&saved).unwrap())
                .unwrap()
                .0
                .dock,
            saved.dock
        );
    }
}

#[test]
fn padding_shrinks_icons_but_not_the_dock() {
    let area = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    let items = sample();
    let at = |padding| Layout::new(&items, area, 48., 1., Default::default(), &[], padding);
    let (normal, roomy, tight) = (at(PADDING_DEFAULT), at(PADDING_MAX), at(PADDING_MIN));
    let side = |l: &Layout| l.rects[0].right - l.rects[0].left;
    assert!((side(&normal) - 48.).abs() < 0.01, "default keeps the size");
    assert!(side(&roomy) < side(&normal) && side(&normal) < side(&tight));
    for l in [&normal, &roomy, &tight] {
        let plate = l.plate.bottom - l.plate.top;
        assert_eq!(plate, normal.plate.bottom - normal.plate.top);
        // The plate's bottom is the area's bottom, and every icon fits on it.
        assert_eq!(l.at.y + l.plate.bottom as i32, area.bottom);
        assert!(l
            .rects
            .iter()
            .all(|r| r.top > l.plate.top && r.bottom < l.plate.bottom));
        // Fully magnified icons still fit inside the window.
        let magnified = side(l) * 1.56;
        assert!(l.rects[0].bottom - magnified >= 0.);
    }
}

#[test]
fn control_center_preserves_existing_clock_users_and_independent_switches() {
    for dock in [false, true] {
        for tray in [false, true] {
            let mut cfg = AppConfig::default();
            cfg.dock.enabled = dock;
            cfg.dock.tray = tray;
            let mut old = serde_json::to_value(&cfg).unwrap();
            old.as_object_mut().unwrap().remove("control_center");
            let (loaded, _) = AppConfig::from_saved_json(&old.to_string()).unwrap();
            assert_eq!(loaded.control_center, dock && tray);
            for active in [false, true] {
                cfg.control_center = active;
                let (loaded, _) =
                    AppConfig::from_saved_json(&serde_json::to_string(&cfg).unwrap()).unwrap();
                assert_eq!(
                    (loaded.dock.enabled, loaded.dock.tray, loaded.control_center),
                    (dock, tray, active)
                );
            }
        }
    }
}

#[test]
#[ignore = "shows striped test windows on the primary screen for a few seconds"]
fn dock_glass_is_in_screenshots() {
    use crate::underlay::probe::*;
    start();
    let _back = stripes(200, 200, 700, 300);
    pump(150);
    assert!(
        contrast(&row(300, 300, 200)) > 200,
        "stripes are not on top"
    );
    unsafe {
        let mut layer = Layer::new(false).unwrap();
        let mut frame = |w: i32, at: POINT, alpha: u8| {
            let size = SIZE { cx: w, cy: 120 };
            let t = layer.begin(size).unwrap();
            let r = render::round(render::rect(10., 10., w as f32 - 20., 100.), 24.);
            layer.glass(&t, at, size, &r, 0.3).unwrap();
            t.EndDraw(None, None).unwrap();
            layer.present_alpha(at, size, alpha).unwrap();
        };
        let at = POINT { x: 260, y: 260 };
        frame(400, at, 255);
        pump(400);
        let glass = row(at.x + 60, at.y + 60, 280);
        save("dock", 220, 240, 480, 160);
        let edge = row(at.x + 11, at.y + 11, 4);
        eprintln!("glass contrast {} at {}", contrast(&glass), glass[100]);
        assert!(contrast(&glass) < 90, "no blur in the capture");
        assert!(contrast(&edge) > 200, "blur leaks past the rounded corner");
        // Grow, slide and fade like the menus and Control Center do.
        for i in 0..60 {
            let at = POINT {
                x: 220 + i * 3,
                y: 260,
            };
            frame(300 + i * 4, at, (55 + i * 3) as u8);
            pump(8);
        }
        frame(400, at, 255);
        pump(300);
        assert!(contrast(&row(at.x + 60, at.y + 60, 280)) < 90);
        // The stripes show through at 28 % either way; only the blur differs.
        let blurred = row(at.x + 60, at.y + 60, 280);
        transparency(false);
        pump(300);
        save("dock-solid", 220, 240, 480, 160);
        let solid = row(at.x + 60, at.y + 60, 280);
        assert!(solid[100] < blurred[100], "still blurring");
        transparency(true);
        pump(300);
        assert_eq!(row(at.x + 60, at.y + 60, 280), blurred);
        assert!(visible_to_capture(layer.hwnd));
        assert_ne!(layer.lowest(), layer.hwnd);
        layer.hide();
        pump(200);
        assert!(
            contrast(&row(at.x + 60, at.y + 60, 280)) > 200,
            "glass left behind"
        );
        assert_eq!(layer.lowest(), layer.hwnd);
    }
}
