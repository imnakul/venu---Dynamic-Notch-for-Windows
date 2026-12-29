#![cfg(target_os = "windows")]
//! The one change in `vendor/eframe`, on its own: a hidden window with a
//! repaint due must not keep the event loop spinning, and must still paint
//! once it is shown again. Unlike `startup_smoke`, this runs beside an open
//! copy of Venu.

use eframe::egui;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::HSTRING;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, IsWindowVisible, ShowWindowAsync, SW_HIDE, SW_SHOWNOACTIVATE,
};
use winit::platform::windows::EventLoopBuilderExtWindows;

const TITLE: &str = "Venu hidden window test";

struct App(Arc<AtomicUsize>);

impl eframe::App for App {
    fn update(&mut self, _ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

fn process_cpu() -> Duration {
    let mut t = [FILETIME::default(); 4];
    let [created, exited, kernel, user] = &mut t;
    unsafe { GetProcessTimes(GetCurrentProcess(), created, exited, kernel, user) }.unwrap();
    let ticks = |t: FILETIME| ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64;
    Duration::from_nanos((ticks(t[2]) + ticks(t[3])) * 100)
}

#[test]
#[ignore = "opens a small window on a real Windows desktop"]
fn a_hidden_window_with_a_repaint_due_waits_and_paints_when_shown() {
    let frames = Arc::new(AtomicUsize::new(0));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([200.0, 100.0])
            .with_active(false),
        event_loop_builder: Some(Box::new(|builder| {
            builder.with_any_thread(true);
        })),
        ..Default::default()
    };
    let counter = Arc::clone(&frames);
    eframe::run_native(
        TITLE,
        options,
        Box::new(move |cc| {
            let ctx = cc.egui_ctx.clone();
            let count = Arc::clone(&counter);
            // The checks run beside the window; a failure ends the process
            // with its message rather than leaving the window open.
            std::thread::spawn(move || {
                let checks = std::panic::AssertUnwindSafe(|| {
                    std::thread::sleep(Duration::from_secs(1));
                    let hwnd = unsafe { FindWindowW(None, &HSTRING::from(TITLE)) }.unwrap();
                    unsafe {
                        let _ = ShowWindowAsync(hwnd, SW_HIDE);
                    }
                    std::thread::sleep(Duration::from_millis(500));
                    assert!(!unsafe { IsWindowVisible(hwnd) }.as_bool());
                    ctx.request_repaint();
                    std::thread::sleep(Duration::from_millis(200));

                    let (cpu, start) = (process_cpu(), Instant::now());
                    std::thread::sleep(Duration::from_secs(2));
                    let share = (process_cpu() - cpu).as_secs_f64() / start.elapsed().as_secs_f64();
                    println!("hidden: {:.1}% of one core", share * 100.0);
                    assert!(share < 0.1, "a hidden window kept the loop busy");

                    let hidden = count.load(Ordering::SeqCst);
                    unsafe {
                        let _ = ShowWindowAsync(hwnd, SW_SHOWNOACTIVATE);
                    }
                    std::thread::sleep(Duration::from_millis(500));
                    let shown = count.load(Ordering::SeqCst);
                    println!("frames: {hidden} while hidden, {shown} once shown");
                    assert!(shown > hidden, "showing the window did not paint it");
                });
                if std::panic::catch_unwind(checks).is_err() {
                    std::process::exit(1);
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            });
            Ok(Box::new(App(counter)))
        }),
    )
    .unwrap();
}
