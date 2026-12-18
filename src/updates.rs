//! Check GitHub for a newer Venu and install it when the user asks.
//!
//! One worker thread owns every request and file change. Settings only reads
//! [`status`] and sends [`check_now`] or [`install`]. A download is installed
//! only when its SHA-256 matches the digest GitHub publishes for the asset,
//! and only from this repository's release downloads. See
//! `docs/specs/update-check.md`.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use parking_lot::{Mutex, RwLock};
use serde::Deserialize;

use crate::config::AppConfig;

const LATEST_URL: &str =
    "https://api.github.com/repos/imnakul/venu---Dynamic-Notch-for-Windows/releases/latest";
const DOWNLOAD_PREFIX: &str =
    "https://github.com/imnakul/venu---Dynamic-Notch-for-Windows/releases/download/";
const PAGE_PREFIX: &str = "https://github.com/imnakul/venu---Dynamic-Notch-for-Windows/releases/";
pub const RELEASES_PAGE: &str =
    "https://github.com/imnakul/venu---Dynamic-Notch-for-Windows/releases/latest";
/// The installer's AppId, as Inno Setup names its uninstall key.
const UNINSTALL_KEY: &str =
    "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{7E1A5C0F-3B94-4D28-9F6A-2C8E5B1D7A34}_is1";

/// Wait after launch before the first automatic check, so it never competes
/// with startup.
const FIRST_AUTO_CHECK: Duration = Duration::from_secs(30);
const AUTO_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
const CHECK_TIMEOUT: Duration = Duration::from_secs(20);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(300);

pub const MSG_OFFLINE: &str = "Couldn't reach GitHub. Check your connection and try again.";
pub const MSG_DOWNLOAD: &str = "Couldn't download the update. Check your connection and try again.";
pub const MSG_MISMATCH: &str =
    "The download didn't match what GitHub published. Nothing was changed.";
pub const MSG_CANT_WRITE: &str =
    "Venu can't replace its own file in this folder. Download the new version from GitHub.";
pub const MSG_CANT_START: &str = "Couldn't start the new version. Try again.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallKind {
    /// Installed by `venu-setup-x.y.z.exe`.
    Installer,
    /// A loose `venu-x.y.z.exe`.
    Portable,
    /// The Microsoft Store copy; the Store updates it.
    Store,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: [u8; 32],
}

/// A newer release. `asset` is `None` when it has no file Venu can install
/// for this copy, or GitHub published no digest for it; the user then gets
/// the release page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub version: String,
    pub page: String,
    pub asset: Option<Asset>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Idle,
    Checking,
    UpToDate,
    Available(Offer),
    Downloading(Offer, u8),
    Restarting,
    Failed {
        message: String,
        /// Kept so Try again repeats the install rather than the check.
        offer: Option<Offer>,
    },
}

impl Status {
    pub fn available(&self) -> bool {
        matches!(self, Status::Available(_))
    }
}

enum Cmd {
    Check,
    Install,
}

static STATUS: RwLock<Status> = RwLock::new(Status::Idle);
static COMMANDS: Mutex<Option<Sender<Cmd>>> = Mutex::new(None);
static KIND: OnceLock<InstallKind> = OnceLock::new();
#[cfg(test)]
static TEST_KIND: RwLock<Option<InstallKind>> = RwLock::new(None);

pub fn status() -> Status {
    STATUS.read().clone()
}

fn set_status(next: Status) {
    *STATUS.write() = next;
    if let Some(ctx) = crate::gui::get_egui_context() {
        ctx.request_repaint();
    }
}

/// Look now, on the worker. Ignored before [`start`].
pub fn check_now() {
    send(Cmd::Check);
}

/// Download and install the offered version, then restart into it.
pub fn install() {
    send(Cmd::Install);
}

fn send(cmd: Cmd) {
    if let Some(tx) = COMMANDS.lock().as_ref() {
        let _ = tx.send(cmd);
    }
}

