//! Explorer keeps ownership. Resolve native tasks separately from live tray buttons. Windows'
//! saved tray pictures are presentation data, never commands or launch paths.
use super::super::task::Task;
use crate::notch::shelf::Icon;
use windows::{
    core::{w, Interface, GUID, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        System::{Com::*, Registry::*},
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
    pub window: Option<isize>,
    pub task: Option<Task>,
    pub can_invoke: bool,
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

    unsafe fn registration(&self) -> Option<(Option<u32>, RECT)> {
        let mut id = NOTIFYICONIDENTIFIER {
            cbSize: std::mem::size_of::<NOTIFYICONIDENTIFIER>() as u32,
            guidItem: self.guid.unwrap_or_default(),
            ..Default::default()
        };
        let bounds = |id: &NOTIFYICONIDENTIFIER| Shell_NotifyIconGetRect(id).ok();
        if self.guid.is_some() {
            return bounds(&id).map(|r| (None, r));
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
            bounds(&id).map(|r| (Some(pid), r))
        }))
    }
}

// An icon can belong to a helper, not its parent. Prefer the exact owner.
// Without a verified callback window use a unique visible window owner or
// a live GUID registration with one candidate. A saved image alone is stale.
fn owner(registered: Option<Option<u32>>, pids: &[u32], windows: &[(u32, isize)]) -> Option<u32> {
    if let Some(Some(pid)) = registered {
        return pids.contains(&pid).then_some(pid);
    }
    if let Some(&(pid, _)) = windows.first() {
        return windows.iter().all(|&(p, _)| p == pid).then_some(pid);
    }
    registered.and_then(|_| unique(pids.iter().copied()))
}

#[cfg(test)]
pub(in crate::dock) unsafe fn test_owner(path: &str, pid: u32) -> Option<Task> {
    let identity = Identity {
        legacy: Some((1, vec![pid])),
        ..Default::default()
    };
    resolve(path, &[pid], &identity, &[]).0
}
unsafe fn resolve(
    path: &str,
    pids: &[u32],
    identity: &Identity,
    windows: &[(String, isize, Option<String>)],
) -> (Option<Task>, Option<isize>) {
    let visible: Vec<_> = windows
        .iter()
        .filter(|(p, _, _)| p.eq_ignore_ascii_case(path))
        .filter_map(|(_, id, _)| {
            let pid = super::super::apps::window_pid(HWND(*id as _), None)?;
            pids.contains(&pid).then_some((pid, *id))
        })
        .collect();
    let Some(pid) = owner(identity.registration().map(|r| r.0), pids, &visible) else {
        return (None, None);
    };
    let window = visible.iter().find(|(p, _)| *p == pid).map(|(_, id)| *id);
    match Task::capture(pid).filter(|t| t.matches_path(path)) {
        Some(t) => (Some(t), window),
        None => (None, None),
    }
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
    let mut paths = super::super::task::running().unwrap_or_default();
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
        let identity = Identity::read(root, &key, processes.clone());
        let (task, window) = resolve(&path, &processes, &identity, &windows);
        entries.push(Entry {
            name: name.into(),
            identity,
            task,
            window,
            can_invoke: false,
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
    invoke: Option<IUIAutomationInvokePattern>,
}
impl Button {
    unsafe fn matches(&self, expected: &str) -> bool {
        // Explorer can recycle a button while the glass menu is open.
        let Ok(name) = self.element.CurrentName() else {
            return false;
        };
        name.to_string()
            .lines()
            .next()
            .is_some_and(|s| s.trim() == expected)
    }
    unsafe fn menu(&self, expected: &str) -> bool {
        if !self.matches(expected) {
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
            entry.can_invoke = buttons[index].1.invoke.is_some();
        } else {
            entries.push(Entry {
                identity: Identity::default(),
                window: None,
                task: None,
                can_invoke: buttons[index].1.invoke.is_some(),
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
    if let Some((_, r)) = identity
        .registration()
        .filter(|(_, r)| r.left < r.right && r.top < r.bottom)
    {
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

// The explicit Windows tray command is the only route that may expand it.
pub unsafe fn windows_menu(name: &str, identity: &Identity) -> bool {
    if !overflow_visible() && super::super::status::invoke().is_err() {
        return false;
    }
    for _ in 0..10 {
        std::thread::sleep(std::time::Duration::from_millis(45));
        if !overflow_visible() {
            continue;
        }
        if let Some((label, b)) = find_button(&live(true), name, identity) {
            return b.menu(label);
        }
    }
    false
}

unsafe fn overflow_visible() -> bool {
    [
        w!("TopLevelWindowForOverflowXamlIsland"),
        w!("NotifyIconOverflowWindow"),
    ]
    .into_iter()
    .any(|class| FindWindowW(class, None).is_ok_and(|h| IsWindowVisible(h).as_bool()))
}

// Retry with a fresh verified match if Explorer recycled the button.
// Never open the Windows overflow in response to an app action.
pub unsafe fn action(
    button: Option<&(String, Button)>,
    name: &str,
    identity: &Identity,
    menu: bool,
) -> bool {
    let run = |(label, b): &(String, Button)| {
        if menu {
            b.menu(label)
        } else {
            b.matches(label) && b.invoke.as_ref().is_some_and(|v| v.Invoke().is_ok())
        }
    };
    if button.is_some_and(run) {
        return true;
    }
    let fresh = live(false);
    find_button(&fresh, name, identity).is_some_and(run)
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
        if pid != explorer {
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
            // Right-click may work even without support for left-click.
            let button = item
                .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                .ok();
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
fn verify_icon_owners_and_reject_stale_or_ambiguous_entries() {
    let apps = &[14, 15];
    assert_eq!(owner(Some(Some(15)), apps, &[(14, 101)]), Some(15));
    assert_eq!(owner(Some(Some(99)), apps, &[]), None);
    assert_eq!(owner(None, &[14], &[]), None);
    assert_eq!(owner(Some(None), apps, &[]), None);
    assert_eq!(owner(Some(None), &[14], &[]), Some(14));
    assert_eq!(owner(None, apps, &[(15, 101), (14, 102)]), None);
    assert_eq!(owner(None, apps, &[(15, 101), (15, 102)]), Some(15));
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
            let identity = Identity {
                tooltip: Some(name.clone()),
                ..Default::default()
            };
            let was_visible = overflow_visible();
            let direct = action(None, "test-host", &identity, true);
            assert_eq!(overflow_visible(), was_visible);
            assert!(windows_menu("test-host", &identity));
            let mut hidden = vec![];
            for _ in 0..12 {
                std::thread::sleep(Duration::from_millis(50));
                hidden = live(true);
                if hidden.iter().any(|(label, _)| label == &name) {
                    break;
                }
            }
            let button = unique(hidden.iter().filter(|(label, _)| label == &name)).unwrap();
            assert!(!button.1.menu("different-icon"));
            if !direct {
                assert!(action(Some(button), &name, &Identity::default(), true));
            }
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
