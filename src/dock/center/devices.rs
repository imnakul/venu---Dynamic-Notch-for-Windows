//! Hardware and Explorer can take longer than a frame. Only query them on demand.
use super::{tray, Control};
use crate::notch::toggles;
use std::{
    ptr,
    sync::mpsc::{self, Receiver, Sender},
};
use windows::{
    core::{GUID, PCWSTR},
    Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState},
    Win32::{
        Devices::Display::*,
        Foundation::*,
        Graphics::Gdi::*,
        Media::Audio::eRender,
        NetworkManagement::WiFi::*,
        System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
    },
};

#[derive(Clone)]
pub struct Network {
    pub name: String,
    pub connected: bool,
    pub signal: u32,
    adapter: GUID,
    profile: Vec<u16>,
}
impl Network {
    pub fn saved(&self) -> bool {
        self.profile.len() > 1
    }
}
struct Wlan(HANDLE);
impl Drop for Wlan {
    fn drop(&mut self) {
        unsafe {
            WlanCloseHandle(self.0, None);
        }
    }
}
impl Wlan {
    unsafe fn open() -> Option<Self> {
        let mut h = HANDLE::default();
        (WlanOpenHandle(2, None, &mut 0, &mut h) == 0).then(|| Self(h))
    }
    unsafe fn networks(&self) -> Vec<Network> {
        let mut list = ptr::null_mut();
        let mut rows = Vec::new();
        if WlanEnumInterfaces(self.0, None, &mut list) != 0 || list.is_null() {
            return rows;
        }
        // Both variable-length arrays are allocated by wlanapi.
        let adapters = std::slice::from_raw_parts(
            (*list).InterfaceInfo.as_ptr(),
            (*list).dwNumberOfItems as usize,
        );
        for adapter in adapters {
            let mut available = ptr::null_mut();
            if WlanGetAvailableNetworkList(self.0, &adapter.InterfaceGuid, 0, None, &mut available)
                != 0
                || available.is_null()
            {
                continue;
            }
            let networks = std::slice::from_raw_parts(
                (*available).Network.as_ptr(),
                (*available).dwNumberOfItems as usize,
            );
            for n in networks {
                let ssid = &n.dot11Ssid;
                let name =
                    String::from_utf8_lossy(&ssid.ucSSID[..ssid.uSSIDLength.min(32) as usize])
                        .into_owned();
                if name.trim().is_empty() {
                    continue;
                }
                let mut profile: Vec<_> = n
                    .strProfileName
                    .iter()
                    .copied()
                    .take_while(|&u| u != 0)
                    .collect();
                profile.push(0);
                rows.push(Network {
                    name,
                    adapter: adapter.InterfaceGuid,
                    profile,
                    connected: n.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
                    signal: n.wlanSignalQuality,
                });
            }
            WlanFreeMemory(available.cast());
        }
        WlanFreeMemory(list.cast());
        rows.sort_by_key(|n| (!n.connected, !n.saved(), std::cmp::Reverse(n.signal)));
        let mut seen = std::collections::HashSet::new();
        rows.retain(|n| seen.insert(n.name.clone()));
        rows
    }
    unsafe fn join(&self, n: &Network) -> bool {
        let parameters = WLAN_CONNECTION_PARAMETERS {
            wlanConnectionMode: wlan_connection_mode_profile,
            strProfile: PCWSTR(n.profile.as_ptr()),
            dot11BssType: dot11_BSS_type_any,
            ..Default::default()
        };
        n.saved() && WlanConnect(self.0, &n.adapter, &parameters, None) == 0
    }
}

unsafe fn brightness(point: POINT, set: Option<u32>) -> Option<u32> {
    let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONULL);
    let mut count = 0;
    GetNumberOfPhysicalMonitorsFromHMONITOR(monitor, &mut count).ok()?;
    // Never change an arbitrary display in a mirrored group.
    if count != 1 {
        return None;
    }
    let mut screens = [PHYSICAL_MONITOR::default()];
    GetPhysicalMonitorsFromHMONITOR(monitor, &mut screens).ok()?;
    let h = screens[0].hPhysicalMonitor;
    let (mut min, mut current, mut max) = (0, 0, 0);
    let mut value = None;
    if GetMonitorBrightness(h, &mut min, &mut current, &mut max) != 0 && max > min {
        let span = (max - min) as f64;
        if let Some(v) = set {
            let raw = min + (v.min(100) as f64 * span / 100.).round() as u32;
            if SetMonitorBrightness(h, raw) != 0 {
                current = raw;
            }
        }
        value = Some(((current.clamp(min, max) - min) as f64 * 100. / span).round() as u32);
    }
    let _ = DestroyPhysicalMonitors(&screens);
    value
}

