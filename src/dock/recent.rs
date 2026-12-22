//! Read the selected application's Windows Recent list on demand. Never
//! fall back to a global list or save a second copy of document history.
use super::{apps::Item, pins};
use std::sync::mpsc::{self, Receiver};
use windows::{
    core::{BSTR, HSTRING},
    Win32::{
        Foundation::HWND,
        Storage::EnhancedStorage::PKEY_AppUserModel_ID,
        System::Com::*,
        UI::Shell::{Common::IObjectArray, PropertiesSystem::*, *},
    },
};

pub fn request(item: &Item) -> Receiver<Vec<String>> {
    let (tx, rx) = mpsc::channel();
    let path = item.path.clone();
    let target = item.target.clone();
    let windows = item.windows.clone();
    let _ = std::thread::Builder::new()
        .name("Dock recent items".into())
        .spawn(move || unsafe {
            if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() {
                let files = read(&path, &target, &windows).unwrap_or_default();
                CoUninitialize();
                let _ = tx.send(files);
            }
        });
    rx
}

unsafe fn app_id(store: IPropertyStore) -> Option<String> {
    let id = BSTR::try_from(&store.GetValue(&PKEY_AppUserModel_ID).ok()?)
        .ok()?
        .to_string();
    (!id.is_empty()).then_some(id)
}

unsafe fn read(path: &str, target: &str, windows: &[isize]) -> Option<Vec<String>> {
    let id = target
        .strip_prefix(pins::APPS)
        .map(str::to_owned)
        .or_else(|| {
            SHGetPropertyStoreFromParsingName(&HSTRING::from(path), None, GPS_DEFAULT)
                .ok()
                .and_then(|p| app_id(p))
        })
        .or_else(|| {
            windows.iter().find_map(|&id| {
                SHGetPropertyStoreForWindow(HWND(id as _))
                    .ok()
                    .and_then(|p| app_id(p))
            })
        })
        .or_else(|| {
            target
                .eq_ignore_ascii_case(&super::explorer())
                .then(|| "Microsoft.Windows.Explorer".to_owned())
        })?;
    let docs: IApplicationDocumentLists =
        CoCreateInstance(&ApplicationDocumentLists, None, CLSCTX_INPROC_SERVER).ok()?;
    docs.SetAppID(&HSTRING::from(id)).ok()?;
    let list: IObjectArray = docs.GetList(ADLT_RECENT, 10).ok()?;
    let mut files: Vec<String> = Vec::new();
    for i in 0..list.GetCount().ok()?.min(10) {
        // Only offer a filesystem destination. Never replay a custom task's
        // command line or guess a document from its arguments.
        let Ok(item) = list.GetAt::<IShellItem>(i) else {
            continue;
        };
        let Some(file) = pins::name(&item, SIGDN_FILESYSPATH) else {
            continue;
        };
        if !files.iter().any(|f| f.eq_ignore_ascii_case(&file))
            && std::path::Path::new(&file).is_absolute()
        {
            files.push(file);
        }
        if files.len() == 5 {
            break;
        }
    }
    Some(files)
}
