# Check for updates and update Venu — spec
- Tier: complex · Snapshot: ff6a714, 2026-12-14

## Goal and user story
As a Venu user I can see whether a newer version exists and install it in one
click from Preferences › General, without visiting GitHub. Venu also looks on
its own once a day, so people who never open Settings still learn about new
versions.

## Scope
- An **Updates** row in Preferences › General (both views) with an in-place
  spinner while checking, downloading and restarting.
- A **Check automatically** switch, on by default.
- One-click install for the installer build (silent Inno Setup run) and the
  portable build (swap the exe in place).
- A dot on the Preferences rail row while an update is available.
- Privacy, README, changelog, What's new card, decision log.

## Out of scope
- Installing without the user pressing Update.
- Pre-releases, release channels, delta updates, signature (Authenticode)
  checks — releases are unsigned today (`docs/code-signing.md`).
- Updating the Microsoft Store build (the Store does that).

## Prerequisites
None. Uses the existing WinRT `HttpClient` (`Web_Http`) already used by
`src/notch/calendar.rs:197`. Adds windows-rs features `Web_Http_Headers` and
`Win32_Security_Cryptography`; no new crates.

## Current behavior
- No update check exists anywhere in history.
- Releases: `.github/workflows/release.yml` publishes `venu-<ver>.exe`
  (portable) and `venu-setup-<ver>.exe` (Inno Setup) to
  `imnakul/venu---Dynamic-Notch-for-Windows`. The GitHub API returns a
  `digest: "sha256:<hex>"` for each asset (checked on v0.8.0).
- Installer: `packaging/venu.iss` — per-user (`PrivilegesRequired=lowest`),
  `AppId={7E1A5C0F-3B94-4D28-9F6A-2C8E5B1D7A34}`, `CloseApplications=yes`,
  `[Run]` launch is `postinstall skipifsilent`, so a silent install does not
  relaunch Venu.
- Single instance: `src/main.rs:67` `acquire_single_instance` creates
  `Local\Venu.SingleInstance` and never closes the handle; a second copy
  forwards `--settings` and exits (`src/main.rs:226`).
- Exit paths call `std::process::exit(0)`; the notch's Quit saves config first
  (`src/notch/mod.rs:207`).
- Store build detection: `crate::native_notifications::has_package_identity()`.

## Proposed behavior and invariants
- Venu never replaces a file whose SHA-256 differs from the release asset's
  published digest. Assets without a digest are never installed; the user
  gets a link to the release page instead.
- Downloads come only from
  `https://github.com/imnakul/venu---Dynamic-Notch-for-Windows/releases/download/`.
- Only `/releases/latest` is read (GitHub excludes drafts and pre-releases).
- A version is offered only when strictly newer than `CARGO_PKG_VERSION`
  (numeric `major.minor.patch`; anything unparsable is ignored).
- Automatic checks never show an error; only a check the user started does.
- Development builds running from a `target` folder never replace themselves.
- All network and file work runs on one worker thread; the Settings thread
  only reads a status snapshot and sends commands.

## States and transitions
| State | Event | Next | User sees (Updates row) |
|---|---|---|---|
| Idle | Check pressed / auto tick | Checking | spinner "Checking…" (auto: no change until result) |
| Checking | newer release | Available | help "Venu X is ready to install. Venu restarts to finish."; primary "Update to X" + ghost "Release notes" |
| Checking | same or older | UpToDate | help "Venu V is the latest version."; "Check for updates" |
| Checking | error (manual) | Failed | warning help "Couldn't reach GitHub. Check your connection and try again."; "Try again" |
| Checking | error (auto) | previous state | nothing |
| Available | Update pressed | Downloading(%) | spinner "Downloading… N%" |
| Downloading | verified, applied | Restarting | spinner "Restarting…", then Venu exits and the new copy opens Settings |
| Downloading | digest mismatch / write error / spawn error | Failed (keeps offer) | warning text; "Try again" retries the install |
| Available (no usable asset, or dev build) | — | — | "Get X" opens the release page |
| any (Store build) | — | — | help "Venu updates through the Microsoft Store."; no button, no auto switch |

