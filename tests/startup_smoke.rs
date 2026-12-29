#![cfg(target_os = "windows")]

use std::fs::{self, File};
use std::io::Read;
use std::os::windows::io::AsRawHandle;
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::{BOOL, FILETIME, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::GetProcessTimes;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
    PostMessageW, WM_CLOSE, WM_COMMAND, WM_LBUTTONUP, WM_USER,
};

const TRAY_TITLE: &str = "VenuTray";
const SETTINGS_TITLE: &str = "Venu - Settings";
const BANNER_TITLE: &str = "VenuOverlay";
// Must stay in sync with WM_TRAY_ICON in src/tray.rs.
const WM_TRAY_ICON: u32 = WM_USER + 101;
const POLL_INTERVAL: Duration = Duration::from_millis(100);
const WINDOW_TIMEOUT: Duration = Duration::from_secs(8);
const QUIET_START_OBSERVATION: Duration = Duration::from_millis(1500);
/// Start-up and closing transitions are over by then.
const CPU_SETTLE: Duration = Duration::from_secs(2);
const CPU_OBSERVATION: Duration = Duration::from_secs(3);
/// Shares of one core. Wide enough for a debug build on a busy runner, and
/// far below the whole core a polling loop takes.
const IDLE_CORE_LIMIT: f64 = 0.25;
const BANNER_CORE_LIMIT: f64 = 0.5;

struct ChildProcess {
    child: Child,
    diagnostic_dir: PathBuf,
    remove_diagnostics: bool,
}

/// App-local Mesa binaries give the headless Windows runner a software
/// OpenGL context. The test owns and removes these files after all child
/// processes stop, and local runs without the CI runtime use the machine's
/// normal OpenGL driver.
struct SoftwareOpenGlRuntime {
    copied_files: Vec<PathBuf>,
}

impl SoftwareOpenGlRuntime {
    fn install() -> Self {
        let mut runtime = Self {
            copied_files: Vec::new(),
        };
        let Some(source_dir) = std::env::var_os("VENU_STARTUP_TEST_OPENGL_DIR").map(PathBuf::from)
        else {
            return runtime;
        };
        let executable = PathBuf::from(env!("CARGO_BIN_EXE_venu"));
        let executable_dir = executable
            .parent()
            .expect("Venu executable has a parent directory");

        for file_name in ["opengl32.dll", "libgallium_wgl.dll"] {
            let source = source_dir.join(file_name);
            assert!(source.is_file(), "Mesa smoke runtime is missing {source:?}");
            let destination = executable_dir.join(file_name);
            assert!(
                !destination.exists(),
                "refusing to replace existing OpenGL runtime {destination:?}"
            );
            fs::copy(&source, &destination)
                .unwrap_or_else(|error| panic!("copy Mesa runtime {source:?}: {error}"));
            runtime.copied_files.push(destination);
        }
        runtime
    }
}

impl Drop for SoftwareOpenGlRuntime {
    fn drop(&mut self) {
        for path in &self.copied_files {
            let _ = fs::remove_file(path);
        }
    }
}

impl ChildProcess {
    fn launch(args: &[&str], label: &str) -> Self {
        Self::launch_with_config(args, label, None)
    }
    fn launch_with_config(args: &[&str], label: &str, config: Option<&[u8]>) -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let temp_root = std::env::var_os("RUNNER_TEMP")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let diagnostic_dir = temp_root.join(format!(
            "venu-startup-smoke-{}-{label}-{nonce}",
            std::process::id()
        ));
        let local_app_data = diagnostic_dir.join("LocalAppData");
        let roaming_app_data = diagnostic_dir.join("AppData");
        fs::create_dir_all(&local_app_data).expect("create isolated LocalAppData");
        fs::create_dir_all(&roaming_app_data).expect("create isolated AppData");

