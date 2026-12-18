//! Shell lookups stay off the animation thread.
use crate::notch::shelf::{self, Icon};
use std::{
    collections::HashMap,
    sync::{
        mpsc::{self, Receiver, Sender},
        Arc,
    },
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED},
        System::{Com::*, Threading::*},
        UI::{
            Shell::{IShellLinkW, ShellLink},
            WindowsAndMessaging::*,
        },
    },
};

#[derive(Clone)]
pub struct Item {
    pub path: String,
    pub name: String,
    pub icon: Option<Arc<Icon>>,
    pub pin: Option<usize>,
    pub windows: Vec<isize>,
}
impl Item {
    pub fn divider(&self) -> bool {
        self.path.is_empty()
    }
    pub fn same(&self, b: &Self) -> bool {
        self.pin == b.pin && self.path == b.path && self.windows == b.windows
    }
}

pub type Pins = Vec<Option<String>>;
pub struct Worker {
    pub request: Sender<Pins>,
    pub result: Receiver<(Pins, Vec<Item>)>,
}
impl Worker {
    pub fn new() -> Self {
        let (request, inbox) = mpsc::channel::<Pins>();
        let (out, result) = mpsc::channel();
        std::thread::spawn(move || unsafe {
            let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let mut icons = HashMap::new();
            let mut order: Vec<String> = vec![];
            let mut links = HashMap::new();
            while let Ok(pins) = inbox.recv() {
                let mut apps = Vec::<(String, isize)>::new();
                let _ = EnumWindows(Some(enumerate), LPARAM(&mut apps as *mut _ as isize));
                order.retain(|key| apps.iter().any(|(p, _)| p.eq_ignore_ascii_case(key)));
                for (path, _) in &apps {
                    if !order.iter().any(|p| p.eq_ignore_ascii_case(path)) {
                        order.push(path.clone());
                    }
                }
                let mut items = Vec::new();
                let mut claimed = Vec::new();
                let mut add = |path: &str, pin: Option<usize>, items: &mut Vec<Item>| {
                    let mut windows = Vec::new();
                    let icon = if !path.is_empty() {
                        let target = links
                            .entry(path.to_owned())
                            .or_insert_with(|| resolve(path).unwrap_or_else(|| path.to_owned()));
                        if !claimed.contains(&target.to_lowercase()) {
                            for (p, h) in &apps {
                                if p.eq_ignore_ascii_case(target) {
                                    windows.push(*h);
                                }
                            }
                            windows.sort_unstable();
                            claimed.push(target.to_lowercase());
                        } else if pin.is_none() {
                            return;
                        }
                        icons
                            .entry(path.to_owned())
                            .or_insert_with(|| shelf::icon_for(path, 96).map(Arc::new))
                            .clone()
                    } else {
                        None
                    };
                    items.push(Item {
                        path: path.into(),
                        name: shelf::display_name(path),
                        icon,
                        pin,
                        windows,
                    });
                };
                for (i, p) in pins.iter().enumerate() {
                    add(p.as_deref().unwrap_or(""), Some(i), &mut items);
                }
                let mut running = vec![];
                for p in &order {
                    add(p, None, &mut running);
                }
                if !running.is_empty() && items.last().is_some_and(|v| !v.divider()) {
                    add("", None, &mut items);
                }
                items.extend(running);
                icons.retain(|p, _| items.iter().any(|it| it.path == *p));
                links.retain(|p, _| icons.contains_key(p));
                if out.send((pins, items)).is_err() {
                    break;
                }
            }
            if com.is_ok() {
                CoUninitialize();
            }
        });
        Self { request, result }
    }
}

unsafe fn resolve(path: &str) -> Option<String> {
    if !path.to_ascii_lowercase().ends_with(".lnk") {
        return None;
    }
    let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
    let file: IPersistFile = link.cast().ok()?;
    file.Load(&HSTRING::from(path), STGM_READ).ok()?;
    let mut buf = [0; 2048];
    link.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
    let n = buf.iter().position(|v| *v == 0)?;
    (n > 0).then(|| String::from_utf16_lossy(&buf[..n]))
}

unsafe extern "system" fn enumerate(h: HWND, data: LPARAM) -> BOOL {
    if let Some(path) = app_path(h) {
        let apps = &mut *(data.0 as *mut Vec<(String, isize)>);
        apps.push((path, h.0 as isize));
    }
    BOOL(1)
}

pub unsafe fn app_path(h: HWND) -> Option<String> {
    let mut pid = 0;
    GetWindowThreadProcessId(h, Some(&mut pid));
    if pid == std::process::id() || pid == 0 {
        return None;
    }
    if !IsWindowVisible(h).as_bool() || GetWindowTextLengthW(h) == 0 {
        return None;
    }
    let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
    if ex & WS_EX_TOOLWINDOW.0 != 0
        || (ex & WS_EX_APPWINDOW.0 == 0 && GetWindow(h, GW_OWNER).is_ok())
    {
        return None;
    }
    let mut hidden = 0u32;
    let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&mut hidden as *mut u32).cast(), 4);
    if hidden != 0 {
        return None;
    }
    let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
    let mut buf = [0; 2048];
    let mut n = buf.len() as u32;
    let ok =
        QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n);
    let _ = CloseHandle(process);
    ok.ok()?;
    let path = String::from_utf16_lossy(&buf[..n as usize]);
    let mut class = [0; 64];
    let len = GetClassNameW(h, &mut class).max(0) as usize;
    if matches!(
        String::from_utf16_lossy(&class[..len]).as_str(),
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Windows.UI.Core.CoreWindow"
            | "Shell_SecondaryTrayWnd"
    ) {
        return None;
    }
    Some(path)
}