## Acceptance criteria
- AC-1 Given New View, when Preferences opens, then its first tab is General
  and the General tab shows an **Updates** row and a **Check automatically**
  switch. False at snapshot: no Updates row exists.
- AC-2 Given status Idle, when the row draws, then it shows "You have Venu
  0.8.0." and a "Check for updates" button; given Checking, the button reads
  "Checking…" with a spinner and is disabled.
- AC-3 Given latest release v0.9.0 and current 0.8.0, when a check finishes,
  then status is Available with the installer asset for an installed copy and
  the portable asset for a portable copy; the row shows "Update to 0.9.0" and
  the Preferences rail row has a dot.
- AC-4 Given a release JSON whose asset URL is outside the repo's download
  prefix, or whose digest is missing or not sha256, then the offer has no
  installable asset and the button reads "Get 0.9.0" (opens the page).
- AC-5 Given downloaded bytes whose SHA-256 differs from the digest, then no
  file in the install folder changes and status is Failed with "The download
  didn't match what GitHub published. Nothing was changed."
- AC-6 Given a portable copy at `dir\venu-0.8.0.exe`, when the update applies,
  then `dir\venu-0.8.0.exe` holds the new bytes, `dir\venu-0.8.0.exe.old`
  holds the old ones, and the next launch deletes the `.old` file.
- AC-7 Given an installed copy, when the update applies, then Venu saves its
  config, releases the single-instance mutex, starts
  `venu-setup-X.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS /VENURELAUNCH=1`
  and exits; the new installer's `[Run]` entry starts
  `{app}\venu.exe --settings --updated` only when `/VENURELAUNCH=1` is passed.
- AC-8 Given `--updated`, when another copy still holds the single-instance
  mutex, then the new copy waits up to 15 s for it instead of exiting.
- AC-9 Given Check automatically on, then a check runs 30 s after launch and
  again whenever 24 h have passed since the last check; off, no automatic
  request is made.
- AC-10 Given the Store build, the row shows the Store text and no buttons.

## Security checks
- [ ] Download URL prefix is enforced before any request (AC-4).
- [ ] SHA-256 compared before the install folder is touched (AC-5).
- [ ] The installer is launched from a path Venu created under `%TEMP%\venu-update`.
- [ ] No user data in requests: only `User-Agent: Venu/<version>`.

## Ordering contracts
Install: download into memory → hash and compare → (installer) write to
`%TEMP%\venu-update\<asset>` / (portable) write `<exe>.new` → (portable)
remove stale `<exe>.old`, rename `<exe>` → `<exe>.old`, rename `<exe>.new` →
`<exe>`; if the second rename fails, rename `.old` back and report → save
config → release mutex → spawn → `process::exit(0)`. If spawn fails, report
Failed and keep running (portable: the swap stays; the new exe runs next time).

## Signatures
- `src/updates.rs` (new): `pub enum InstallKind { Installer, Portable, Store }`,
  `pub struct Offer { version: String, page: String, asset: Option<Asset> }`,
  `pub struct Asset { name, url, size: u64, sha256: [u8; 32] }`,
  `pub enum Status { Idle, Checking, UpToDate, Available(Offer), Downloading(Offer, u8), Restarting, Failed { message: String, offer: Option<Offer> } }`,
  `pub fn start(config: Arc<RwLock<AppConfig>>)`, `pub fn status() -> Status`,
  `pub fn check_now()`, `pub fn install()`, `pub fn kind() -> InstallKind`,
  `pub fn clean_up_after_update()`, pure helpers `parse_version`,
  `is_newer`, `parse_latest`, `install_kind`, `sha256`, `swap_in_place`.