        if let Some(bytes) = config {
            let dir = roaming_app_data.join("venu");
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("config.json"), bytes).unwrap();
        }
        let stdout = File::create(diagnostic_dir.join("stdout.log")).expect("create stdout log");
        let stderr = File::create(diagnostic_dir.join("stderr.log")).expect("create stderr log");
        let child = Command::new(env!("CARGO_BIN_EXE_venu"))
            .args(args)
            .env("APPDATA", roaming_app_data)
            .env("LOCALAPPDATA", local_app_data)
            .env("VENU_STARTUP_SMOKE", "1")
            .stdout(Stdio::from(stdout))
            .stderr(Stdio::from(stderr))
            .spawn()
            .expect("Venu should start");
        Self {
            child,
            diagnostic_dir,
            remove_diagnostics: false,
        }
    }

    fn id(&self) -> u32 {
        self.child.id()
    }

    fn assert_running(&mut self, phase: &str) {
        if self
            .child
            .try_wait()
            .expect("query child process")
            .is_some()
        {
            panic!("Venu exited during {phase}.\n{}", self.diagnostics(phase));
        }
    }

    fn diagnostics(&mut self, phase: &str) -> String {
        let status = match self.child.try_wait() {
            Ok(Some(status)) => format!("exited with {status}"),
            Ok(None) => "still running".to_owned(),
            Err(error) => format!("process status unavailable: {error}"),
        };
        let windows = process_windows(self.id())
            .into_iter()
            .map(|window| {
                format!(
                    "title={:?} class={:?} visible={}",
                    window.title, window.class_name, window.visible
                )
            })
            .collect::<Vec<_>>()
            .join("\n  ");
        let startup_log = read_diagnostic_file(
            &self
                .diagnostic_dir
                .join("LocalAppData")
                .join("Venu")
                .join("startup.log"),
        );
        let stdout = read_diagnostic_file(&self.diagnostic_dir.join("stdout.log"));
        let stderr = read_diagnostic_file(&self.diagnostic_dir.join("stderr.log"));
        let secondary_stdout =
            read_diagnostic_file(&self.diagnostic_dir.join("secondary-settings.stdout.log"));
        let secondary_stderr =
            read_diagnostic_file(&self.diagnostic_dir.join("secondary-settings.stderr.log"));
        format!(
            "phase={phase}\npid={} process={status}\nwindow enumeration:\n  {}\nstartup.log:\n{}\nstdout.log:\n{}\nstderr.log:\n{}\nsecondary-settings stdout:\n{}\nsecondary-settings stderr:\n{}\ndiagnostics at {}",
            self.id(),
            if windows.is_empty() { "(no top-level windows)" } else { &windows },
            startup_log,
            stdout,
            stderr,
            secondary_stdout,
            secondary_stderr,
            self.diagnostic_dir.display()
        )
    }

    /// Processor time used so far, across all threads.
    fn cpu_time(&self) -> Duration {
        let mut times = [FILETIME::default(); 4];
        let [created, exited, kernel, user] = &mut times;
        unsafe {
            GetProcessTimes(
                HANDLE(self.child.as_raw_handle()),
                created,
                exited,
                kernel,
                user,
            )
        }
        .expect("read process times");
        let ticks = |t: FILETIME| ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64;
        Duration::from_nanos((ticks(times[2]) + ticks(times[3])) * 100)
    }

    fn assert_cpu_below(&mut self, limit: f64, phase: &str) {
        thread::sleep(CPU_SETTLE);
        self.assert_running(phase);
        let (before, started) = (self.cpu_time(), Instant::now());
        thread::sleep(CPU_OBSERVATION);
        self.assert_running(phase);
        let share = (self.cpu_time() - before).as_secs_f64() / started.elapsed().as_secs_f64();
        println!("CPU, {phase}: {:.1}% of one core", share * 100.0);
        assert!(
            share < limit,
            "{phase} used {:.1}% of one core, limit {:.0}%.\n{}",
            share * 100.0,
            limit * 100.0,
            self.diagnostics(phase)
        );
    }

    fn stop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    fn clean_after_success(&mut self) {
        self.remove_diagnostics = true;
    }

    fn run_secondary(&mut self, args: &[&str], label: &str) -> ExitStatus {
        let stdout = File::create(self.diagnostic_dir.join(format!("{label}.stdout.log")))
            .expect("create secondary stdout log");
        let stderr = File::create(self.diagnostic_dir.join(format!("{label}.stderr.log")))
            .expect("create secondary stderr log");
        let mut child = Command::new(env!("CARGO_BIN_EXE_venu"))
            .args(args)
            .env("APPDATA", self.diagnostic_dir.join("AppData"))
            .env("LOCALAPPDATA", self.diagnostic_dir.join("LocalAppData"))
            .env("VENU_STARTUP_SMOKE", "1")
            .stdout(Stdio::from(stdout))
            .stderr(Stdio::from(stderr))
            .spawn()
            .expect("launch secondary Venu request");
        let deadline = Instant::now() + WINDOW_TIMEOUT;
        loop {
            if let Some(status) = child.try_wait().expect("query secondary process") {
                return status;
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let status = child.wait().ok();
                panic!(
                    "secondary Venu request {args:?} did not exit within {WINDOW_TIMEOUT:?} (status {status:?}).\n{}",
                    self.diagnostics(label)
                );
            }
            thread::sleep(POLL_INTERVAL);
        }
    }
}

