//! Explorer keeps ownership. Only invoke live UI Automation buttons. Windows'
//! saved tray pictures are presentation data, never commands or launch paths.
use crate::notch::shelf::Icon;
use std::collections::HashSet;
use windows::{
    core::{w, HSTRING, PWSTR},
    Win32::{
        Foundation::*,
        System::{Com::*, Diagnostics::ToolHelp::*, Registry::*, Threading::*},
        UI::{Accessibility::*, WindowsAndMessaging::*},
    },
};
pub struct Entry {
    pub name: String,
    pub icon: Option<Icon>,
    pub button: Option<usize>,
    pub venu: bool,
    pub window: Option<(isize, String)>,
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

unsafe fn running() -> HashSet<String> {
    let mut paths = HashSet::new();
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
                paths.insert(String::from_utf16_lossy(&buf[..n as usize]).to_lowercase());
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
        if !paths.remove(&path.to_lowercase()) {
            continue;
        }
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

pub unsafe fn read() -> (Vec<Entry>, Vec<IUIAutomationInvokePattern>) {
    let mut entries = saved();
    let mut buttons = vec![];
    for (name, button) in live(false) {
        if name == "Venu - Dynamic Notch for Windows" && entries.iter().any(|e| e.venu) {
            continue;
        }
        let index = buttons.len();
        buttons.push(button);
        if let Some(entry) = entries
            .iter_mut()
            .find(|e| e.button.is_none() && name.eq_ignore_ascii_case(&e.name))
        {
            entry.button = Some(index);
        } else {
            entries.push(Entry {
                window: None,
                venu: name == "Venu - Dynamic Notch for Windows",
                name,
                icon: None,
                button: Some(index),
            });
        }
    }
    (entries, buttons)
}

// For an app whose button is hidden, let Explorer open its own tray. Only
// invoke a single unambiguous button. Otherwise leave the native tray open.
pub unsafe fn reveal(name: &str) {
    if super::super::status::invoke().is_err() {
        super::Control::Tray.open();
    } else {
        for _ in 0..6 {
            std::thread::sleep(std::time::Duration::from_millis(55));
            let buttons = live(true);
            if buttons.is_empty() {
                continue;
            }
            let mut matches = buttons
                .iter()
                .filter(|(label, _)| label.eq_ignore_ascii_case(name));
            if let (Some((_, b)), None) = (matches.next(), matches.next()) {
                let _ = b.Invoke();
            }
            break;
        }
    }
}

unsafe fn live(overflow_only: bool) -> Vec<(String, IUIAutomationInvokePattern)> {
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
        if pid != explorer || (overflow_only && !IsWindowVisible(h).as_bool()) {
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
            if kind != "SystemTray.NotifyIconView"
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
            buttons.push((name.to_owned(), button));
        }
    }
    buttons
}