- `AppConfig.check_for_updates: bool` (`#[serde(default = "default_true")]`).
- `launch::waits_for_previous_copy(args) -> bool` for `--updated`.
- `main.rs`: `release_single_instance()`; `acquire_single_instance` closes its
  handle when the mutex already exists.

## Files
- May create or change: `src/updates.rs`, `src/main.rs`, `src/launch.rs`,
  `src/config.rs`, `src/gui/prefs_pages.rs`, `src/gui/controls.rs` (busy
  state on `Btn`), `src/gui/chrome.rs` (rail dot), `src/gui/navigation.rs`,
  `src/gui/sections.rs`, `src/gui/announcements.rs`,
  `src/gui/settings_tests.rs`, `packaging/venu.iss`, `Cargo.toml`,
  `PRIVACY.md`, `README.md`, `CHANGELOG.md`, `docs/DECISIONS.md`.
- Must not touch: release workflow asset names.

## Known pitfalls
- A secondary instance that keeps its mutex handle keeps the named mutex
  alive, so retrying `CreateMutexW` would never succeed — close it first.
- Inno `[Run]` entries with `skipifsilent` never run in a silent install.
- `GetBufferAsync(..).get()` has no timeout; poll `Status()` with a deadline
  and `Cancel()`.
- A running exe can be renamed but not deleted; delete `.old` on next launch.

## Test matrix
| AC or risk | Level | File | Scenario |
|---|---|---|---|
| AC-3, AC-4 | unit | `src/updates.rs` | parse_latest picks per kind; rejects foreign URL, missing/odd digest; older/equal not offered |
| version order | unit | `src/updates.rs` | 0.10.0 > 0.9.9, v-prefix, garbage ignored |
| AC-5 | unit | `src/updates.rs` | sha256 known vector; mismatch rejects before writing |
| AC-6 | unit | `src/updates.rs` | swap_in_place in a temp dir; stale `.old` replaced; cleanup removes `.old` |
| kind | unit | `src/updates.rs` | WindowsApps → Store; matching InstallLocation → Installer; else Portable |
| AC-8 | unit | `src/launch.rs` | `--updated` detected |
| AC-1, AC-2, AC-3, AC-10 | feature | `src/gui/settings_tests.rs` | General tab first; row texts per status; rail dot |

## Verification
`cargo fmt`, `cargo clippy --all-targets --locked -- -D warnings`,
`cargo test --locked --bin venu`, `cargo build --locked`.

## Manual checks
- Real check against GitHub from the running build (expect "latest version").
- Portable swap end to end from a copy outside `target` with a pretended old
  version (debug-only `VENU_PRETEND_VERSION`).
- The installer path needs a release built with the new `venu.iss`; it cannot
  be exercised until the next release. Unverified until then.

## Facts, decisions, assumptions
- Locked (owner, 2026-12-14): automatic check on by default with a switch;
  portable copies swap in place; checking and updating show an in-place
  spinner using existing components.
- Decision (implementer): Store copies show a Store note; dev builds under
  `target` never self-replace.
- Assumption: GitHub keeps returning `digest` for release assets.

## Open questions
None.

## Learnings
- Venu is a console-subsystem exe that calls `FreeConsole()` early, so the standard handles a child would inherit are stale numbers Windows may have reused (here, for the single-instance mutex). Spawning the new copy with inherited stdio failed or duplicated the wrong handle; pass `Stdio::null()` for all three.
- The single-instance lock must be released before the new copy starts, not after. Otherwise the new copy sees the old one, forwards a settings request and exits as a duplicate. The `--updated` launch also retries the lock for up to 15 s.
- Test copies need `Get-Process | Where-Object { $_.ProcessName -like 'venu*' }`: a renamed exe (`venu-0.7.0.exe`) has a different process name. Release `.exe` files from before this feature leave `<exe>.old` behind; only builds with `clean_up_after_update` remove it.

## Handoff retro
(Filled in after implementation.)