impl Drop for ChildProcess {
    fn drop(&mut self) {
        self.stop();
        if self.remove_diagnostics {
            let _ = fs::remove_dir_all(&self.diagnostic_dir);
        }
    }
}

fn read_diagnostic_file(path: &std::path::Path) -> String {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(_) => return "(not written)".to_owned(),
    };
    let mut text = String::new();
    let _ = file.read_to_string(&mut text);
    const MAX: usize = 8 * 1024;
    if text.len() > MAX {
        text = text[text.len() - MAX..].to_owned();
    }
    if text.trim().is_empty() {
        "(empty)".to_owned()
    } else {
        text
    }
}

struct WindowInfo {
    hwnd: HWND,
    title: String,
    class_name: String,
    visible: bool,
}

unsafe extern "system" fn collect_process_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let (process_id, windows) = &mut *(lparam.0 as *mut (u32, Vec<WindowInfo>));
    let mut owner = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut owner));
    if owner != *process_id {
        return BOOL(1);
    }

    let mut title = [0u16; 512];
    let title_len = GetWindowTextW(hwnd, &mut title).max(0) as usize;
    let mut class_name = [0u16; 256];
    let class_len = GetClassNameW(hwnd, &mut class_name).max(0) as usize;
    windows.push(WindowInfo {
        hwnd,
        title: String::from_utf16_lossy(&title[..title_len]),
        class_name: String::from_utf16_lossy(&class_name[..class_len]),
        visible: IsWindowVisible(hwnd).as_bool(),
    });
    BOOL(1)
}

fn process_windows(process_id: u32) -> Vec<WindowInfo> {
    let mut search = (process_id, Vec::new());
    unsafe {
        let _ = EnumWindows(
            Some(collect_process_window),
            LPARAM(&mut search as *mut (u32, Vec<WindowInfo>) as isize),
        );
    }
    search.1
}

fn find_process_window(process_id: u32, title: &str) -> Option<HWND> {
    process_windows(process_id)
        .into_iter()
        .find(|window| window.title == title)
        .map(|window| window.hwnd)
}

fn wait_for_window(child: &mut ChildProcess, title: &str, phase: &str) -> HWND {
    let deadline = Instant::now() + WINDOW_TIMEOUT;
    loop {
        child.assert_running(phase);
        if let Some(hwnd) = find_process_window(child.id(), title) {
            if unsafe { IsWindowVisible(hwnd).as_bool() } {
                return hwnd;
            }
        }
        if Instant::now() >= deadline {
            panic!(
                "timed out waiting for visible window {title:?}.\n{}",
                child.diagnostics(phase)
            );
        }
        thread::sleep(POLL_INTERVAL);
    }
}

