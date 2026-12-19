//! Explorer keeps ownership. Only invoke live UI Automation buttons. Windows'
//! saved tray pictures are presentation data, never commands or launch paths.
use crate::notch::shelf::Icon;
use std::collections::HashMap;
use windows::{
    core::{w, Interface, GUID, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        System::{Com::*, Diagnostics::ToolHelp::*, Registry::*, Threading::*},
        UI::{
            Accessibility::*,
            Shell::{Shell_NotifyIconGetRect, NOTIFYICONIDENTIFIER},
            WindowsAndMessaging::*,
        },
    },
};
pub struct Entry {
    pub name: String,
    pub identity: Identity,
    pub icon: Option<Icon>,
    pub button: Option<usize>,
    pub venu: bool,
    pub window: Option<(isize, String)>,
}

#[derive(Clone, Default)]
pub struct Identity {
    tooltip: Option<String>,
    guid: Option<GUID>,
    legacy: Option<(u32, Vec<u32>)>,
}

impl Identity {
    unsafe fn read(root: HKEY, key: &HSTRING, processes: Vec<u32>) -> Self {
        let string = |field: PCWSTR| {
            let mut data = [0u16; 256];
            let mut size = std::mem::size_of_val(&data) as u32;
            RegGetValueW(
                root,
                key,
                field,
                RRF_RT_REG_SZ,
                None,
                Some(data.as_mut_ptr().cast()),
                Some(&mut size),
            )
            .ok()
            .ok()?;
            let value = String::from_utf16_lossy(&data[..(size as usize / 2).saturating_sub(1)]);
            let first = value.lines().next()?.trim();
            (!first.is_empty()).then(|| first.to_owned())
        };
        let mut uid = 0u32;
        let legacy = RegGetValueW(
            root,
            key,
            w!("UID"),
            RRF_RT_REG_DWORD,
            None,
            Some(std::ptr::addr_of_mut!(uid).cast()),
            Some(&mut 4),
        )
        .ok()
        .ok()
        .map(|_| (uid, processes));
        Self {
            tooltip: string(w!("InitialTooltip")),
            guid: string(w!("IconGuid")).and_then(|s| CLSIDFromString(&HSTRING::from(s)).ok()),
            legacy,
        }
    }

    unsafe fn icon_rect(&self) -> Option<RECT> {
        let mut id = NOTIFYICONIDENTIFIER {
            cbSize: std::mem::size_of::<NOTIFYICONIDENTIFIER>() as u32,
            guidItem: self.guid.unwrap_or_default(),
            ..Default::default()
        };
        let bounds = |id: &NOTIFYICONIDENTIFIER| {
            Shell_NotifyIconGetRect(id)
                .ok()
                .filter(|r| r.left < r.right && r.top < r.bottom)
        };
        if self.guid.is_some() {
            return bounds(&id);
        }
        // Older apps register a window and a per-window ID instead of a GUID.
        // Only ask Explorer about windows of the matching running executable.
        let (uid, processes) = self.legacy.as_ref()?;
        id.uID = *uid;
        let mut owners = Vec::<HWND>::new();
        unsafe extern "system" fn collect(h: HWND, data: LPARAM) -> BOOL {
            (*(data.0 as *mut Vec<HWND>)).push(h);
            BOOL(1)
        }
        EnumWindows(
            Some(collect),
            LPARAM(std::ptr::addr_of_mut!(owners) as isize),
        )
        .ok()?;
        unique(owners.into_iter().filter_map(|h| {
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if !processes.contains(&pid) {
                return None;
            }
            id.hWnd = h;
            bounds(&id)
        }))
    }
}

impl Entry {
    pub unsafe fn show_window(&self) {
        let Some((id, path)) = &self.window else {
            return;
        };
        let hwnd = HWND(*id as _);
        if super::super::apps::app_path(hwnd)
            .is_some_and(|(current, _)| current.eq_ignore_ascii_case(path))
        {
            super::super::genie::restore(hwnd);
        }
    }
}

unsafe fn running() -> HashMap<String, Vec<u32>> {
    let mut paths = HashMap::<String, Vec<u32>>::new();
    let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
        return paths;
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
    paths
}

unsafe fn snapshot(root: HKEY, key: &HSTRING) -> Option<Icon> {
    let mut data = vec![0u8; 128 * 1024];
    let mut n = data.len() as u32;
    RegGetValueW(
        root,
        key,
        w!("IconSnapshot"),
        RRF_RT_REG_BINARY,
        None,
        Some(data.as_mut_ptr().cast()),
        Some(&mut n),
    )
    .ok()
    .ok()?;
    let reader = image::ImageReader::with_format(
        std::io::Cursor::new(&data[..n as usize]),
        image::ImageFormat::Png,
    );
    let (width, height) = reader.into_dimensions().ok()?;
    if !(1..=256).contains(&width) || !(1..=256).contains(&height) {
        return None;
    }
    let mut bgra =
        image::load_from_memory_with_format(&data[..n as usize], image::ImageFormat::Png)
            .ok()?
            .to_rgba8()
            .into_raw();
    for px in bgra.chunks_exact_mut(4) {
        px.swap(0, 2);
        let alpha = px[3] as u16;
        for c in &mut px[..3] {
            *c = (*c as u16 * alpha / 255) as u8;
        }
    }
    Some(Icon {
        width,
        height,
        bgra,
    })
}