fn bluetooth(set: Option<bool>) -> Option<bool> {
    let radios = Radio::GetRadiosAsync().ok()?.get().ok()?;
    for i in 0..radios.Size().ok()? {
        let radio = radios.GetAt(i).ok()?;
        if radio.Kind().ok()? != RadioKind::Bluetooth {
            continue;
        }
        if let Some(v) = set {
            let state = if v { RadioState::On } else { RadioState::Off };
            if radio.SetStateAsync(state).ok()?.get().ok()? != RadioAccessStatus::Allowed {
                return None;
            }
        }
        return match radio.State().ok()? {
            RadioState::On => Some(true),
            RadioState::Off => Some(false),
            _ => None,
        };
    }
    None
}

pub enum Job {
    Load(Control),
    Bright(u32),
    Sound(u32),
    Mute,
    Bluetooth(
        bool,
        windows::Foundation::IAsyncOperation<RadioAccessStatus>,
    ),
    Networks,
    Join(Network),
    Invoke(usize),
    AppMenu(Option<usize>, String, tray::Identity),
    Reveal(String),
}
pub enum Update {
    Sound(Option<(u32, bool)>),
    Bright(Option<u32>),
    Bluetooth(Option<bool>),
    BluetoothBlocked,
    Networks(Vec<Network>),
    Icons(Vec<tray::Entry>),
    JoinFailed,
}
pub struct Worker {
    pub tx: Sender<Job>,
    pub rx: Receiver<Update>,
}
impl Worker {
    pub fn new(point: POINT) -> std::io::Result<Self> {
        let (tx, requests) = mpsc::channel();
        let (send, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("Dock controls".into())
            .spawn(move || unsafe {
                if RoInitialize(RO_INIT_MULTITHREADED).is_err() {
                    return;
                }
                serve(point, requests, send);
                RoUninitialize();
            })?;
        Ok(Self { tx, rx })
    }
}
unsafe fn serve(point: POINT, requests: Receiver<Job>, send: Sender<Update>) {
    use Job::*;
    let mut buttons = vec![];
    for job in requests {
        let result = match job {
            Load(Control::Tray) => {
                let (entries, actions) = tray::read();
                buttons = actions;
                Update::Icons(entries)
            }
            Reveal(name) => {
                tray::reveal(&name, None);
                continue;
            }
            AppMenu(index, name, identity) => {
                tray::app_menu(index.and_then(|i| buttons.get(i)), &name, &identity);
                continue;
            }
            Invoke(i) => {
                if buttons
                    .get(i)
                    .is_some_and(|(_, b)| b.invoke.Invoke().is_ok())
                {
                    continue;
                }
                Control::Tray.open();
                continue;
            }
            Load(Control::Clock) => continue,
            Bright(v) => Update::Bright(brightness(point, Some(v))),
            Bluetooth(v, access) => {
                if access.get().ok() == Some(RadioAccessStatus::Allowed)
                    && bluetooth(Some(v)).is_some()
                {
                    Update::Bluetooth(Some(v))
                } else {
                    Update::BluetoothBlocked
                }
            }
            Join(_) | Networks => {
                let Some(client) = Wlan::open() else {
                    let _ = send.send(Update::Networks(vec![]));
                    continue;
                };
                if let Join(n) = job {
                    if !client.join(&n) {
                        let _ = send.send(Update::JoinFailed);
                        continue;
                    }
                }
                Update::Networks(client.networks())
            }
            Load(Control::Quick) | Sound(_) | Mute => {
                let level = toggles::endpoint(eRender).and_then(|v| {
                    if let Sound(n) = job {
                        v.SetMasterVolumeLevelScalar(n.min(100) as f32 / 100., ptr::null())
                            .ok()?;
                    }
                    if matches!(job, Mute) {
                        v.SetMute(!v.GetMute().ok()?.as_bool(), ptr::null()).ok()?;
                    }
                    Some((
                        (100. * v.GetMasterVolumeLevelScalar().ok()?).round() as u32,
                        v.GetMute().ok()?.as_bool(),
                    ))
                });
                if matches!(job, Load(_)) {
                    if send.send(Update::Sound(level)).is_err()
                        || send.send(Update::Bluetooth(bluetooth(None))).is_err()
                    {
                        break;
                    }
                    Update::Bright(brightness(point, None))
                } else {
                    Update::Sound(level)
                }
            }
        };
        if send.send(result).is_err() {
            break;
        }
    }
}

#[cfg(test)]
pub fn sample_networks() -> Vec<Network> {
    ["Studio", "Home", "Guest"]
        .iter()
        .enumerate()
        .map(|(i, name)| Network {
            name: name.to_string(),
            connected: i == 0,
            signal: 98 - 22 * i as u32,
            profile: if i < 2 { vec![65, 0] } else { vec![0] },
            adapter: GUID::default(),
        })
        .collect()
}
