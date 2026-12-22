//! A single running app instance, shared by the Dock and Control Center.
//! Never use a tray label, saved launch path or bare PID as authority to stop an app.
use std::{collections::HashMap, path::Path, time::Duration};
use windows::{
    core::{HSTRING, PWSTR},
    Win32::{
        Foundation::*,
        Security::*,
        System::{Diagnostics::ToolHelp::*, ProcessStatus::*, Threading::*},
        UI::WindowsAndMessaging::*,
    },
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Task {
    pid: u32,
    started: u64,
    path: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Command {
    Show,
    Minimize,
    Close,
    Restart,
    Reveal,
    Info,
    End,
}

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn ticks(t: FILETIME) -> u64 {
    ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64
}

unsafe fn times(h: HANDLE) -> Option<(u64, u64)> {
    let [mut start, mut end, mut kernel, mut user] = [FILETIME::default(); 4];
    GetProcessTimes(h, &mut start, &mut end, &mut kernel, &mut user).ok()?;
    Some((ticks(start), ticks(kernel) + ticks(user)))
}

unsafe fn login(h: HANDLE) -> Option<LUID> {
    let mut token = HANDLE::default();
    OpenProcessToken(h, TOKEN_QUERY, &mut token).ok()?;
    let token = Handle(token);
    let mut stats = TOKEN_STATISTICS::default();
    let mut len = 0;
    GetTokenInformation(
        token.0,
        TokenStatistics,
        Some(std::ptr::addr_of_mut!(stats).cast()),
        std::mem::size_of_val(&stats) as u32,
        &mut len,
    )
    .ok()?;
    Some(stats.AuthenticationId)
}

pub(super) unsafe fn running() -> Option<HashMap<String, Vec<u32>>> {
    let mut paths = HashMap::<String, Vec<u32>>::new();
    let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
        return None;
    };
    let mut p = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut more = Process32FirstW(snapshot, &mut p);
    while more.is_ok() {
        if let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, p.th32ProcessID)
        {
            let mut buf = [0u16; 1024];
            let mut n = buf.len() as u32;
            if QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut n,
            )
            .is_ok()
            {
                paths
                    .entry(String::from_utf16_lossy(&buf[..n as usize]).to_lowercase())
                    .or_default()
                    .push(p.th32ProcessID);
            }
            let _ = CloseHandle(process);
        }
        more = Process32NextW(snapshot, &mut p);
    }
    let _ = CloseHandle(snapshot);
    Some(paths)
}

fn shared_host(path: &str) -> bool {
    let name = Path::new(path)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    matches!(
        name.as_str(),
        "explorer.exe"
            | "applicationframehost.exe"
            | "runtimebroker.exe"
            | "shellexperiencehost.exe"
            | "startmenuexperiencehost.exe"
            | "searchhost.exe"
            | "sihost.exe"
            | "taskhostw.exe"
            | "svchost.exe"
            | "dwm.exe"
            | "winlogon.exe"
            | "csrss.exe"
            | "conhost.exe"
            | "dllhost.exe"
            | "rundll32.exe"
            | "ctfmon.exe"
            | "securityhealthsystray.exe"
            | "textinputhost.exe"
            | "fontdrvhost.exe"
    )
}

const QUERY: PROCESS_ACCESS_RIGHTS =
    PROCESS_ACCESS_RIGHTS(PROCESS_QUERY_LIMITED_INFORMATION.0 | PROCESS_SYNCHRONIZE.0);
const GONE: &str = "This app has closed or changed. Open its menu again.";
const DENIED: &str = "Windows denied access to this app. Venu left it running.";

// Two close requests must never race to launch two replacements.
static RESTARTING: parking_lot::Mutex<Vec<u32>> = parking_lot::Mutex::new(Vec::new());
struct RestartGuard(u32);
impl RestartGuard {
    fn acquire(pid: u32) -> Option<Self> {
        let mut busy = RESTARTING.lock();
        if busy.contains(&pid) {
            return None;
        }
        busy.push(pid);
        Some(Self(pid))
    }
}
impl Drop for RestartGuard {
    fn drop(&mut self) {
        RESTARTING.lock().retain(|p| *p != self.0);
    }
}

impl Task {
    unsafe fn inspect(pid: u32, h: HANDLE) -> Option<Self> {
        if pid == std::process::id() || WaitForSingleObject(h, 0) != WAIT_TIMEOUT {
            return None;
        }
        let mut critical = BOOL::default();
        IsProcessCritical(h, &mut critical).ok()?;
        if critical.as_bool() || login(h)? != login(GetCurrentProcess())? {
            return None;
        }
        let mut buf = [0u16; 2048];
        let mut len = buf.len() as u32;
        QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
            .ok()?;
        let path = String::from_utf16(&buf[..len as usize]).ok()?;
        if shared_host(&path) || !Path::new(&path).is_absolute() {
            return None;
        }
        Some(Self {
            pid,
            started: times(h)?.0,
            path,
        })
    }