/// The running version. Debug builds can pretend to be older, to try an
/// update end to end.
pub fn current_version() -> String {
    #[cfg(debug_assertions)]
    if let Ok(v) = std::env::var("VENU_PRETEND_VERSION") {
        if parse_version(&v).is_some() {
            return v;
        }
    }
    env!("CARGO_PKG_VERSION").to_owned()
}

/// How this copy was installed, worked out once.
pub fn kind() -> InstallKind {
    #[cfg(test)]
    if let Some(k) = *TEST_KIND.read() {
        return k;
    }
    *KIND.get_or_init(|| {
        if crate::native_notifications::has_package_identity() {
            return InstallKind::Store;
        }
        match std::env::current_exe() {
            Ok(exe) => install_kind(&exe, installed_at().as_deref()),
            Err(_) => InstallKind::Portable,
        }
    })
}

/// Whether Update may replace this copy's files. Builds run from Cargo's
/// `target` folder never replace themselves.
pub fn can_self_update() -> bool {
    match std::env::current_exe() {
        Ok(exe) => !is_cargo_build(&exe),
        Err(_) => false,
    }
}

/// Start the worker. Call once, after the config is loaded.
pub fn start(config: Arc<RwLock<AppConfig>>) {
    if kind() == InstallKind::Store {
        return;
    }
    let (tx, rx) = mpsc::channel();
    *COMMANDS.lock() = Some(tx);
    let _ = std::thread::Builder::new()
        .name("Venu updates".to_owned())
        .spawn(move || {
            // WinRT's HTTP client wants a COM apartment on this thread.
            unsafe {
                let _ = windows::Win32::System::Com::CoInitializeEx(
                    None,
                    windows::Win32::System::Com::COINIT_MULTITHREADED,
                );
            }
            let started = Instant::now();
            let mut last: Option<SystemTime> = None;
            loop {
                match rx.recv_timeout(Duration::from_secs(30)) {
                    Ok(Cmd::Check) => {
                        check(true);
                        last = Some(SystemTime::now());
                    }
                    Ok(Cmd::Install) => install_offer(&config),
                    Err(RecvTimeoutError::Timeout) => {
                        let due = match last {
                            None => started.elapsed() >= FIRST_AUTO_CHECK,
                            Some(t) => SystemTime::now()
                                .duration_since(t)
                                .is_ok_and(|d| d >= AUTO_EVERY),
                        };
                        if due && config.read().check_for_updates {
                            check(false);
                            last = Some(SystemTime::now());
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        });
}

/// One check. A check the user started shows its progress and errors; an
/// automatic one only reports what it found.
fn check(manual: bool) {
    if manual {
        set_status(Status::Checking);
    }
    let found = fetch_text(LATEST_URL)
        .map_err(|e| {
            eprintln!("[updates] check failed: {e}");
            crate::startup_log::record_event("update_check_failed");
            MSG_OFFLINE.to_owned()
        })
        .and_then(|json| parse_latest(&json, &current_version(), kind()));
    match found {
        Ok(Some(offer)) => set_status(Status::Available(offer)),
        Ok(None) => set_status(Status::UpToDate),
        Err(message) if manual => set_status(Status::Failed {
            message,
            offer: None,
        }),
        Err(_) => {}
    }
}

fn install_offer(config: &RwLock<AppConfig>) {
    let offer = match status() {
        Status::Available(o) => o,
        Status::Failed { offer: Some(o), .. } => o,
        _ => return,
    };
    let Some(asset) = offer.asset.clone() else {
        return;
    };
    let fail = |message: &str| {
        set_status(Status::Failed {
            message: message.to_owned(),
            offer: Some(offer.clone()),
        })
    };
    let Ok(exe) = std::env::current_exe() else {
        return fail(MSG_CANT_WRITE);
    };
    if is_cargo_build(&exe) {
        return fail(MSG_CANT_WRITE);
    }

    set_status(Status::Downloading(offer.clone(), 0));
    let progress_offer = offer.clone();
    let bytes = match download(&asset.url, asset.size, move |pct| {
        set_status(Status::Downloading(progress_offer.clone(), pct))
    }) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("[updates] download failed: {e}");
            crate::startup_log::record_event("update_download_failed");
            return fail(MSG_DOWNLOAD);
        }
    };
    if sha256(&bytes).as_ref() != Some(&asset.sha256) {
        crate::startup_log::record_event("update_digest_mismatch");
        return fail(MSG_MISMATCH);
    }

    let mut command = match kind() {
        InstallKind::Installer => {
            let dir = update_dir();
            let path = dir.join(&asset.name);
            if let Err(e) =
                std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, &bytes))
            {
                crate::startup_log::record_os_error("update_write_failed", &e);
                return fail(MSG_CANT_WRITE);
            }
            let mut c = std::process::Command::new(path);
            c.args([
                "/VERYSILENT",
                "/SUPPRESSMSGBOXES",
                "/NORESTART",
                "/CLOSEAPPLICATIONS",
                "/VENURELAUNCH=1",
            ]);
            c
        }
        InstallKind::Portable => {
            if let Err(e) = swap_in_place(&exe, &bytes) {
                crate::startup_log::record_os_error("update_swap_failed", &e);
                return fail(MSG_CANT_WRITE);
            }
            let mut c = std::process::Command::new(&exe);
            c.args(["--settings", "--updated"]);
            c
        }
        InstallKind::Store => return,
    };

    set_status(Status::Restarting);
    config.read().save();
    // Venu frees its console at launch, so the standard handles it would
    // pass on are stale numbers that Windows may have reused; pass none.
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    // Let go of the notch before the new copy looks for it: a copy that
    // starts first would take this one for a running Venu and exit. A
    // version that knows `--updated` waits anyway; older ones do not.
    crate::release_single_instance();
    match command.spawn() {
        Ok(_) => {
            crate::startup_log::record_event("update_restarting");
            crate::dock::prepare_exit();
            std::process::exit(0);
        }
        Err(e) => {
            crate::acquire_single_instance();
            eprintln!("[updates] could not start the new version: {e}");
            crate::startup_log::record_os_error("update_start_failed", &e);
            fail(MSG_CANT_START);
        }
    }
}