// Explorer often replaces Program Files / AppData with a known-folder ID.
unsafe fn expand_folder(path: String) -> String {
    use windows::Win32::UI::Shell::{SHGetKnownFolderPath, KF_FLAG_DONT_VERIFY};
    if let Some((key, rest)) = path
        .split_once('\\')
        .filter(|(k, _)| k.starts_with('{') && k.ends_with('}'))
    {
        if let Ok(id) = CLSIDFromString(&HSTRING::from(key)) {
            if let Ok(dir) = SHGetKnownFolderPath(&id, KF_FLAG_DONT_VERIFY, None) {
                let result = dir.to_string();
                CoTaskMemFree(Some(dir.0.cast()));
                if let Ok(base) = result {
                    return format!(r"{base}\{rest}");
                }
            }
        }
    }
    path
}
unsafe fn saved() -> Vec<Entry> {
    let mut root = HKEY::default();
    if RegOpenKeyExW(
        HKEY_CURRENT_USER,
        w!("Control Panel\\NotifyIconSettings"),
        0,
        KEY_READ,
        &mut root,
    )
    .is_err()
    {
        return vec![];
    }
    let mut paths = running();
    let windows = super::super::apps::running_windows();
    let own = std::env::current_exe().ok();
    let mut entries = vec![];
    for i in 0..1024 {
        let mut buf = [0u16; 256];
        let mut n = buf.len() as u32;
        if RegEnumKeyExW(
            root,
            i,
            PWSTR(buf.as_mut_ptr()),
            &mut n,
            None,
            PWSTR::null(),
            None,
            None,
        )
        .is_err()
        {
            break;
        }
        let Ok(key) = HSTRING::from_wide(&buf[..n as usize]) else {
            continue;
        };
        let mut path = [0u16; 1024];
        let mut len = std::mem::size_of_val(&path) as u32;
        if RegGetValueW(
            root,
            &key,
            w!("ExecutablePath"),
            RRF_RT_REG_SZ,
            None,
            Some(path.as_mut_ptr().cast()),
            Some(&mut len),
        )
        .is_err()
        {
            continue;
        }
        let path = String::from_utf16_lossy(&path[..(len as usize / 2).saturating_sub(1)]);
        let path = expand_folder(path);
        let Some(processes) = paths.remove(&path.to_lowercase()) else {
            continue;
        };
        let Some(name) = std::path::Path::new(&path)
            .file_stem()
            .and_then(|s| s.to_str())
        else {
            continue;
        };
        if matches!(
            name.to_lowercase().as_str(),
            "explorer" | "shellexperiencehost"
        ) {
            continue;
        }
        entries.push(Entry {
            name: name.into(),
            identity: Identity::read(root, &key, processes),
            window: windows
                .iter()
                .find(|(p, _, _)| path.eq_ignore_ascii_case(p))
                .map(|(p, id, _)| (*id, p.clone())),
            venu: own
                .as_ref()
                .is_some_and(|exe| path.eq_ignore_ascii_case(&exe.to_string_lossy())),
            icon: snapshot(root, &key),
            button: None,
        });
    }
    let _ = RegCloseKey(root);
    entries.sort_by_key(|entry| entry.name.to_lowercase());
    entries
}

pub struct Button {
    element: IUIAutomationElement,
    pub invoke: IUIAutomationInvokePattern,
}
impl Button {
    unsafe fn menu(&self, expected: &str) -> bool {
        // Explorer can recycle a button while the glass menu is open.
        let Ok(name) = self.element.CurrentName() else {
            return false;
        };
        if name
            .to_string()
            .lines()
            .next()
            .is_none_or(|s| s.trim() != expected)
        {
            return false;
        }
        self.element
            .cast::<IUIAutomationElement3>()
            .and_then(|e| e.ShowContextMenu())
            .is_ok()
    }
}

