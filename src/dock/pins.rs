//! Read-only Explorer pin mirror. Adapted from MacDock (see THIRD_PARTY_NOTICES.md).
//!
//! Explorer keeps the pins in HKCU\…\Explorer\Taskband, value Favorites: a 0x00 byte, then per pin a u32 length and
//! that many bytes of shell item ID list, each pin followed by 0x00 (another one follows) or 0xFF (the end). Store apps
//! are AppsFolder items there; everything else is a shortcut in …\Quick Launch\User Pinned\TaskBar, which is also
//! the fallback when the value is missing.

use windows::core::{w, Interface};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_BINARY};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, GPS_DEFAULT};
use windows::Win32::UI::Shell::{
    IShellItem, IShellItem2, SHCreateItemFromIDList, SIGDN, SIGDN_FILESYSPATH,
    SIGDN_PARENTRELATIVEPARSING,
};

use windows::{
    core::{BSTR, HSTRING},
    Win32::UI::Shell::{SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY},
};

pub const APPS: &str = r"shell:AppsFolder\";

#[derive(Default)]
pub struct Mirror {
    blob: Option<Vec<u8>>,
    paths: Vec<String>,
    checked: Option<std::time::Instant>,
}

impl Mirror {
    // Called only on the Dock's shell worker, already initialized for COM.
    pub unsafe fn refresh(&mut self) -> &[String] {
        let next = favorites();
        if next.is_none()
            || self.blob != next
            || self
                .checked
                .is_none_or(|time| time.elapsed().as_secs() >= 60)
        {
            self.checked = Some(std::time::Instant::now());
            self.paths = match next.as_deref() {
                Some([] | [255]) => vec![],
                Some(data) => {
                    let paths: Vec<_> = split_favorites(data)
                        .into_iter()
                        .filter_map(|p| spec_of(p))
                        .collect();
                    if paths.is_empty() {
                        folder_shortcuts()
                    } else {
                        paths
                    }
                }
                None => folder_shortcuts(),
            };
            // Stale Store entries can survive uninstall in Explorer's binary list.
            self.paths.retain(|p| {
                if p.starts_with(APPS) {
                    label(p).is_some()
                } else {
                    std::path::Path::new(p).exists()
                }
            });
            self.blob = next;
        }
        &self.paths
    }
}

pub unsafe fn label(path: &str) -> Option<String> {
    if !path.starts_with(APPS) {
        return None;
    }
    let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
    name(&item, SIGDN_NORMALDISPLAY)
}

// Windows removes its own shortcut on unpin. Preserve arguments and working directory.
pub fn keep(path: &str) -> Option<String> {
    let source = std::path::Path::new(path);
    if !path.to_ascii_lowercase().ends_with(".lnk") {
        return Some(path.to_owned());
    }
    let folder = crate::config::AppConfig::config_path()
        .parent()?
        .join("Dock")
        .join("Pins");
    std::fs::create_dir_all(&folder).ok()?;
    let bytes = std::fs::read(source).ok()?;
    save_shortcut(&folder, source.file_stem()?.to_str()?, &bytes)
}
fn save_shortcut(folder: &std::path::Path, stem: &str, bytes: &[u8]) -> Option<String> {
    use std::io::{ErrorKind, Write};
    for number in 1..=1000 {
        let name = if number == 1 {
            format!("{stem}.lnk")
        } else {
            format!("{stem} ({number}).lnk")
        };
        let dest = folder.join(name);
        match std::fs::File::create_new(&dest) {
            Ok(mut file) => file.write_all(bytes).ok()?,
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                if std::fs::read(&dest).ok().as_deref() != Some(bytes) {
                    continue;
                }
            }
            Err(_) => return None,
        }
        return Some(dest.to_string_lossy().into_owned());
    }
    None
}

fn favorites() -> Option<Vec<u8>> {
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Taskband");
    unsafe {
        let mut len = 0u32;
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            w!("Favorites"),
            RRF_RT_REG_BINARY,
            None,
            None,
            Some(&mut len),
        )
        .ok()
        .ok()?;
        if len > 4_194_304 {
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            w!("Favorites"),
            RRF_RT_REG_BINARY,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut len),
        )
        .ok()
        .ok()?;
        buf.truncate(len as usize);
        Some(buf)
    }
}

/// The ID lists in a Favorites value, each one checked to end with its terminator inside its own bytes.
fn split_favorites(blob: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut p = 0;
    while blob.get(p) == Some(&0) {
        let Some(len) = blob
            .get(p + 1..p + 5)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
        else {
            break;
        };
        let Some(pidl) = blob[p + 5..].get(..len) else {
            break;
        };
        if id_list_ok(pidl) {
            out.push(pidl);
        }
        p += 5 + len;
    }
    out
}