fn update_dir() -> PathBuf {
    std::env::temp_dir().join("venu-update")
}

/// Remove what the last update left behind: the replaced portable exe, which
/// could not be deleted while it ran, and the downloaded installer.
pub fn clean_up_after_update() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(with_suffix(&exe, ".old"));
        let _ = std::fs::remove_file(with_suffix(&exe, ".new"));
    }
    let _ = std::fs::remove_dir_all(update_dir());
}

// -- pure helpers -------------------------------------------------------------

/// `major.minor.patch`, with an optional leading `v`. Pre-release suffixes are
/// not versions Venu offers.
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.trim();
    let s = s.strip_prefix(['v', 'V']).unwrap_or(s);
    let mut parts = s.split('.');
    let v = (
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    );
    parts.next().is_none().then_some(v)
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<ReleaseAsset>,
}

#[derive(Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

/// Read GitHub's latest-release JSON. `Ok(None)` when it is not newer than
/// `current`.
pub fn parse_latest(json: &str, current: &str, kind: InstallKind) -> Result<Option<Offer>, String> {
    let release: Release = serde_json::from_str(json).map_err(|_| MSG_OFFLINE.to_owned())?;
    if release.draft || release.prerelease || !is_newer(&release.tag_name, current) {
        return Ok(None);
    }
    let version = release
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_owned();
    let wanted = match kind {
        InstallKind::Installer => format!("venu-setup-{version}.exe"),
        InstallKind::Portable => format!("venu-{version}.exe"),
        InstallKind::Store => String::new(),
    };
    let asset = release
        .assets
        .iter()
        .find(|a| a.name == wanted)
        .filter(|a| a.browser_download_url.starts_with(DOWNLOAD_PREFIX))
        .and_then(|a| {
            Some(Asset {
                name: a.name.clone(),
                url: a.browser_download_url.clone(),
                size: a.size,
                sha256: parse_digest(a.digest.as_deref()?)?,
            })
        });
    let page = if release.html_url.starts_with(PAGE_PREFIX) {
        release.html_url
    } else {
        RELEASES_PAGE.to_owned()
    };
    Ok(Some(Offer {
        version,
        page,
        asset,
    }))
}