fn wait_for_window_handle(child: &mut ChildProcess, title: &str, phase: &str) -> HWND {
    let deadline = Instant::now() + WINDOW_TIMEOUT;
    loop {
        child.assert_running(phase);
        if let Some(hwnd) = find_process_window(child.id(), title) {
            return hwnd;
        }
        if Instant::now() >= deadline {
            panic!(
                "timed out waiting for HWND titled {title:?}.\n{}",
                child.diagnostics(phase)
            );
        }
        thread::sleep(POLL_INTERVAL);
    }
}

fn wait_for_no_window(child: &mut ChildProcess, title: &str, phase: &str) {
    let deadline = Instant::now() + WINDOW_TIMEOUT;
    loop {
        child.assert_running(phase);
        if find_process_window(child.id(), title).is_none() {
            return;
        }
        if Instant::now() >= deadline {
            panic!("unexpected {title:?} window.\n{}", child.diagnostics(phase));
        }
        thread::sleep(POLL_INTERVAL);
    }
}

fn assert_window_stays_absent(
    child: &mut ChildProcess,
    title: &str,
    duration: Duration,
    phase: &str,
) {
    let deadline = Instant::now() + duration;
    loop {
        child.assert_running(phase);
        if find_process_window(child.id(), title).is_some() {
            panic!("unexpected {title:?} window.\n{}", child.diagnostics(phase));
        }
        if Instant::now() >= deadline {
            return;
        }
        thread::sleep(POLL_INTERVAL);
    }
}

fn wait_for_hidden_window(child: &mut ChildProcess, title: &str, phase: &str) {
    let deadline = Instant::now() + WINDOW_TIMEOUT;
    loop {
        child.assert_running(phase);
        let hidden = find_process_window(child.id(), title)
            .is_none_or(|hwnd| unsafe { !IsWindowVisible(hwnd).as_bool() });
        if hidden {
            return;
        }
        if Instant::now() >= deadline {
            panic!("{title:?} did not hide.\n{}", child.diagnostics(phase));
        }
        thread::sleep(POLL_INTERVAL);
    }
}

fn close_settings(child: &mut ChildProcess, phase: &str) {
    let hwnd = wait_for_window(child, SETTINGS_TITLE, phase);
    unsafe {
        PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)).expect("post close request");
    }
    wait_for_hidden_window(child, SETTINGS_TITLE, "Settings close-to-tray");
}