    #[cfg(test)]
    pub(super) fn example() -> Self {
        Self {
            pid: 0,
            started: 0,
            path: r"C:\Samples\Messenger.exe".into(),
        }
    }

    pub(super) fn capture(pid: u32) -> Option<Self> {
        unsafe {
            let h = Handle(OpenProcess(QUERY, false, pid).ok()?);
            Self::inspect(pid, h.0)
        }
    }

    pub(super) fn for_window(id: isize, target: &str) -> Option<Self> {
        unsafe {
            let h = HWND(id as _);
            let task = Self::capture(super::apps::window_pid(h, None)?)?;
            if task.matches_path(target) {
                return Some(task);
            }
            let (path, app_id) = super::apps::app_path(h)?;
            (task.path == path
                && app_id
                    .as_deref()
                    .is_some_and(|a| target.eq_ignore_ascii_case(a)))
            .then_some(task)
        }
    }

    pub(super) fn matches_path(&self, path: &str) -> bool {
        self.path.eq_ignore_ascii_case(path)
    }

    fn open(&self, rights: PROCESS_ACCESS_RIGHTS) -> Result<Handle, &'static str> {
        unsafe {
            let h = Handle(OpenProcess(QUERY | rights, false, self.pid).map_err(|e| {
                if e.code() == E_ACCESSDENIED {
                    DENIED
                } else {
                    GONE
                }
            })?);
            if Self::inspect(self.pid, h.0).as_ref() != Some(self) {
                return Err(GONE);
            }
            Ok(h)
        }
    }

    pub(super) fn name(&self) -> &str {
        Path::new(&self.path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("App")
    }

    pub(super) fn can_restart(&self) -> bool {
        let path = self.path.to_ascii_lowercase();
        !unsafe { windows::Win32::UI::Shell::IsUserAnAdmin().as_bool() }
            && path.ends_with(".exe")
            && !path.contains(r"\windowsapps\")
            && !path.contains(r"\windows\")
            && !path.starts_with(r"\\")
            && !matches!(
                self.name().to_ascii_lowercase().as_str(),
                "cmd.exe"
                    | "powershell.exe"
                    | "pwsh.exe"
                    | "python.exe"
                    | "node.exe"
                    | "javaw.exe"
                    | "wscript.exe"
            )
    }

    fn window(&self, id: Option<isize>) -> Result<HWND, &'static str> {
        let h = HWND(id.ok_or(GONE)? as _);
        unsafe {
            (super::apps::window_pid(h, None) == Some(self.pid))
                .then_some(h)
                .ok_or(GONE)
        }
    }

    // Hold the original handle through confirmation. Reopen with stop permission
    // only after consent, then verify creation time, login and path again.
    fn end(&self, confirm: impl FnOnce(&str) -> bool) -> Result<(), &'static str> {
        let original = self.open(PROCESS_ACCESS_RIGHTS(0))?;
        let question = format!(
            "End {} (PID {})?\n\nThis stops all windows and tray activity in this process. You may lose unsaved work.\n\n{}",
            self.name(),self.pid,self.path
        );
        if !confirm(&question) {
            return Ok(());
        }
        unsafe {
            if WaitForSingleObject(original.0, 0) != WAIT_TIMEOUT {
                return Err(GONE);
            }
            let h = self.open(PROCESS_TERMINATE)?;
            TerminateProcess(h.0, 1).map_err(|_| DENIED)?;
            if WaitForSingleObject(h.0, 3000) != WAIT_OBJECT_0 {
                return Err("Windows has not confirmed that the app stopped.");
            }
        }
        Ok(())
    }

    fn usage(&self) -> Option<String> {
        unsafe {
            let h = self.open(PROCESS_ACCESS_RIGHTS(0)).ok()?;
            let sample = || {
                let (mut kernel, mut user) = (FILETIME::default(), FILETIME::default());
                GetSystemTimes(None, Some(&mut kernel), Some(&mut user)).ok()?;
                Some((times(h.0)?.1, ticks(kernel) + ticks(user)))
            };
            let (used, total) = sample()?;
            std::thread::sleep(Duration::from_millis(200));
            let (now, elapsed) = sample()?;
            let cpu = 100. * now.saturating_sub(used) as f64
                / elapsed.saturating_sub(total).max(1) as f64;
            let mut mem = PROCESS_MEMORY_COUNTERS::default();
            let bytes = std::mem::size_of_val(&mem) as u32;
            GetProcessMemoryInfo(h.0, &mut mem, bytes).ok()?;
            Some(format!(
                "CPU {:.1}%   ·   RAM {} MB",
                cpu.min(100.),
                mem.WorkingSetSize / 1_048_576
            ))
        }
    }

    // No permanent sampler. One short measurement only while a menu opens.
    pub(super) fn summary(&self) -> std::sync::mpsc::Receiver<String> {
        let (tx, rx) = std::sync::mpsc::channel();
        let task = self.clone();
        let _ = std::thread::Builder::new()
            .name("Venu app usage".into())
            .spawn(move || {
                if let Some(s) = task.usage() {
                    let _ = tx.send(s);
                }
            });
        rx
    }

    fn execute(&self, cmd: Command, id: Option<isize>) -> Result<(), &'static str> {
        use Command::*;
        if cmd == End {
            return self.end(|msg| confirm("End task", msg));
        }
        let h = self.open(PROCESS_ACCESS_RIGHTS(0))?;
        unsafe {
            match cmd {
                Show => super::genie::restore(self.window(id)?),
                Minimize => ShowWindowAsync(self.window(id)?, SW_MINIMIZE)
                    .ok()
                    .map_err(|_| GONE)?,
                Close => PostMessageW(self.window(id)?, WM_CLOSE, WPARAM(0), LPARAM(0))
                    .map_err(|_| DENIED)?,
                Reveal => crate::notch::shelf::reveal(&self.path),
                Info => {
                    let usage = self.usage().unwrap_or_else(|| "Usage unavailable".into());
                    message(
                        "App information",
                        &format!(
                            "{}  ·  PID {}\n{}\n\n{}",
                            self.name(),
                            self.pid,
                            usage,
                            self.path
                        ),
                        MB_ICONINFORMATION,
                    );
                }
                Restart if self.can_restart() => {
                    let Some(_guard) = RestartGuard::acquire(self.pid) else {
                        return Ok(());
                    };
                    let question = format!(
                        "Close {} and reopen it without launch arguments?\n\nIf the app stays in the tray or asks to save, Venu won’t open a second copy.",
                        self.name()
                    );
                    if !confirm("Restart app", &question) {
                        return Ok(());
                    }
                    use std::os::windows::fs::OpenOptionsExt;
                    let _file = std::fs::OpenOptions::new()
                        .read(true)
                        .share_mode(1)
                        .open(&self.path)
                        .map_err(|_| "Cannot verify the app file. The app was left running.")?;
                    if WaitForSingleObject(h.0, 0) != WAIT_TIMEOUT {
                        return Err(GONE);
                    }
                    PostMessageW(self.window(id)?, WM_CLOSE, WPARAM(0), LPARAM(0))
                        .map_err(|_| DENIED)?;
                    if WaitForSingleObject(h.0, 6000) != WAIT_OBJECT_0 {
                        return Err("The app is still running. Venu skipped reopening it.");
                    }
                    let active = running()
                        .ok_or("Cannot check for other copies. Venu skipped reopening the app.")?;
                    if active
                        .get(&self.path.to_lowercase())
                        .is_some_and(|pids| pids.iter().any(|&pid| pid != self.pid))
                    {
                        return Err(
                            "Another copy of this app is running. Venu skipped reopening it.",
                        );
                    }
                    std::process::Command::new(&self.path)
                        .spawn()
                        .map_err(|_| "The app closed but Windows could not reopen it.")?;
                }
                _ => return Err(GONE),
            }
        }
        Ok(())
    }

    pub(super) fn run(&self, cmd: Command, id: Option<isize>) {
        let task = self.clone();
        if std::thread::Builder::new()
            .name("Venu app action".into())
            .spawn(move || {
                if let Err(e) = task.execute(cmd, id) {
                    message("Venu", e, MB_ICONWARNING);
                }
            })
            .is_err()
        {
            message("Venu", "Could not start the app action.", MB_ICONWARNING);
        }
    }
}