/// Item IDs (a u16 size each, size included) that stay inside `b` and end with a zero u16.
fn id_list_ok(b: &[u8]) -> bool {
    let mut q = 0;
    while let Some(s) = b.get(q..q + 2) {
        let cb = u16::from_le_bytes([s[0], s[1]]) as usize;
        if cb == 0 {
            return true;
        }
        if cb < 2 {
            return false;
        }
        q += cb;
    }
    false
}

pub(super) unsafe fn name(item: &IShellItem, kind: SIGDN) -> Option<String> {
    let p = item.GetDisplayName(kind).ok()?;
    let s = p.to_string().ok();
    CoTaskMemFree(Some(p.0 as *const _));
    s.filter(|s| !s.is_empty())
}

/// One pin as a dock entry: a Store app by its AppUserModelID, a shortcut by its path.
unsafe fn spec_of(pidl: &[u8]) -> Option<String> {
    let owned = pidl.to_vec(); // the item may outlive the registry buffer's borrow
    let item: IShellItem = SHCreateItemFromIDList(owned.as_ptr() as *const ITEMIDLIST).ok()?;
    if let Some(path) = name(&item, SIGDN_FILESYSPATH) {
        return Some(path);
    }
    let aumid = item
        .cast::<IShellItem2>()
        .ok()
        .and_then(|i2| i2.GetPropertyStore::<IPropertyStore>(GPS_DEFAULT).ok())
        .and_then(|ps| {
            BSTR::try_from(&ps.GetValue(&PKEY_AppUserModel_ID).ok()?)
                .ok()
                .map(|v| v.to_string())
                .filter(|v| !v.is_empty())
        })
        .or_else(|| name(&item, SIGDN_PARENTRELATIVEPARSING))?;
    if aumid.eq_ignore_ascii_case("Microsoft.Windows.Explorer") {
        return Some(super::explorer());
    }
    Some(format!("shell:AppsFolder\\{aumid}"))
}

fn folder_shortcuts() -> Vec<String> {
    let dir = format!(
        "{}\\Microsoft\\Internet Explorer\\Quick Launch\\User Pinned\\TaskBar",
        std::env::var("APPDATA").unwrap_or_default()
    );
    let mut v: Vec<String> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().to_string_lossy().into_owned())
        .filter(|p| p.to_lowercase().ends_with(".lnk"))
        .collect();
    v.sort_by_key(|p| p.to_lowercase());
    v
}

#[test]
fn reject_incomplete_shell_items() {
    let data = [0, 4, 0, 0, 0, 2, 0, 0, 0, 255];
    assert_eq!(split_favorites(&data), vec![&data[5..9]]);
    for end in 0..9 {
        assert!(split_favorites(&data[..end]).is_empty());
    }
    assert!(!id_list_ok(&[3, 0, 0]));
    assert!(!id_list_ok(&[1, 0, 0, 0]));
}
#[test]
#[ignore = "reads the current user's taskbar"]
fn mirror_probe() {
    let worker = super::apps::Worker::new();
    worker.request.send((vec![], false)).unwrap();
    let (_, items, _) = worker
        .result
        .recv_timeout(std::time::Duration::from_secs(12))
        .unwrap();
    let pins: Vec<_> = items.iter().filter(|i| i.system).collect();
    let raw = favorites().map(|v| split_favorites(&v).len());
    eprintln!(
        "Windows entries {raw:?}, mirrored {}, icons {}, packaged {}, running {}",
        pins.len(),
        pins.iter().filter(|i| i.icon.is_some()).count(),
        pins.iter().filter(|i| i.path.starts_with(APPS)).count(),
        pins.iter().filter(|i| !i.windows.is_empty()).count()
    );
    let explorer = super::explorer();
    worker
        .request
        .send((vec![Some(explorer), None], false))
        .unwrap();
    let (_, local, _) = worker
        .result
        .recv_timeout(std::time::Duration::from_secs(12))
        .unwrap();
    assert!(local[0].is_start());
    assert_eq!(local[1].pin, Some(0));
    assert!(local[2].divider());
    eprintln!(
        "Mirrored after local Explorer pin: {}",
        local.iter().filter(|p| p.system).count()
    );
    assert!(!pins.is_empty());
}

#[test]
fn saved_shortcuts_never_replace_another_target() {
    let dir = std::env::temp_dir().join(format!(
        "venu-dock-pins-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&dir).unwrap();
    let a = save_shortcut(&dir, "Browser", b"first").unwrap();
    let b = save_shortcut(&dir, "Browser", b"second").unwrap();
    assert_ne!(a, b);
    assert_eq!(std::fs::read(&a).unwrap(), b"first");
    assert_eq!(save_shortcut(&dir, "Browser", b"second").unwrap(), b);
    std::fs::remove_file(a).unwrap();
    std::fs::remove_file(b).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