#[test]
fn tray_default_startup_and_settings_restore_work_at_runtime() {
    let _software_opengl = SoftwareOpenGlRuntime::install();
    let mut first = ChildProcess::launch(&[], "first");
    wait_for_window(
        &mut first,
        SETTINGS_TITLE,
        "fresh install opens What’s new in Settings",
    );
    let path = first.diagnostic_dir.join("AppData/venu/config.json");
    let deadline = Instant::now() + WINDOW_TIMEOUT;
    let saved = loop {
        if let Some(data) = fs::read(&path)
            .ok()
            .and_then(|v| serde_json::from_slice::<serde_json::Value>(&v).ok())
        {
            if data["settings_window"]["last_news_version"] == env!("CARGO_PKG_VERSION") {
                break data;
            }
        }
        assert!(
            Instant::now() < deadline,
            "first launch did not record the release"
        );
        thread::sleep(POLL_INTERVAL);
    };
    first.stop();
    first.clean_after_success();
    let mut standalone = saved.clone();
    standalone["control_center"] = serde_json::json!(true);
    standalone["dock"]["enabled"] = serde_json::json!(false);
    let mut app = ChildProcess::launch_with_config(
        &[],
        "tray",
        Some(&serde_json::to_vec(&standalone).unwrap()),
    );
    // The tray owner HWND is intentionally hidden; Shell_NotifyIcon renders
    // its icon separately in Explorer's notification area.
    let tray = wait_for_window_handle(&mut app, TRAY_TITLE, "ordinary launch creates tray HWND");
    assert_window_stays_absent(
        &mut app,
        SETTINGS_TITLE,
        QUIET_START_OBSERVATION,
        "ordinary launch stays tray-only",
    );
    app.assert_cpu_below(IDLE_CORE_LIMIT, "tray only, Settings never opened");

    // Send the Windows tray command without opening Explorer's own menu.
    // The drawer is the only Dock surface allowed in standalone mode.
    let center_request = || unsafe {
        PostMessageW(tray, WM_COMMAND, WPARAM(2006), LPARAM(0)).expect("post Open Control Center")
    };
    assert!(find_process_window(app.id(), "Venu Dock").is_none());
    center_request();
    wait_for_window(
        &mut app,
        "Venu Dock",
        "standalone tray command shows Control Center",
    );
    assert_eq!(
        process_windows(app.id())
            .iter()
            .filter(|w| w.title == "Venu Dock")
            .count(),
        1
    );
    center_request();
    wait_for_no_window(
        &mut app,
        "Venu Dock",
        "second command closes Control Center",
    );

    // A sign-in style launch stays quiet when another copy is already running.
    let status = app.run_secondary(&["--startup"], "secondary-startup");
    assert!(status.success());
    wait_for_no_window(
        &mut app,
        SETTINGS_TITLE,
        "secondary --startup remains quiet",
    );

    // The explicit request must be routed to the already running tray process.
    let status = app.run_secondary(&["--settings"], "secondary-settings");
    assert!(status.success());
    wait_for_window(
        &mut app,
        SETTINGS_TITLE,
        "second-instance --settings opens primary window",
    );
    app.assert_running("primary Settings window opened");

    close_settings(&mut app, "Settings window is visible before close");
    app.assert_cpu_below(IDLE_CORE_LIMIT, "Settings closed to the tray");
    unsafe {
        PostMessageW(tray, WM_TRAY_ICON, WPARAM(0), LPARAM(WM_LBUTTONUP as isize))
            .expect("post tray click");
    }
    wait_for_window(&mut app, SETTINGS_TITLE, "tray callback reopens Settings");
    app.assert_running("tray callback reopened Settings");
    app.stop();

    // With no existing process, --settings must create a visible window itself.
    let mut direct_settings = ChildProcess::launch(&["--settings"], "settings");
    wait_for_window(
        &mut direct_settings,
        SETTINGS_TITLE,
        "first-instance --settings opens Settings",
    );
    direct_settings.assert_running("first-instance Settings window opened");
    direct_settings.stop();

    let mut scrolling = standalone;
    scrolling["overlay_enabled"] = serde_json::json!(true);
    scrolling["edges"]["top"] = serde_json::json!(true);
    scrolling["animation"]["speed"] = serde_json::json!(120.0);
    let mut banner = ChildProcess::launch_with_config(
        &[],
        "banner",
        Some(&serde_json::to_vec(&scrolling).unwrap()),
    );
    wait_for_window(&mut banner, BANNER_TITLE, "banner appears");
    banner.assert_cpu_below(BANNER_CORE_LIMIT, "banner scrolling");
    banner.stop();
    banner.clean_after_success();

    let mut older = saved;
    older["settings_window"]["last_news_version"] = serde_json::json!("previous-release");
    let mut updated = ChildProcess::launch_with_config(
        &["--updated"],
        "updated",
        Some(&serde_json::to_vec(&older).unwrap()),
    );
    wait_for_window(
        &mut updated,
        SETTINGS_TITLE,
        "update restart opens Settings",
    );
    updated.stop();
    updated.clean_after_success();
    app.clean_after_success();
    direct_settings.clean_after_success();
}
