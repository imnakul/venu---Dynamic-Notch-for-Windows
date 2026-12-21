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
    pub target: String,
    pub name: String,
    pub icon: Option<Arc<Icon>>,
    pub system: bool,
    pub pin: Option<usize>,
    pub windows: Vec<isize>,
}
const START: &str = "venu:start";
impl Item {
    pub fn start() -> Self {
        Self {
            path: START.into(),
            target: START.into(),
            name: "Start".into(),
            icon: None,
            pin: None,
            system: false,
            windows: vec![],
        }
    }
    pub fn is_start(&self) -> bool {
        self.path == START
    }
    pub fn divider(&self) -> bool {
        self.path.is_empty()
    }
    pub fn same(&self, b: &Self) -> bool {
        self.system == b.system
            && self.pin == b.pin
            && self.path == b.path
            && self.target == b.target
            && self.windows == b.windows
    }
}

pub type Pins = Vec<Option<String>>;
pub struct Worker {
    pub request: Sender<(Pins, bool)>,
    pub result: Receiver<(Pins, Vec<Item>, super::status::Indicators)>,
}
impl Worker {
    pub fn new() -> Self {
        let (request, inbox) = mpsc::channel::<(Pins, bool)>();
        let (out, result) = mpsc::channel();
        std::thread::spawn(move || unsafe {
            let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let mut cache = Roster::default();
            let mut mirror = super::pins::Mirror::default();
            while let Ok((pins, show_tray)) = inbox.recv() {
                let apps = running_windows();
                let mut items = cache.merge(&pins, mirror.refresh(), &apps);
                items.insert(0, Item::start());
                let icons = if show_tray {
                    super::status::Indicators::read()
                } else {
                    Default::default()
                };
                if out.send((pins, items, icons)).is_err() {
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

#[derive(Default)]
struct Roster {
    order: Vec<String>,
    links: HashMap<String, String>,
    icons: HashMap<String, Option<Arc<Icon>>>,
    names: HashMap<String, String>,
}
impl Roster {
    unsafe fn merge(
        &mut self,
        pins: &Pins,
        mirrored: &[String],
        apps: &[(String, isize, Option<String>)],
    ) -> Vec<Item> {
        let Self {
            order,
            links,
            icons,
            names,
        } = self;
        order.retain(|key| apps.iter().any(|(p, _, _)| p.eq_ignore_ascii_case(key)));
        for (path, _, _) in apps {
            if !order.iter().any(|p| p.eq_ignore_ascii_case(path)) {
                order.push(path.clone());
            }
        }
        let mut items = Vec::new();
        let mut claimed = Vec::new();
        let mut add = |path: &str, pin: Option<usize>, system: bool, items: &mut Vec<Item>| {
            let mut windows = Vec::new();
            let icon = if !path.is_empty() {
                let target = links
                    .entry(path.to_owned())
                    .or_insert_with(|| resolve(path).unwrap_or_else(|| path.to_owned()))
                    .clone();
                if !claimed.contains(&target.to_lowercase()) {
                    for (p, h, appid) in apps {
                        if p.eq_ignore_ascii_case(&target)
                            || appid
                                .as_ref()
                                .is_some_and(|id| id.eq_ignore_ascii_case(&target))
                        {
                            if !p.eq_ignore_ascii_case(&target) {
                                claimed.push(p.to_lowercase());
                            } else if let Some(id) = appid {
                                claimed.push(id.to_lowercase());
                            }
                            windows.push(*h);
                        }
                    }
                    windows.sort_unstable();
                    claimed.push(target.to_lowercase());
                } else if pin.is_none() {
                    // Two taskbar shortcuts can launch different profiles of the same browser.
                    let another_profile = system
                        && path.to_ascii_lowercase().ends_with(".lnk")
                        && items.iter().any(|other| {
                            other.system
                                && !other.path.eq_ignore_ascii_case(path)
                                && links
                                    .get(&other.path)
                                    .is_some_and(|exe| exe.eq_ignore_ascii_case(&target))
                        });
                    if !another_profile {
                        return;
                    }
                }
                icons
                    .entry(path.to_owned())
                    .or_insert_with(|| {
                        shelf::icon_for(path, 96)
                            .filter(|icon| icon.bgra.chunks_exact(4).any(|px| px[3] != 0))
                            .or_else(|| {
                                apps.iter()
                                    .find(|(_, _, id)| id.as_deref() == Some(path))
                                    .and_then(|(exe, _, _)| shelf::icon_for(exe, 96))
                            })
                            .map(Arc::new)
                    })
                    .clone()
            } else {
                None
            };
            items.push(Item {
                path: path.into(),
                target: links.get(path).cloned().unwrap_or_default(),
                name: names
                    .entry(path.to_owned())
                    .or_insert_with(|| {
                        super::pins::label(path).unwrap_or_else(|| shelf::display_name(path))
                    })
                    .clone(),
                system,
                icon,
                pin,
                windows,
            });
        };
        for (i, p) in pins.iter().enumerate() {
            add(p.as_deref().unwrap_or(""), Some(i), false, &mut items);
        }
        for p in mirrored {
            add(p, None, true, &mut items);
        }
        let mut running = vec![];
        for p in order.iter() {
            // Packaged programs often ship a generic executable icon. Ask the
            // shell for the same app identity Explorer uses for its taskbar button.
            let packaged = apps
                .iter()
                .find(|(path, _, _)| path.eq_ignore_ascii_case(p))
                .and_then(|(_, _, id)| id.as_deref());
            add(packaged.unwrap_or(p), None, false, &mut running);
        }
        if !running.is_empty() && items.last().is_some_and(|v| !v.divider()) {
            add("", None, false, &mut items);
        }
        items.extend(running);
        icons.retain(|p, _| items.iter().any(|it| it.path == *p));
        names.retain(|p, _| icons.contains_key(p));
        links.retain(|p, _| icons.contains_key(p));
        items
    }
}
unsafe fn resolve(path: &str) -> Option<String> {
    if !path.to_ascii_lowercase().ends_with(".lnk") {
        return None;
    }
    let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
    let file: IPersistFile = link.cast().ok()?;
    file.Load(&HSTRING::from(path), STGM_READ).ok()?;
    use windows::Win32::{
        Storage::EnhancedStorage::PKEY_AppUserModel_ID, UI::Shell::PropertiesSystem::IPropertyStore,
    };
    if let Ok(store) = link.cast::<IPropertyStore>() {
        if let Some(id) = store
            .GetValue(&PKEY_AppUserModel_ID)
            .ok()
            .and_then(|v| BSTR::try_from(&v).ok())
        {
            if id
                .to_string()
                .eq_ignore_ascii_case("Microsoft.Windows.Explorer")
            {
                return Some(super::explorer());
            }
        }
    }
    let mut buf = [0; 2048];
    link.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
    let n = buf.iter().position(|v| *v == 0)?;
    (n > 0).then(|| String::from_utf16_lossy(&buf[..n]))
}

pub(super) unsafe fn running_windows() -> Vec<(String, isize, Option<String>)> {
    let mut apps = Vec::new();
    let _ = EnumWindows(Some(enumerate), LPARAM(&mut apps as *mut _ as isize));
    apps
}

unsafe extern "system" fn enumerate(h: HWND, data: LPARAM) -> BOOL {
    if let Some((path, appid)) = app_path(h) {
        let apps = &mut *(data.0 as *mut Vec<(String, isize, Option<String>)>);
        apps.push((path, h.0 as isize, appid));
    }
    BOOL(1)
}

pub(super) unsafe fn app_path(h: HWND) -> Option<(String, Option<String>)> {
    app_path_for(h, crate::gui::find_settings_hwnd())
}
pub(super) unsafe fn app_path_for(
    h: HWND,
    settings: Option<HWND>,
) -> Option<(String, Option<String>)> {
    let pid = window_pid(h, settings)?;
    if pid == std::process::id() {
        return Some((
            std::env::current_exe().ok()?.to_string_lossy().into_owned(),
            None,
        ));
    }
    process_path(pid)
}

// Shared eligibility check. Switch Windows needs individual windows, without
// opening every process or resolving package identities on the render thread.
pub(crate) unsafe fn window_pid(h: HWND, settings: Option<HWND>) -> Option<u32> {
    let mut pid = 0;
    GetWindowThreadProcessId(h, Some(&mut pid));
    if pid == 0 {
        return None;
    }
    if !IsWindowVisible(h).as_bool() {
        return None;
    }
    let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
    if pid == std::process::id() {
        // eframe owns just the Settings viewport. Comparing its handle excludes
        // all of our tool windows without a cross-thread title lookup.
        return (settings == Some(h)).then_some(pid);
    }
    if ex & WS_EX_TOOLWINDOW.0 != 0
        || GetWindowTextLengthW(h) == 0
        || (ex & WS_EX_APPWINDOW.0 == 0 && GetWindow(h, GW_OWNER).is_ok())
    {
        return None;
    }
    let mut hidden = 0u32;
    let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&mut hidden as *mut u32).cast(), 4);
    if hidden != 0 {
        return None;
    }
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
    Some(pid)
}

unsafe fn process_path(pid: u32) -> Option<(String, Option<String>)> {
    let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
    let mut buf = [0; 2048];
    let mut n = buf.len() as u32;
    let ok =
        QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n);
    let mut id = [0u16; 256];
    let mut len = id.len() as u32;
    let appid = windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId(
        process,
        &mut len,
        PWSTR(id.as_mut_ptr()),
    )
    .is_ok()
    .then(|| {
        format!(
            "{}{}",
            super::pins::APPS,
            String::from_utf16_lossy(&id[..len.saturating_sub(1) as usize])
        )
    });
    let _ = CloseHandle(process);
    ok.ok()?;
    let path = String::from_utf16_lossy(&buf[..n as usize]);
    Some((path, appid))
}

#[test]
fn taskbar_changes_leave_local_pins_and_separators_in_place() {
    let mut cache = Roster::default();
    let local = vec![Some("local".into()), None, Some("folder".into())];
    let apps = vec![("editor".into(), 42, None), ("local".into(), 43, None)];
    for name in [
        "editor", "folder", "local", "browser", "LOCAL", "work.lnk", "home.lnk",
    ] {
        cache.icons.insert(name.into(), None);
        cache.links.insert(
            name.into(),
            if name.ends_with(".lnk") {
                "browser"
            } else {
                name
            }
            .into(),
        );
    }
    let paths = |items: Vec<Item>| items.into_iter().map(|i| i.path).collect::<Vec<_>>();
    unsafe {
        let initial = cache.merge(
            &local,
            &[
                "LOCAL".into(),
                "work.lnk".into(),
                "home.lnk".into(),
                "editor".into(),
            ],
            &apps,
        );
        assert_eq!(initial[0].windows, [43]);
        assert_eq!(initial[5].windows, [42]);
        assert_eq!(
            paths(initial),
            ["local", "", "folder", "work.lnk", "home.lnk", "editor"]
        );
        let updated = cache.merge(&local, &["home.lnk".into(), "work.lnk".into()], &apps);
        assert_eq!(
            paths(updated),
            ["local", "", "folder", "home.lnk", "work.lnk", "", "editor"]
        );
        assert_eq!(
            paths(cache.merge(&local, &[], &[])),
            ["local", "", "folder"]
        );
    }
}