pub unsafe fn read() -> (Vec<Entry>, Vec<(String, Button)>) {
    let mut entries = saved();
    let buttons = live(false);
    for (index, (name, _)) in buttons.iter().enumerate() {
        if name == "Venu - Dynamic Notch for Windows" && entries.iter().any(|e| e.venu) {
            continue;
        }
        // Do not bind a saved picture to the first of several identically
        // labelled buttons. Keep the live controls separate in that case.
        let single = unique(buttons.iter().filter(|(n, _)| n.eq_ignore_ascii_case(name))).is_some();
        if let Some(entry) =
            unique(entries.iter_mut().filter(|e| {
                single && e.button.is_none() && matches_label(name, &e.name, &e.identity)
            }))
        {
            entry.button = Some(index);
        } else {
            entries.push(Entry {
                identity: Identity::default(),
                window: None,
                venu: name == "Venu - Dynamic Notch for Windows",
                name: name.clone(),
                icon: None,
                button: Some(index),
            });
        }
    }
    (entries, buttons)
}

fn unique<T>(mut matches: impl Iterator<Item = T>) -> Option<T> {
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}

fn matches_label(label: &str, name: &str, identity: &Identity) -> bool {
    !label.is_empty()
        && (label.eq_ignore_ascii_case(name)
            || identity
                .tooltip
                .as_deref()
                .is_some_and(|tip| tip.eq_ignore_ascii_case(label)))
}

unsafe fn find_button<'a>(
    buttons: &'a [(String, Button)],
    name: &str,
    identity: &Identity,
) -> Option<&'a (String, Button)> {
    // Use the OS-reported icon location only to identify the live button.
    // Never move the pointer or send a click at screen coordinates.
    if let Some(r) = identity.icon_rect() {
        let x = r.left + (r.right - r.left) / 2;
        let y = r.top + (r.bottom - r.top) / 2;
        if let Some(button) = unique(buttons.iter().filter(|(_, b)| {
            b.element
                .CurrentBoundingRectangle()
                .is_ok_and(|v| x >= v.left && x < v.right && y >= v.top && y < v.bottom)
        })) {
            return Some(button);
        }
    }
    unique(
        buttons
            .iter()
            .filter(|(label, _)| matches_label(label, name, identity)),
    )
}

unsafe fn overflow_visible() -> bool {
    [
        w!("TopLevelWindowForOverflowXamlIsland"),
        w!("NotifyIconOverflowWindow"),
    ]
    .into_iter()
    .any(|class| FindWindowW(class, None).is_ok_and(|h| IsWindowVisible(h).as_bool()))
}

pub unsafe fn app_menu(button: Option<&(String, Button)>, name: &str, identity: &Identity) {
    if let Some((label, button)) = button {
        if button.menu(label) {
            return;
        }
    }
    reveal(name, Some(identity));
}

// If Explorer doesn't expose a unique match or the app declines the menu,
// keep the Windows tray open for manual selection. Never fall back to Open.
pub unsafe fn reveal(name: &str, menu: Option<&Identity>) {
    if !overflow_visible() && super::super::status::invoke().is_err() {
        super::Control::Tray.open();
        return;
    }
    for _ in 0..6 {
        std::thread::sleep(std::time::Duration::from_millis(55));
        let buttons = live(true);
        if buttons.is_empty() {
            continue;
        }
        if let Some(identity) = menu {
            if let Some((label, button)) = find_button(&buttons, name, identity) {
                button.menu(label);
                return;
            }
        } else if let Some((_, button)) = unique(
            buttons
                .iter()
                .filter(|(label, _)| label.eq_ignore_ascii_case(name)),
        ) {
            let _ = button.invoke.Invoke();
        }
        // Leave the populated tray alone if we cannot identify its owner.
        break;
    }
}

unsafe fn live(overflow_only: bool) -> Vec<(String, Button)> {
    let mut buttons = vec![];
    let Ok(shell) = FindWindowW(w!("Shell_TrayWnd"), None) else {
        return buttons;
    };
    let mut explorer = 0;
    GetWindowThreadProcessId(shell, Some(&mut explorer));
    if explorer == 0 {
        return buttons;
    }
    let Ok(uia): windows::core::Result<IUIAutomation> =
        CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
    else {
        return buttons;
    };
    for (index, class) in [
        w!("TopLevelWindowForOverflowXamlIsland"),
        w!("NotifyIconOverflowWindow"),
        w!("Shell_TrayWnd"),
    ]
    .into_iter()
    .enumerate()
    {
        if index == 2 && overflow_only {
            break;
        }
        let Ok(h) = FindWindowW(class, None) else {
            continue;
        };
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid != explorer || (index < 2 && !IsWindowVisible(h).as_bool()) {
            continue;
        }
        let Ok(root) = uia.ElementFromHandle(h) else {
            continue;
        };
        let Ok(filter) = uia.CreateTrueCondition() else {
            continue;
        };
        let Ok(items) = root.FindAll(TreeScope_Descendants, &filter) else {
            continue;
        };
        for i in 0..items.Length().unwrap_or(0).min(256) {
            let Ok(item) = items.GetElement(i) else {
                continue;
            };
            let kind = item.CurrentClassName().unwrap_or_default().to_string();
            let notify_button = kind == "SystemTray.NormalButton"
                && item
                    .CurrentAutomationId()
                    .is_ok_and(|id| id == "NotifyItemIcon");
            if kind != "SystemTray.NotifyIconView"
                && !notify_button
                && !(index < 2 && item.CurrentControlType() == Ok(UIA_ButtonControlTypeId))
            {
                continue;
            }
            let Ok(button) =
                item.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
            else {
                continue;
            };
            let label = item.CurrentName().unwrap_or_default().to_string();
            let name = label.lines().next().unwrap_or("").trim();
            if name.is_empty() {
                continue;
            }
            buttons.push((
                name.to_owned(),
                Button {
                    element: item,
                    invoke: button,
                },
            ));
        }
    }
    buttons
}