fn confirm(title: &str, text: &str) -> bool {
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(text),
            &HSTRING::from(title),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING | MB_SETFOREGROUND | MB_TOPMOST,
        ) == IDYES
    }
}
fn message(title: &str, text: &str, icon: MESSAGEBOX_STYLE) {
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(text),
            &HSTRING::from(title),
            MB_OK | icon | MB_SETFOREGROUND | MB_TOPMOST,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::w;
    use windows::Win32::UI::Shell::*;

    #[test]
    fn overlapping_restarts_do_not_launch_two_copies() {
        let guard = RestartGuard::acquire(10).unwrap();
        assert!(RestartGuard::acquire(10).is_none());
        assert!(RestartGuard::acquire(11).is_some());
        drop(guard);
        assert!(RestartGuard::acquire(10).is_some());
    }

    #[test]
    fn skip_self_and_shared_windows_hosts() {
        assert!(Task::capture(std::process::id()).is_none());
        assert!(shared_host(r"C:\Windows\explorer.EXE"));
        assert!(shared_host(r"C:\Windows\System32\ApplicationFrameHost.exe"));
        assert!(!shared_host(r"C:\Apps\Editor.exe"));
    }

    #[test]
    #[ignore = "temporary tray app for end_task_probe, never started directly"]
    fn tray_fixture() {
        if std::env::var_os("VENU_TEST_TRAY_OWNER").is_none() {
            return;
        }
        unsafe extern "system" fn close_to_tray(
            h: HWND,
            msg: u32,
            w: WPARAM,
            l: LPARAM,
        ) -> LRESULT {
            if msg == WM_CLOSE {
                let _ = ShowWindow(h, SW_HIDE);
                return LRESULT(0);
            }
            DefWindowProcW(h, msg, w, l)
        }
        unsafe {
            let class = w!("VenuEndTaskTest");
            let instance = windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap();
            let wc = WNDCLASSW {
                lpfnWndProc: Some(close_to_tray),
                hInstance: instance.into(),
                lpszClassName: class,
                ..Default::default()
            };
            assert_ne!(RegisterClassW(&wc), 0);
            let h = CreateWindowExW(
                WS_EX_APPWINDOW,
                class,
                class,
                WS_OVERLAPPEDWINDOW,
                -30000,
                -30000,
                160,
                80,
                None,
                None,
                instance,
                None,
            )
            .unwrap();
            let mut data = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: h,
                uID: 1,
                uFlags: NIF_ICON | NIF_TIP,
                hIcon: LoadIconW(None, IDI_APPLICATION).unwrap(),
                ..Default::default()
            };
            for (v, c) in data
                .szTip
                .iter_mut()
                .zip("Venu disposable tray test".encode_utf16())
            {
                *v = c;
            }
            assert!(Shell_NotifyIconW(NIM_ADD, &data).as_bool());
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            let timeout = std::time::Instant::now() + Duration::from_secs(15);
            while std::time::Instant::now() < timeout {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            let _ = Shell_NotifyIconW(NIM_DELETE, &data);
            let _ = DestroyWindow(h);
        }
    }

    #[test]
    #[ignore = "creates and stops only its own disposable tray fixture"]
    fn end_task_probe() {
        struct Child(std::process::Child);
        impl Drop for Child {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let mut child = Child(
            std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--ignored", "--exact", "dock::task::tests::tray_fixture"])
                .env("VENU_TEST_TRAY_OWNER", "1")
                .spawn()
                .unwrap(),
        );
        let pid = child.0.id();
        let target = Task::capture(pid).unwrap();
        let mut stale = target.clone();
        stale.started += 1;
        assert_eq!(
            stale.end(|_| panic!("stale task reached confirmation")),
            Err(GONE)
        );
        assert_eq!(target.execute(Command::Close, None), Err(GONE));
        let deadline = std::time::Instant::now() + Duration::from_secs(6);
        let window = loop {
            assert!(std::time::Instant::now() < deadline, "tray test window");
            unsafe {
                if let Ok(h) = FindWindowW(w!("VenuEndTaskTest"), None) {
                    if super::super::apps::window_pid(h, None) == Some(pid) {
                        break h;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        let id = window.0 as isize;
        assert_eq!(Task::for_window(id, &target.path).as_ref(), Some(&target));
        assert_eq!(Task::for_window(id, "unrelated.exe"), None);
        let usage = target.usage().expect("live process sample");
        assert!(usage.contains("CPU") && usage.contains("RAM"));
        target.execute(Command::Close, Some(id)).unwrap();
        for _ in 0..100 {
            if !unsafe { IsWindowVisible(window) }.as_bool() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!unsafe { IsWindowVisible(window) }.as_bool());
        assert!(child.0.try_wait().unwrap().is_none());
        let from_tray = unsafe { super::super::center::test_owner(&target.path, pid) };
        assert_eq!(from_tray.as_ref(), Some(&target));
        let target = from_tray.unwrap();
        target
            .end(|q| {
                assert!(q.contains(target.name()) && q.contains("unsaved"));
                false
            })
            .unwrap();
        assert!(child.0.try_wait().unwrap().is_none());
        target.end(|_| true).unwrap();
        assert_eq!(child.0.wait().unwrap().code(), Some(1));
        assert!(!unsafe { IsWindow(window) }.as_bool());
        assert!(target
            .end(|_| panic!("ended task reached confirmation"))
            .is_err());
    }
}