fn parse_digest(digest: &str) -> Option<[u8; 32]> {
    let hex = digest.strip_prefix("sha256:")?;
    if hex.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

pub fn install_kind(exe: &Path, installed_at: Option<&Path>) -> InstallKind {
    let lower = exe.to_string_lossy().to_lowercase();
    if lower.contains("\\windowsapps\\") {
        return InstallKind::Store;
    }
    let norm = |p: &Path| {
        p.to_string_lossy()
            .trim_end_matches(['\\', '/'])
            .to_lowercase()
    };
    match (exe.parent(), installed_at) {
        (Some(dir), Some(at)) if norm(dir) == norm(at) => InstallKind::Installer,
        _ => InstallKind::Portable,
    }
}

/// `…\target\debug\venu.exe` or `…\target\release\venu.exe`.
fn is_cargo_build(exe: &Path) -> bool {
    let parts: Vec<String> = exe
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
        .collect();
    parts
        .windows(2)
        .any(|w| w[0] == "target" && (w[1] == "debug" || w[1] == "release"))
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

/// Put `bytes` where `exe` is. The running file can be renamed but not
/// deleted, so it moves aside to `<exe>.old`, which the next launch removes.
/// On failure `exe` is left as it was.
pub fn swap_in_place(exe: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let new = with_suffix(exe, ".new");
    let old = with_suffix(exe, ".old");
    std::fs::write(&new, bytes)?;
    let result = (|| {
        if old.exists() {
            std::fs::remove_file(&old)?;
        }
        std::fs::rename(exe, &old)?;
        if let Err(e) = std::fs::rename(&new, exe) {
            let _ = std::fs::rename(&old, exe);
            return Err(e);
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    result
}

pub fn sha256(bytes: &[u8]) -> Option<[u8; 32]> {
    use windows::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};
    let mut out = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, bytes, &mut out) }
        .is_ok()
        .then_some(out)
}

// -- Windows ------------------------------------------------------------------

/// Where the installer put Venu, from its uninstall entry.
fn installed_at() -> Option<PathBuf> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};

    let key = HSTRING::from(UNINSTALL_KEY);
    let name = HSTRING::from("InstallLocation");
    let mut buf = [0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    let err = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut len),
        )
    };
    if err != ERROR_SUCCESS {
        return None;
    }
    let chars = (len as usize / 2).saturating_sub(1);
    let path = String::from_utf16_lossy(&buf[..chars.min(buf.len())]);
    (!path.trim().is_empty()).then(|| PathBuf::from(path))
}

fn client() -> windows::core::Result<windows::Web::Http::HttpClient> {
    use windows::core::HSTRING;
    let client = windows::Web::Http::HttpClient::new()?;
    let headers = client.DefaultRequestHeaders()?;
    headers.TryAppendWithoutValidation(
        &HSTRING::from("User-Agent"),
        &HSTRING::from(format!("Venu/{}", env!("CARGO_PKG_VERSION"))),
    )?;
    headers.TryAppendWithoutValidation(
        &HSTRING::from("Accept"),
        &HSTRING::from("application/vnd.github+json"),
    )?;
    // A check right after a release must not be answered from cache.
    headers
        .TryAppendWithoutValidation(&HSTRING::from("Cache-Control"), &HSTRING::from("no-cache"))?;
    Ok(client)
}