#[test]
fn menu_matching_requires_one_exact_label() {
    let identity = Identity {
        tooltip: Some("Venu test application".into()),
        ..Identity::default()
    };
    let resolve = |labels: &[&str]| {
        unique(
            labels
                .iter()
                .enumerate()
                .filter(|(_, label)| matches_label(label, "venu-test", &identity))
                .map(|(i, _)| i),
        )
    };
    assert_eq!(resolve(&["Venu", "VENU-TEST"]), Some(1));
    assert_eq!(resolve(&["Venu test application"]), Some(0));
    assert_eq!(resolve(&["Venu test", "Venu-test beta"]), None);
    assert_eq!(resolve(&["venu-test", "Venu test application"]), None);
    assert_eq!(resolve(&["venu-test", "VENU-TEST"]), None);
}

#[test]
#[ignore = "creates a temporary tray icon and checks its own Windows right-click callback"]
fn native_menu_probe() {
    use std::{
        sync::atomic::{AtomicU32, Ordering},
        time::{Duration, Instant},
    };
    use windows::Win32::UI::Shell::*;
    static RECEIVED: AtomicU32 = AtomicU32::new(0);
    static RIGHT_CLICKS: AtomicU32 = AtomicU32::new(0);
    const MSG_ID: u32 = WM_APP + 45;
    unsafe extern "system" fn callback(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if msg == MSG_ID && matches!(l.0 as u32, WM_RBUTTONUP | WM_CONTEXTMENU | WM_LBUTTONUP) {
            RECEIVED.store(l.0 as u32, Ordering::Release);
            if l.0 as u32 == WM_RBUTTONUP {
                RIGHT_CLICKS.fetch_add(1, Ordering::AcqRel);
            }
        }
        DefWindowProcW(h, msg, w, l)
    }
    unsafe {
        let class = w!("VenuTrayProbe");
        let instance = windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap();
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(callback),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        });
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class,
            class,
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            instance,
            None,
        )
        .unwrap();
        let name = format!("Venu test icon {}", std::process::id());
        let mut data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: h,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: MSG_ID,
            hIcon: LoadIconW(None, IDI_APPLICATION).unwrap(),
            ..Default::default()
        };
        for (out, c) in data.szTip.iter_mut().zip(name.encode_utf16()) {
            *out = c;
        }
        assert!(Shell_NotifyIconW(NIM_ADD, &data).as_bool());
        let already_open = overflow_visible();
        let worker = std::thread::spawn(move || {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
            std::thread::sleep(Duration::from_millis(200));
            app_menu(
                None,
                "test-host",
                &Identity {
                    tooltip: Some(name.clone()),
                    ..Identity::default()
                },
            );
            let hidden = live(true);
            let direct = unique(hidden.iter().filter(|(label, _)| label == &name)).unwrap();
            assert!(!direct.1.menu("different-icon"));
            app_menu(Some(direct), &name, &Identity::default());
            let entries = saved();
            let matched = entries
                .iter()
                .filter(|e| find_button(&hidden, &e.name, &e.identity).is_some())
                .count();
            eprintln!(
                "{} of {} saved icons matched live tray buttons",
                matched,
                entries.len()
            );
            drop(hidden);
            CoUninitialize();
        });
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(4) {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
            if worker.is_finished() && RIGHT_CLICKS.load(Ordering::Acquire) >= 2 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = Shell_NotifyIconW(NIM_DELETE, &data);
        let _ = DestroyWindow(h);
        if !already_open && overflow_visible() {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
            let _ = super::super::status::invoke();
            CoUninitialize();
        }
        worker.join().unwrap();
        assert_eq!(RIGHT_CLICKS.load(Ordering::Acquire), 2);
        assert!(
            matches!(
                RECEIVED.load(Ordering::Acquire),
                WM_RBUTTONUP | WM_CONTEXTMENU
            ),
            "expected right click, received {}",
            RECEIVED.load(Ordering::Acquire)
        );
    }
}