/// Block until `op` finishes, cancelling it after `timeout`.
fn wait<T: windows::core::RuntimeType + 'static>(
    op: &windows::Foundation::IAsyncOperationWithProgress<T, windows::Web::Http::HttpProgress>,
    timeout: Duration,
) -> Result<T, String> {
    use windows::Foundation::AsyncStatus;
    let deadline = Instant::now() + timeout;
    loop {
        match op.Status().map_err(|e| e.message())? {
            AsyncStatus::Started => {
                if Instant::now() > deadline {
                    let _ = op.Cancel();
                    return Err("timed out".to_owned());
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            _ => return op.GetResults().map_err(|e| e.message()),
        }
    }
}

fn fetch_text(url: &str) -> Result<String, String> {
    use windows::core::HSTRING;
    let uri = windows::Foundation::Uri::CreateUri(&HSTRING::from(url)).map_err(|e| e.message())?;
    let op = client()
        .and_then(|c| c.GetStringAsync(&uri))
        .map_err(|e| e.message())?;
    wait(&op, CHECK_TIMEOUT).map(|s| s.to_string_lossy())
}

fn download(
    url: &str,
    size: u64,
    progress: impl Fn(u8) + Send + 'static,
) -> Result<Vec<u8>, String> {
    use std::sync::atomic::{AtomicU8, Ordering};
    use windows::core::HSTRING;
    use windows::Foundation::AsyncOperationProgressHandler;

    let uri = windows::Foundation::Uri::CreateUri(&HSTRING::from(url)).map_err(|e| e.message())?;
    let op = client()
        .and_then(|c| c.GetBufferAsync(&uri))
        .map_err(|e| e.message())?;
    let shown = AtomicU8::new(0);
    let _ = op.SetProgress(&AsyncOperationProgressHandler::new(
        move |_, p: &windows::Web::Http::HttpProgress| {
            if let Some(pct) = p.BytesReceived.saturating_mul(100).checked_div(size) {
                let pct = pct.min(99) as u8;
                if shown.swap(pct, Ordering::Relaxed) != pct {
                    progress(pct);
                }
            }
            Ok(())
        },
    ));
    let buffer = wait(&op, DOWNLOAD_TIMEOUT)?;
    let len = buffer.Length().map_err(|e| e.message())? as usize;
    let mut bytes = vec![0u8; len];
    windows::Storage::Streams::DataReader::FromBuffer(&buffer)
        .and_then(|r| r.ReadBytes(&mut bytes))
        .map_err(|e| e.message())?;
    Ok(bytes)
}

// -- tests --------------------------------------------------------------------

/// Show `status` as if this copy were `kind`, for Settings tests.
#[cfg(test)]
pub fn set_for_test(status: Status, kind: Option<InstallKind>) {
    *STATUS.write() = status;
    *TEST_KIND.write() = kind;
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIGEST: &str = "sha256:850e4cbb4a86831ef2a4f64327c6f53388e94664fa2fa8445a805eae37081771";

    fn release(tag: &str, assets: &[(&str, &str, Option<&str>)]) -> String {
        let assets: Vec<serde_json::Value> = assets
            .iter()
            .map(|(name, url, digest)| {
                serde_json::json!({
                    "name": name, "browser_download_url": url, "size": 10, "digest": digest
                })
            })
            .collect();
        serde_json::json!({
            "tag_name": tag,
            "html_url": format!("{PAGE_PREFIX}tag/{tag}"),
            "draft": false,
            "prerelease": false,
            "assets": assets,
        })
        .to_string()
    }

    fn both_assets(v: &str) -> String {
        release(
            &format!("v{v}"),
            &[
                (
                    &format!("venu-{v}.exe"),
                    &format!("{DOWNLOAD_PREFIX}v{v}/venu-{v}.exe"),
                    Some(DIGEST),
                ),
                (
                    &format!("venu-setup-{v}.exe"),
                    &format!("{DOWNLOAD_PREFIX}v{v}/venu-setup-{v}.exe"),
                    Some(DIGEST),
                ),
            ],
        )
    }

    /// Talks to GitHub: `cargo test --bin venu live_release -- --ignored`.
    #[test]
    #[ignore = "needs the network"]
    fn live_release_downloads_and_matches_its_digest() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_MULTITHREADED,
            );
        }
        let json = fetch_text(LATEST_URL).unwrap();
        for kind in [InstallKind::Portable, InstallKind::Installer] {
            let offer = parse_latest(&json, "0.0.1", kind).unwrap().unwrap();
            let asset = offer.asset.expect("the latest release has a digest");
            let bytes = download(&asset.url, asset.size, |_| {}).unwrap();
            assert_eq!(bytes.len() as u64, asset.size);
            assert_eq!(sha256(&bytes), Some(asset.sha256), "{}", asset.name);
            eprintln!("{} {} bytes, digest ok", asset.name, bytes.len());
        }
        assert_eq!(
            parse_latest(&json, &current_version(), InstallKind::Portable),
            Ok(None)
        );
    }

    /// Swaps the real latest portable exe into a temp folder and starts it at
    /// once, as Update does: `cargo test --bin venu live_swap -- --ignored`.
    #[test]
    #[ignore = "needs the network and starts Venu"]
    fn live_swap_then_start() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_MULTITHREADED,
            );
        }
        let json = fetch_text(LATEST_URL).unwrap();
        let asset = parse_latest(&json, "0.0.1", InstallKind::Portable)
            .unwrap()
            .unwrap()
            .asset
            .unwrap();
        let bytes = download(&asset.url, asset.size, |_| {}).unwrap();
        let dir = std::env::temp_dir().join("venu-live-swap");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("venu-0.7.0.exe");
        std::fs::write(&exe, b"old").unwrap();
        swap_in_place(&exe, &bytes).unwrap();
        let started = std::process::Command::new(&exe)
            .args(["--settings", "--updated"])
            .spawn();
        match started {
            Ok(mut child) => {
                eprintln!("started pid {}", child.id());
                std::thread::sleep(Duration::from_secs(3));
                let _ = child.kill();
            }
            Err(e) => panic!("start failed: {e} ({:?})", e.raw_os_error()),
        }
    }

    #[test]
    fn versions_compare_by_number_not_text() {
        assert!(is_newer("v0.10.0", "0.9.9"));
        assert!(is_newer("1.0.0", "0.99.99"));
        assert!(!is_newer("v0.8.0", "0.8.0"));
        assert!(!is_newer("0.7.9", "0.8.0"));
        assert!(!is_newer("v1.0.0-beta", "0.8.0"));
        assert!(!is_newer("latest", "0.8.0"));
        assert_eq!(parse_version("V1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_version("1.2"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
    }

    #[test]
    fn a_newer_release_offers_the_file_for_this_kind_of_copy() {
        let json = both_assets("0.9.0");
        let installer = parse_latest(&json, "0.8.0", InstallKind::Installer)
            .unwrap()
            .unwrap();
        assert_eq!(installer.version, "0.9.0");
        assert_eq!(installer.asset.unwrap().name, "venu-setup-0.9.0.exe");
        let portable = parse_latest(&json, "0.8.0", InstallKind::Portable)
            .unwrap()
            .unwrap();
        let asset = portable.asset.unwrap();
        assert_eq!(asset.name, "venu-0.9.0.exe");
        assert_eq!(asset.sha256, parse_digest(DIGEST).unwrap());
        assert!(portable.page.ends_with("tag/v0.9.0"));
    }

    #[test]
    fn the_same_or_an_older_release_is_not_offered() {
        assert_eq!(
            parse_latest(&both_assets("0.8.0"), "0.8.0", InstallKind::Portable),
            Ok(None)
        );
        assert_eq!(
            parse_latest(&both_assets("0.7.0"), "0.8.0", InstallKind::Portable),
            Ok(None)
        );
        let mut pre: serde_json::Value = serde_json::from_str(&both_assets("0.9.0")).unwrap();
        pre["prerelease"] = true.into();
        assert_eq!(
            parse_latest(&pre.to_string(), "0.8.0", InstallKind::Portable),
            Ok(None)
        );
    }

    #[test]
    fn files_from_elsewhere_or_without_a_digest_are_never_installable() {
        let foreign = release(
            "v0.9.0",
            &[(
                "venu-0.9.0.exe",
                "https://example.com/venu-0.9.0.exe",
                Some(DIGEST),
            )],
        );
        let offer = parse_latest(&foreign, "0.8.0", InstallKind::Portable)
            .unwrap()
            .unwrap();
        assert_eq!(offer.asset, None, "only this repo's downloads");

        for digest in [None, Some("md5:abc"), Some("sha256:1234")] {
            let json = release(
                "v0.9.0",
                &[(
                    "venu-0.9.0.exe",
                    &format!("{DOWNLOAD_PREFIX}v0.9.0/venu-0.9.0.exe"),
                    digest,
                )],
            );
            let offer = parse_latest(&json, "0.8.0", InstallKind::Portable)
                .unwrap()
                .unwrap();
            assert_eq!(offer.asset, None, "digest {digest:?}");
        }

        let mut odd: serde_json::Value = serde_json::from_str(&both_assets("0.9.0")).unwrap();
        odd["html_url"] = "https://example.com/phish".into();
        let offer = parse_latest(&odd.to_string(), "0.8.0", InstallKind::Portable)
            .unwrap()
            .unwrap();
        assert_eq!(offer.page, RELEASES_PAGE, "the page link stays on GitHub");
    }

    #[test]
    fn sha256_matches_the_standard_test_vector() {
        let abc = sha256(b"abc").unwrap();
        assert_eq!(
            abc,
            parse_digest("sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
                .unwrap()
        );
        assert_ne!(sha256(b"abd").unwrap(), abc);
    }

    #[test]
    fn install_kind_follows_where_the_exe_lives() {
        let installed = Path::new(r"C:\Users\a\AppData\Local\Programs\Venu\");
        assert_eq!(
            install_kind(
                Path::new(r"C:\Users\a\AppData\Local\Programs\venu\venu.exe"),
                Some(installed)
            ),
            InstallKind::Installer
        );
        assert_eq!(
            install_kind(
                Path::new(r"C:\Users\a\Downloads\venu-0.8.0.exe"),
                Some(installed)
            ),
            InstallKind::Portable
        );
        assert_eq!(
            install_kind(Path::new(r"C:\Users\a\Downloads\venu-0.8.0.exe"), None),
            InstallKind::Portable
        );
        assert_eq!(
            install_kind(
                Path::new(r"C:\Program Files\WindowsApps\Venu_1.0\venu.exe"),
                None
            ),
            InstallKind::Store
        );
    }

    #[test]
    fn cargo_builds_never_replace_themselves() {
        assert!(is_cargo_build(Path::new(r"E:\venu\target\debug\venu.exe")));
        assert!(is_cargo_build(Path::new(
            r"E:\venu\Target\Release\venu.exe"
        )));
        assert!(!is_cargo_build(Path::new(
            r"C:\Users\a\Downloads\venu-0.8.0.exe"
        )));
    }

    #[test]
    fn a_portable_swap_keeps_the_path_and_parks_the_old_copy() {
        let dir = std::env::temp_dir().join(format!("venu-swap-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("venu-0.8.0.exe");
        std::fs::write(&exe, b"old").unwrap();
        // A stale copy from an earlier update is replaced, not an error.
        std::fs::write(with_suffix(&exe, ".old"), b"older").unwrap();

        swap_in_place(&exe, b"new").unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"new");
        assert_eq!(std::fs::read(with_suffix(&exe, ".old")).unwrap(), b"old");
        assert!(!with_suffix(&exe, ".new").exists());

        // A folder that cannot take the new file leaves the exe alone.
        let missing = dir.join("gone").join("venu.exe");
        assert!(swap_in_place(&missing, b"new").is_err());
        assert_eq!(std::fs::read(&exe).unwrap(), b"new");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
