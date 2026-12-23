# Custom notification banner — spec
- Tier: complex · Snapshot: 1a2326e, 2026-12-24 (plus uncommitted Dock changes that this work does not touch)
- Status: parked by the owner. Written to be picked up later, so read **Test record** first: it is the evidence behind the design.
- Naming: in Venu, “Banner” already means the scrolling text around the screen edges (`Feature::Banner`, `cfg.overlay_enabled`). This feature is “Notification banner” in the UI and `toast_banner` in code.

## Goal and user story
As a Venu user, I want the notification pop-ups Windows shows for any app to appear where I choose, with Venu’s frame and an animation that matches the notch, and still work normally: click them, type a reply, press their buttons.

Venu does this from outside. It moves Windows’ own banner and animates a live picture of it. It never reads what a notification says, so it needs no permission and works in every version of Venu.

## Scope
- Six positions, four animations with a speed, a frame or glow, live settings, full restore.
- The primary flow: animate a live picture of the banner, then swap in the real one.
- A fallback flow (move and fade only) when the picture is not usable.
- A crash guard, so a Venu crash cannot leave notifications invisible.

## Out of scope
- Reading, storing or changing notification text. Nothing here may use `UserNotificationListener`.
- Restyling inside the banner: background, fonts, corner shape, buttons, true frosted glass. See **What is and is not possible**.
- The “Enhanced banner” drawn by Venu, and notification access for the GitHub version. See **Later**.
- Changing Windows notification settings (`ShowBanner`, Do Not Disturb, sounds) or loading code into Windows processes.
- Windows 10. Its banner window was not tested. Report the feature as unavailable there.

## Prerequisites
- Step 1 of the plan (the timing test) must pass before the primary flow is built. If it fails, build the fallback flow and report it.
- On-screen tests show windows and sample notifications. Tell the owner before each run and wait for a go-ahead. Windhawk’s “notifications-placement” mod or another banner mover must be off, and Do Not Disturb must be off.

## Current behavior
- Venu has no code that touches Windows’ banner. Its own notch alerts are separate: `src/notch/notify.rs` (webhook and optional listener), settings in `src/gui/notify_pages.rs`, config `NotificationConfig` at `src/config.rs:724`.
- The listener needs package identity (`native_notifications::has_package_identity`). This feature must not depend on it.
- Pieces to reuse:
  - `src/swipe/preview.rs:22-98`: live window pictures (DWM thumbnails) with an owning `Thumbnail` that unregisters on drop.
  - `src/dock/taskbar.rs:15-197`: `Guard`, `Saved` and `run_guard`. A small companion process restores Explorer’s window styles when a pipe closes or stalls for 6 s. The banner needs the same protection.
  - `src/main.rs:258`: where the companion’s command-line argument is handled.
  - `src/main.rs:183-255`: overlay thread and its managers. When nothing animates it sleeps `IDLE_POLL`, 32 ms (`src/main.rs:39`).
  - `src/underlay.rs`: Windows-drawn glass under a Venu surface, for the frame.
  - `src/gui/motion.rs:255` `system_reduced()` combined with `cfg.settings_window.reduce_motion`, as in `src/swipe/preview.rs:488`.
  - `src/notch/window.rs:224` `monitor_rects()`.

## What is and is not possible
| Wish | From outside, no permission | Evidence |
|---|---|---|
| Move the banner | Yes | Test 2 |
| Hide it, then show it | Yes, by whole-window opacity | Test 5 |
| Animate in and out | Yes, on a live picture | Test 5 |
| Frame or glow around it | Expected, not tested | — |
| Clicks, buttons, reply box | Expected, because the real banner is what the user touches. Not tested after a move | — |
| See-through banner | Whole banner only, so its text fades too. Partial values not tested | — |
| Frosted glass inside, new fonts or layout | No. Windows paints those inside its own process | — |
| Close button | Windows already draws one on hover | — |
| Add a reply box to a notification without one | No. The app that sent it has to support replies | Microsoft’s listener docs |

## Locked decisions
The owner locked these on 2026-12-24. Do not change them.
1. Animate a live picture of the real banner with a Venu frame or glow, then swap in the real banner. If that is not reliable, move and fade only.
2. Six positions: top or bottom, each left, center or right. Default: top center, under the notch.
3. Animations: Grow from the notch, Slide, Pop, Fade. Plus a speed. Leaving is the reverse of arriving.
4. Restore Windows’ banner when Venu exits or the feature is turned off.
5. With Windows animations off, use a simple fade.
6. When the notch is open, the banner sits below it.
7. Several banners move as one group.
8. The Enhanced banner is a later, optional feature with permission. Whenever a notification has a reply box, use Windows’ banner.
9. This spec is written now and built later.

## Proposed behavior and invariants
Terms: *host* is Windows’ banner window. *Stage* is Venu’s click-through window that shows the frame and the live picture. *Home* is the host’s rectangle before Venu touched it.

- I1. Venu never leaves the host hidden. Feature off, normal exit, panic, crash, kill or a stall all end with the original style, opacity and position.
- I2. The user only ever interacts with the real host. The stage never takes clicks, focus or keys.
- I3. When the primary flow fails at any point, the host becomes fully visible at the target within 150 ms. A missing effect is acceptable; a missing notification is not.
- I4. Venu acts only on a verified host: class `Windows.UI.Core.CoreWindow`, owned by `ShellExperienceHost.exe` in the current session, and matching the identification rule from step 1. Never on title alone.
- I5. Feature off means no hook, no companion, no window and no polling.
- I6. Nothing about a notification is read, logged or saved.
- I7. The host is never resized. Windows owns its size.

Position: `x` is the left margin, center or right margin of the notch’s monitor work area; `y` is a 12 px (scaled) margin from the top or bottom. At top center, `y` is the notch’s visible bottom plus 12 px, following it while it opens or closes. When the group is taller than the space available, clamp to the work area. All sizes scale with the monitor’s DPI.

Motion (My take, to be tuned by the owner on screen):

| Animation | Arriving | Leaving |
|---|---|---|
| Grow | From 30% size at the edge nearest the notch, opacity 5% to 100%. Tested shape: cubic ease-out, 0.4 s | Reverse |
| Slide | From just outside the nearest screen edge | Reverse |
| Pop | From 90% size around the center, with a slight overshoot (`Spring`, `src/notch/anim.rs`) | Reverse, no overshoot |
| Fade | Opacity only | Reverse |

Speed: Relaxed 0.55 s, Normal 0.4 s, Quick 0.22 s. Reduced motion: Fade at 0.12 s whatever is selected.

## States and transitions
| State | Event | Next | User sees |
|---|---|---|---|
| Off | Feature turned on, supported PC | Armed | Nothing |
| Armed (host saved, opacity 0, guard running) | Host uncloaked with height > 40 px | Placing | Nothing yet |
| Placing | Moved to target; size unchanged for 60 ms; picture has content | Entering | Nothing yet |
| Placing | No usable picture 150 ms after settling | Fallback | Real banner fades in at the target |
| Entering | Animation done | Live: host opacity 255, then stage hidden | Same pixels, now real |
| Entering | User points at the banner | Live at once | Real banner |
| Live | Host changes size (another banner joined or left) | Live, repositioned as a group | Group moves smoothly |
| Live | Host cloaked by Windows | Armed; host opacity 0 | See **Leaving** |
| Any but Off | Guard, hook or verification fails | Restoring, then Off for this session with a status message | Windows’ normal banner |
| Any but Off | Feature off or Venu exits | Restoring, then Off | Windows’ normal banner |
| Any | ShellExperienceHost restarts | Off, then Armed when a new host is verified | Windows’ banner until then |

### Leaving
Windows cloaks the host the moment it dismisses a banner, which stops the live picture. Untouched, there is no time to animate afterwards. In test 5 the exit was animated *before* the sample was dismissed.
- Step 1 must find out what is left to animate: whether the picture keeps its last frame after the host is cloaked, and whether any event comes before cloaking.
- If it keeps the last frame, animate that. If not, ship with an animated entrance and Windows’ own exit, and tell the owner that decision 3 is not fully met. Do not capture the banner’s pixels as a substitute without asking: that would copy notification content.

## Acceptance criteria
Unless noted, a 120 Hz, 100% scale Windows 11 PC, feature on, top center, Grow, Normal.
- AC-1. Given a sample notification, when it appears, then the host’s final rectangle is horizontally centered on the notch’s monitor and 12 px below the notch. Fails if it is off by more than 1 px.
- AC-2. Given the same, then a capture of the default corner taken every frame shows no banner pixels. Fails on a single visible frame. In test 2, without hiding first, the corner showed it for about 8 ms.
- AC-3. Given Entering completes, then captures one frame before and after the swap differ only within the frame’s edge. Fails if the content jumps, doubles or blinks.
- AC-4. Given the banner is live, when the user types in the reply box and presses Send, then the sending app receives that text.
- AC-5. Given the banner is live, when its body, button or close control is clicked, then the same thing happens as with the feature off.
- AC-6. Given each of the six positions, then the host’s final rectangle matches the pure placement function.
- AC-7. Given the feature is turned off with a banner on screen, then within 100 ms the host’s style, opacity and position equal the saved values.
- AC-8. Given Venu’s process is killed while Armed or Entering, then within 7 s the host is restored and the next notification appears normally.
- AC-9. Given the picture has no content, then the real banner is fully visible at the target no later than 150 ms after settling.
- AC-10. Given Windows animations are off or Venu’s Reduce motion is on, then there is only a fade of at most 0.12 s.
- AC-11. Given the notch opens while a banner is live, then the banner moves below it and never overlaps by more than one frame; it returns when the notch closes.
- AC-12. Given three notifications within one second, then all are reachable, in Windows’ order, and move as one group.
- AC-13. Given Windows mutes banners (Do Not Disturb or a full-screen app), then Venu shows nothing and stays Armed.
- AC-14. Given ShellExperienceHost is restarted, then the next notification is visible, and later ones use the feature again without restarting Venu.
- AC-15. Given the feature is off, then no hook, companion process or `VenuToastStage` window exists.
- AC-16. Given a PC where the host cannot be verified, then the switch is disabled with the explanation in **UI details**, and Windows’ banner is untouched.

## Security checks
- [ ] No call to `UserNotificationListener`, no UI Automation text reads and no screen capture in shipping code.
- [ ] Logs contain states, sizes and timings only.
- [ ] The host’s process path is inside the Windows directory and its name is exact before any style change.
- [ ] The companion accepts no input except heartbeats and acts only on a host it verifies itself.
- [ ] A normal-privilege process is enough. Do not request elevation.

## Ordering contracts
- **Arm:** verify host → save style, opacity and rectangle → start guard and wait for its acknowledgement → set opacity 0. Never hide before the guard has the saved state.
- **Enter:** host appears → move → wait for a stable size → check the picture → position stage → show stage → animate → host opacity 255 → wait one composed frame (`DwmFlush`) → hide stage. The tested order; reversing the last two blinks.
- **Generation counter:** every appearance increments it. Settle timers, picture checks and animation ends carry their number and are ignored if it is stale.
- **Out of order cases:**
  - A second banner arrives during Entering: finish at once to Live, then reposition as a group.
  - The host is cloaked during Entering: hide the stage and go to Armed.
  - The feature is turned off during Entering: restore the host first, then drop the picture and stage.
  - The host moves itself back (Windows re-lays it out): move it again, at most 5 times per appearance, then give up on moving and show it where it is.
  - The host handle dies: drop the picture and saved state; never write to a reused handle without verifying again.
- **Release:** restore host → unregister picture → destroy stage → stop hook → stop guard.

## Signatures
`src/toast_banner/mod.rs`
```rust
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Spot { TopLeft, #[default] TopCenter, TopRight, BottomLeft, BottomCenter, BottomRight }
pub enum Entrance { /* default */ Grow, Slide, Pop, Fade }
pub enum Speed { Relaxed, /* default */ Normal, Quick }
pub enum Edge { None, /* default */ Frame, Glow }

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config { pub enabled: bool, pub spot: Spot, pub entrance: Entrance, pub speed: Speed, pub edge: Edge }

pub enum Status { Off, Ready, Unsupported, Conflict, Stopped }
pub fn status() -> Status;            // read by Settings
#[derive(Default)] pub struct Manager;
impl Manager { pub fn tick(&mut self, cfg: &AppConfig, notch_bottom: Option<RECT>, dt: f32) -> bool; } // true while animating
pub fn run_guard();                   // `--toast-banner-guard`

// Pure, unit tested
fn target(spot: Spot, size: SIZE, work: RECT, notch: Option<RECT>, scale: f32) -> POINT;
fn frame_at(entrance: Entrance, t: f32, size: SIZE, spot: Spot) -> (RECT, u8);
fn step(state: State, event: Event) -> (State, Vec<Action>);
```
`AppConfig` gains `#[serde(default)] pub toast_banner: crate::toast_banner::Config`. Off by default, so older files load unchanged.

## Files
- May create: `src/toast_banner/{mod,host,stage,guard}.rs`.
- May change: `src/main.rs` (manager, companion argument), `src/config.rs`, `src/gui/notify_pages.rs`, `src/gui/navigation.rs`, `src/gui/sections.rs`, `src/gui/mod.rs`, `src/gui/settings_tests.rs`, `src/notch/window.rs` (expose the visible notch rectangle only), `CHANGELOG.md`, `src/gui/announcements.rs` (`UNRELEASED` only), `docs/DECISIONS.md`, this folder’s `SPECS.md`. A shared guard may be extracted from `src/dock/taskbar.rs` if its behavior and tests stay the same.
- Must not touch: `src/native_notifications.rs`, `src/notch/notify.rs`, `NotificationConfig`, published `RELEASES`, the logo and icons.

## Implementation plan
1. **Timing test, outside the app.** Start from the appendix. Each run under a minute. Answer:
   a. Why tests 3 and 4 gave an empty picture and test 5 did not (see **Test record**). Vary one thing at a time: when the picture is registered, when its properties are first set, whether the host has moved, whether it is on screen.
   b. The earliest moment after settling that the picture has content. Test 5 waited about 2.5 s after sending, which is too long to ship. Target: 100 ms.
   c. How the host is told about: `SetWinEventHook` for uncloak, location and create events from ShellExperienceHost, compared with polling. 32 ms idle polling alone cannot meet AC-2.
   d. How to identify the host in every Windows language. The title “New notification” is likely translated.
   e. What remains of the picture after cloaking (see **Leaving**).
   f. Typing, clicking and hovering in a moved banner, and with opacity 255 but `WS_EX_LAYERED` still set.
   Check: a results table added to this spec. Stop and report if (b) or (f) fails.
2. **Pure core:** `target`, `frame_at`, `step` and config. Check: unit tests pass.
3. **Host and guard:** verify, save, hide, move, restore, companion. Check: AC-7, AC-8 and AC-14 on screen with no animation yet.
4. **Fallback flow:** move and fade. This is shippable on its own. Check: AC-1, 4, 5, 6, 9, 10, 13.
5. **Stage and primary flow:** picture, frame, four animations. Check: AC-2, AC-3.
6. **Notch and groups.** Check: AC-11, AC-12.
7. **Settings, announcement, changelog, decision entry.** Check: AC-15, AC-16 and the settings tests.
8. Full verification below.

## Known pitfalls
- Keeping the host at opacity 0 while waiting is what prevents the corner flash, and it is also the biggest risk: without the guard, a crash makes every notification invisible.
- A layered style set by someone else must be preserved exactly. Save style and layered attributes separately, as `Saved` in `src/dock/taskbar.rs` does.
- The host always reports visible. Use the cloaked attribute (`DWMWA_CLOAKED`; idle value 2) plus height.
- The host first appears at its corner, sometimes with a partial height, then settles. Do not measure on the first event.
- Read the size each time. 396×219 was one sample at 100% scale, not a constant.
- A thumbnail’s picture is composited by Windows above the stage’s own drawing. A frame has to sit around it, not over it.
- In test 5 the picture was slightly see-through over the stage’s backing color and covered 74% of the rectangle, because the host includes transparent margins. The frame must follow the visible card, not the window rectangle.
- Full-screen capture tools make Windows mute banners. A muted run says nothing about the code; check the state first.
- A stuck ShellExperienceHost draws no banners at all, with or without Venu. Do not restart it from Venu.
- TopNotify is GPL-3.0. Its approach was studied; do not copy its code.
- Another mover (TopNotify, the Windhawk mod) will fight over the position. The five-move limit turns that into `Status::Conflict`.

## UI details
Place in Settings › Notch › Notifications, General tab, directly above “Windows notifications”. Control ID `notifications.banner`. Use `ui.toggle`, `controls::choice` and the tokens in [DESIGN.md](../DESIGN.md).
- Title: “Notification banner”
- Switch: “Move and animate Windows notifications”
- Help: “Shows pop-ups from every app where you choose, with Venu’s animation. Venu never reads them.”
- Rows, shown only when on: “Position” (six-spot picker with names, keyboard reachable), “Animation” (Grow from the notch, Slide, Pop, Fade), “Speed” (Relaxed, Normal, Quick), “Edge” (None, Frame, Glow)
- Button: “Show a sample”. Disabled while Windows is muting banners, with “Windows is hiding notifications right now. Check Do Not Disturb.”
- Unsupported: “This version of Windows doesn’t let Venu move notifications.”
- Conflict: “Another app is also moving notifications. Turn it off, then switch this back on.”
- Stopped: “Something went wrong, so Windows is showing notifications as usual. Switch this off and on to try again.”
- With Reduce motion on, keep the choice but add: “Reduce motion is on, so banners fade.”
- Announcement: ID `notification-banner`, title “Put notifications where you want them”, target `notifications.banner`.

## Skills to load
`desktop-app`, `frontend-ui`, `testing`.

## Testing seam
`step(state, event)` with recorded actions: the whole lifecycle, including out-of-order events, without Windows. On-screen behavior uses ignored probes, as with `glass_is_in_screenshots`, against a test window that Venu’s tests own before the real host.

## Test matrix
| AC or risk | Level | File | Scenario |
|---|---|---|---|
| AC-1, 6 | Unit | `src/toast_banner/mod.rs` | Six spots, notch open and closed, 100/150/200%, monitor with negative coordinates, oversized group |
| AC-3 order | Unit | same | Entering ends: opacity action comes before hide action |
| AC-7, 9 | Unit | same | Off or no picture from every state always emits a restore or full opacity |
| Stale events | Unit | same | Old generation’s settle and end events do nothing |
| Second banner, cloak and host death while Entering | Unit | same | Expected next state and actions |
| AC-10 | Unit | same | Reduced motion gives a fade of at most 0.12 s for all four animations |
| Animation ends | Unit | same | `frame_at(1.0)` is exactly the full rectangle at 255 |
| Move limit | Unit | same | Sixth move gives Conflict |
| Restore | Ignored probe on a test window | `src/toast_banner/host.rs` | Layered and non-layered originals both come back exactly |
| AC-8 | Ignored probe | `src/toast_banner/guard.rs` | Pipe closed and heartbeat stalled |
| AC-15, 16 | Unit | `src/gui/settings_tests.rs` | Off, on, unsupported, conflict and stopped rows |
| Older config | Unit | `src/config.rs` | File without the field loads as off |
| AC-2, 4, 5, 11–14 | Manual | — | See below |

## Verification
- `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked --bin venu`, `cargo build --locked`.
- A running Venu locks `target\debug\venu.exe`. Use a separate `CARGO_TARGET_DIR` whose last folder is named `target`; otherwise a settings test that looks for `target\debug` fails.
- Later: `tests/startup_smoke.rs` with Venu closed, a release build.

## Manual checks
- Reply, buttons, close, hover to keep open, and swipe to dismiss, in at least two real apps.
- Two monitors with different scales; the notch on the second one.
- Exclusive full-screen game; Do Not Disturb; energy saver; light and dark mode; high contrast.
- Narrator announces the banner as usual, and Win + Shift + V still focuses it.
- Kill Venu from Task Manager in each state.
- CPU while Armed and idle for one minute is no higher than with the feature off.

## Test record (2026-12-24)
PC: Windows 11 build 26300, one 2560×1440 120 Hz monitor at 100% scale. A small separate program sent silent samples through the PowerShell app ID, each with a title, text, a reply box and a Send button. No Venu code was involved.

### Before the test: why no banners appeared
1. Pop-ups were switched off for 94 apps (`ShowBanner = 0`). The list matched GlassDock’s own hidden list and its install time. Venu never wrote those values. All 94 were restored, with the previous state saved to a file first.
2. ShellExperienceHost, running for days, then drew no banners at all until it was restarted with the owner’s approval.
3. Do Not Disturb was scheduled 11 PM–7 AM. A full-screen capture window also muted banners. The test read the state from an undocumented Windows value (`NtQueryWnfStateData`, `0x0D83063EA3BF1C75`: 0 allowed, 1 and 2 muted). Fine for a test; do not ship it without a fallback.

### Runs
| Run | Result |
|---|---|
| 1 | Stopped: no banner, before the restart above |
| 2 | Timed out: banners were muted |
| 3 | Partial: 1 and 2 worked, 3–5 were muted and prove nothing |
| 4 | Valid: never muted, exit code 0. Details below |

### Run 4
Host found by class `Windows.UI.Core.CoreWindow` and title “New notification”. Idle: 2164,1388–2560,1388 (zero height), extended style `0x200008` (not layered), cloaked 2.

| Test | What happened |
|---|---|
| 1 Untouched | Uncloaked at 271 ms. Full 396×219 at 2164,1169 at 397 ms. Left by itself at 6880 ms |
| 2 Moved to top center | Appeared in the corner at 335 ms, at 1082,80 by 343 ms after 2 moves. Windows did not move it back during 3 s. After dismissal it returned to its idle place by itself |
| 3 Picture with host at opacity 0 | Opacity accepted. Host appeared at 346 ms and stayed in the corner. Picture size 0×0 throughout, nothing drawn |
| 4 Picture with host off screen | Host moved to -5000,80 at 347 ms. Picture size 0×0 throughout, nothing drawn |
| 5 Full effect | Opacity 0 beforehand. Appeared 337 ms, moved 345 ms, settled 404 ms. Grow: 50 frames in 0.4 s. Picture correct. Real banner swapped in at the same rectangle. Shrink: 50 frames in 0.4 s, then dismissed. Style and position restored |

Why 3 and 4 failed is not proven. In all three tests the picture was registered right after sending, before the banner was drawn, so early registration alone does not explain it. In 3 and 4 the stage was shown and the picture’s properties were set every frame from the start. In 5 both first happened about 2.5 s after sending, with the host already drawn at its target. Test 5 did not log the picture’s size.

### Not tested
Typing or clicking after a move or swap; partial opacity on the real banner; Venu’s frame or glow; the other five positions; Slide, Pop and Fade; several banners; other monitors and scales; exclusive full screen; other Windows versions and languages; restore after a crash; a real exit animation after Windows dismisses a banner.

### Research
- [TopNotify](https://github.com/SamsidParty/TopNotify) moves and fades the Windows banner from outside, which supports this approach. GPL-3.0.
- The [Windhawk placement mod](https://github.com/ramensoftware/windhawk-mods/blob/main/mods/notifications-placement.wh.cpp) works by loading code into the Windows process. Rejected: riskier, and it can break with Windows updates.
- [Microsoft’s listener docs](https://learn.microsoft.com/en-us/windows/apps/develop/notifications/app-notifications/notification-listener) cover reading and removing notifications with the user’s permission. They show no way to send a reply for another app.
- [Package identity for unpackaged apps](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/grant-identity-to-nonpackaged-apps) is the possible route to notification access in the GitHub version.

## Later (not part of this work)
- **Enhanced banner:** drawn by Venu with full glass, its own fonts and a close button. Needs package identity and the user’s permission to read notifications. Use Windows’ banner whenever there is a reply box.
- **Store and GitHub versions:** the Notification banner in this spec is the same in both. Reading notifications works today only in the Store version. The GitHub version would need a signed identity package trusted on the PC. Unconfirmed: whether SignPath can sign that package type, and whether listener permission works with it. See [store packaging](../store-packaging.md) and [code signing](../code-signing.md).

## Facts, decisions, assumptions
- **Facts:** everything in Test record and the `file:line` references.
- **Locked decisions:** listed above.
- **Decisions by the spec writer, open to change by the owner:** off by default; 12 px gap; the three speeds; settings placement and copy; five-move limit; 150 ms fallback; Windows 11 only.
- **Assumptions to check in step 1:** the picture is ready soon after settling; window events arrive early enough; a moved banner still takes input; the host can be identified without its title.

## Open questions
None block step 1. After it, the owner may need to choose:
1. If Windows’ dismissal cannot be animated, accept an animated entrance with Windows’ own exit?
2. If the picture needs longer than 100 ms, prefer a slower entrance or the simpler move and fade?

## Implementer report format
Per AC: done / partial / not done with file:line or test name · step 1 results table · deviations · open questions · checks run with results · files changed · learnings (max 3).

## Learnings
(Filled in by the implementer.)

## Handoff retro
(Filled in after implementation.)

## Appendix: test program
The exact program behind run 4, for a separate throwaway crate. It writes screenshots of the banner area to its working folder; delete them afterwards.

`Cargo.toml`
```toml
[package]
name = "venu-banner-test"
version = "0.0.0"
edition = "2021"
[dependencies]
windows = { version = "0.58", features = ["Data_Xml_Dom","UI_Notifications","Foundation","Win32_Foundation","Win32_Graphics_Dwm","Win32_Graphics_Gdi","Win32_UI_WindowsAndMessaging","Win32_UI_HiDpi","Win32_System_LibraryLoader","Win32_System_Registry","Win32_System_WinRT"] }
[workspace]
```

`src/main.rs`
```rust
use std::{ffi::c_void, thread::sleep, time::{Duration, Instant}};
use windows::{core::*, Data::Xml::Dom::XmlDocument, UI::Notifications::*,
    Win32::{Foundation::*, Graphics::{Dwm::*, Gdi::*}, System::{LibraryLoader::*, Registry::*, WinRT::*},
    UI::{HiDpi::*, WindowsAndMessaging::*}}};

#[link(name = "ntdll")]
extern "system" { fn NtQueryWnfStateData(n: *const u64, t: *const c_void, s: *const c_void, c: *mut u32, b: *mut u8, z: *mut u32) -> i32; }

fn quiet() -> i32 {
    let (n, mut c, mut b, mut z) = (0x0D83063EA3BF1C75u64, 0u32, [0u8; 64], 64u32);
    let r = unsafe { NtQueryWnfStateData(&n, std::ptr::null(), std::ptr::null(), &mut c, b.as_mut_ptr(), &mut z) };
    if r != 0 { return -1; }
    i32::from_le_bytes([b[0], b[1], b[2], b[3]])
}
fn mod_on() -> bool {
    // Windhawk is stopped and not loaded into the banner process, checked 24 Dec.
    if std::env::args().any(|a| a == "--no-mod") { return false; }
    let (mut v, mut z) = (0u32, 4u32);
    let r = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, w!("SOFTWARE\\Windhawk\\Engine\\Mods\\notifications-placement"), w!("Disabled"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as *mut c_void), Some(&mut z)) };
    r.is_ok() && v == 0
}
fn rect(h: HWND) -> RECT { let mut r = RECT::default(); unsafe { let _ = GetWindowRect(h, &mut r); } r }
fn cloaked(h: HWND) -> u32 { let mut v = 0u32; unsafe { let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut v as *mut _ as *mut c_void, 4); } v }
fn pump() { unsafe { let mut m = MSG::default(); while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); } let _ = DwmFlush(); } }
fn move_to(h: HWND, x: i32, y: i32) -> bool { unsafe { SetWindowPos(h, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE).is_ok() } }

/// Puts the Windows banner window back as it was, whatever happens.
struct Banner { h: HWND, ex: isize, home: RECT }
impl Banner {
    fn alpha(&self, a: u8) -> bool { unsafe {
        SetWindowLongPtrW(self.h, GWL_EXSTYLE, self.ex | WS_EX_LAYERED.0 as isize);
        SetLayeredWindowAttributes(self.h, COLORREF(0), a, LWA_ALPHA).is_ok()
    } }
    fn restore(&self) { unsafe {
        let _ = SetLayeredWindowAttributes(self.h, COLORREF(0), 255, LWA_ALPHA);
        SetWindowLongPtrW(self.h, GWL_EXSTYLE, self.ex);
        move_to(self.h, self.home.left, self.home.top);
    } }
}
impl Drop for Banner { fn drop(&mut self) { self.restore(); println!("restored: style {:x} rect {:?}", unsafe { GetWindowLongPtrW(self.h, GWL_EXSTYLE) }, rect(self.h)); } }

fn toast(n: &ToastNotifier, title: &str) -> Result<ToastNotification> {
    let x = XmlDocument::new()?;
    x.LoadXml(&HSTRING::from(format!("<toast><visual><binding template='ToastGeneric'><text>{title}</text><text>Sample from the Venu banner test. It goes away by itself.</text></binding></visual><actions><input id='r' type='text' placeHolderContent='Reply'/><action content='Send' arguments='s' activationType='background' hint-inputId='r'/></actions><audio silent='true'/></toast>")))?;
    let t = ToastNotification::CreateToastNotification(&x)?;
    t.SetTag(h!("sample"))?; t.SetGroup(h!("venu-banner-test"))?;
    n.Show(&t)?; Ok(t)
}
fn grab(r: RECT, name: &str) {
    unsafe {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if w <= 0 || h <= 0 { println!("  {name}: empty"); return; }
        let s = GetDC(None); let d = CreateCompatibleDC(s); let b = CreateCompatibleBitmap(s, w, h); let o = SelectObject(d, b);
        let ok = BitBlt(d, 0, 0, w, h, s, r.left, r.top, SRCCOPY).is_ok();
        let mut i = BITMAPINFO::default();
        i.bmiHeader = BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: h, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut p = vec![0u8; (w * h * 4) as usize];
        SelectObject(d, o);
        GetDIBits(s, b, 0, h as u32, Some(p.as_mut_ptr() as *mut c_void), &mut i, DIB_RGB_COLORS);
        // Share of pixels that are not the test window's magenta-ish backing.
        let n = p.chunks(4).filter(|c| !(c[2] > 90 && c[1] < 20 && c[0] > 90)).count();
        println!("  {name}: captured {ok}, {w}x{h}, picture covers {:.0}%", 100.0 * n as f32 / (w * h) as f32);
        let mut f = vec![b'B', b'M']; f.extend((54 + p.len() as u32).to_le_bytes()); f.extend([0; 4]); f.extend(54u32.to_le_bytes());
        f.extend(std::slice::from_raw_parts(&i.bmiHeader as *const _ as *const u8, 40)); f.extend(p);
        let _ = std::fs::write(format!("{name}.bmp"), f);
        let _ = DeleteObject(b); let _ = DeleteDC(d); ReleaseDC(None, s);
    }
}
/// Logs every change of the banner window for a while; `each` runs once per frame.
fn watch(h: HWND, ms: u64, t0: Instant, mut each: impl FnMut(Duration, RECT)) {
    let start = Instant::now(); let mut q = 0; let mut last = (RECT::default(), 99u32, false); let mut lines = 0;
    while start.elapsed() < Duration::from_millis(ms) {
        pump();
        let now = (rect(h), cloaked(h), unsafe { IsWindowVisible(h).as_bool() });
        if now != last { lines += 1; if lines < 40 { println!("  {:>5} ms rect {},{} {},{} cloaked {} visible {}", t0.elapsed().as_millis(), now.0.left, now.0.top, now.0.right, now.0.bottom, now.1, now.2); } last = now; }
        let nq = quiet(); if nq != q { q = nq; let mut c = [0u16; 64]; let fg = unsafe { GetForegroundWindow() }; let l = unsafe { GetClassNameW(fg, &mut c) } as usize; println!("  {:>5} ms MUTED STATE NOW {} front {} {:?}", t0.elapsed().as_millis(), q, String::from_utf16_lossy(&c[..l]), rect(fg)); }
        each(start.elapsed(), now.0);
    }
    if lines >= 40 { println!("  ({lines} changes in all)"); }
}
struct Pic(isize);
impl Pic {
    fn new(dst: HWND, src: HWND) -> Result<Self> { Ok(Self(unsafe { DwmRegisterThumbnail(dst, src)? })) }
    fn size(&self) -> SIZE { unsafe { DwmQueryThumbnailSourceSize(self.0).unwrap_or_default() } }
    fn show(&self, r: RECT, a: u8) -> bool { unsafe { DwmUpdateThumbnailProperties(self.0, &DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY, rcDestination: r, opacity: a, fVisible: true.into(), ..Default::default() }).is_ok() } }
}
impl Drop for Pic { fn drop(&mut self) { unsafe { let _ = DwmUnregisterThumbnail(self.0); } } }
unsafe extern "system" fn wp(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { DefWindowProcW(h, m, w, l) }

fn main() -> Result<()> { unsafe {
    let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let _ = RoInitialize(RO_INIT_MULTITHREADED);
    let wait = Instant::now();
    println!("waiting: quiet {} mod_on {}", quiet(), mod_on());
    if std::env::args().any(|a| a == "--check") { return Ok(()); }
    let mut good = 0;
    while good < 5 {
        if wait.elapsed() > Duration::from_secs(1500) { println!("TIMED OUT waiting: quiet {} mod_on {}", quiet(), mod_on()); return Ok(()); }
        good = if quiet() == 0 && !mod_on() { good + 1 } else { 0 };
        sleep(Duration::from_secs(1));
    }
    println!("ready after {} s", wait.elapsed().as_secs());
    let h = FindWindowExW(None, None, w!("Windows.UI.Core.CoreWindow"), w!("New notification"))?;
    let b = Banner { h, ex: GetWindowLongPtrW(h, GWL_EXSTYLE), home: rect(h) };
    println!("banner window {:?} style {:x} idle {:?} dpi {}", h.0, b.ex, b.home, GetDpiForWindow(h));
    let (sw, inst) = (GetSystemMetrics(SM_CXSCREEN), GetModuleHandleW(None)?);
    let wc = WNDCLASSW { lpfnWndProc: Some(wp), hInstance: inst.into(), lpszClassName: w!("VenuBannerTest"), hbrBackground: CreateSolidBrush(COLORREF(0x00780078)), ..Default::default() };
    RegisterClassW(&wc);
    let id = ToastNotificationManager::CreateToastNotifierWithId(h!("{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe"))?;
    println!("sender setting {:?}", id.Setting());

    println!("1 untouched, leaves by itself");
    let t0 = Instant::now(); let _t = toast(&id, "1 of 5: untouched")?;
    let mut full = RECT::default();
    let mut shot = false; let hm = b.home;
    watch(h, 8500, t0, |e, r| { if r.bottom - r.top > full.bottom - full.top { full = r; }
        if e.as_millis() > 2500 && !shot { shot = true; grab(RECT { left: hm.right - 400, top: hm.bottom - 260, right: hm.right, bottom: hm.bottom }, "1-corner"); } });
    let (fw, fh) = (full.right - full.left, full.bottom - full.top);
    println!("  full size {fw}x{fh}");
    if fh < 80 { println!("no banner appeared; stopping"); return Ok(()); }

    println!("2 moved to top centre");
    let (x, y) = ((sw - fw) / 2, 80); let mut moves = 0;
    let t0 = Instant::now(); let t = toast(&id, "2 of 5: moved")?; let mut shot = false;
    watch(h, 3000, t0, |e, r| { if r.bottom > r.top && (r.left != x || r.top != y) { moves += 1; move_to(h, x, y); } if e.as_millis() > 2000 && !shot { shot = true; grab(rect(h), "2-moved"); } });
    println!("  moves needed {moves}"); id.Hide(&t)?; watch(h, 1200, t0, |_, _| {});

    let win = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT, w!("VenuBannerTest"), w!("Venu banner test"), WS_POPUP, x, y, fw, fh, None, None, inst, None)?;
    let whole = RECT { left: 0, top: 0, right: fw, bottom: fh };
    let mine = RECT { left: x, top: y, right: x + fw, bottom: y + fh };
    for (n, name, off) in [(3, "3-picture-while-see-through", false), (4, "4-picture-while-off-screen", true)] {
        println!("{name}");
        if !off { println!("  alpha 0 accepted {}", b.alpha(0)); }
        let t0 = Instant::now(); let t = toast(&id, &format!("{n} of 5: picture only"))?;
        let p = Pic::new(win, h); println!("  picture registered {:?}", p.as_ref().map(|p| p.size()));
        let _ = ShowWindow(win, SW_SHOWNOACTIVATE); let mut shot = false;
        watch(h, 2600, t0, |e, r| {
            if off && r.bottom > r.top && r.left > -4000 { move_to(h, -5000, 80); }
            if let Ok(p) = &p { let s = p.size(); p.show(if s.cy > 40 { RECT { bottom: s.cy.min(fh), ..whole } } else { whole }, 255); }
            if e.as_millis() > 1800 && !shot { shot = true; grab(mine, name); }
        });
        if let Ok(p) = &p { println!("  source size {:?}", p.size()); }
        id.Hide(&t)?; watch(h, 1000, t0, |_, _| {}); let _ = ShowWindow(win, SW_HIDE); drop(p); b.restore();
    }

    println!("5 full effect: grow, swap to the real one, shrink");
    b.alpha(0); let t0 = Instant::now(); let t = toast(&id, "5 of 5: full effect")?;
    let p = Pic::new(win, h)?; let mut settled = None; let mut lastr = RECT::default(); let mut since = Instant::now();
    watch(h, 2500, t0, |_, r| { if r.bottom - r.top > 40 { if (r.left, r.top) != (x, y) { move_to(h, x, y); } let q = rect(h); if q != lastr { lastr = q; since = Instant::now(); } else if settled.is_none() && since.elapsed().as_millis() > 60 { settled = Some(t0.elapsed().as_millis()); } } });
    println!("  banner window settled at {settled:?} ms");
    let anim = |up: bool| { let a = Instant::now(); let mut frames = 0; loop {
        let k = (a.elapsed().as_secs_f32() / 0.4).min(1.0); let e = 1.0 - (1.0 - k).powi(3); let v = if up { e } else { 1.0 - e };
        let (w, g) = ((fw as f32 * (0.3 + 0.7 * v)) as i32, (fh as f32 * (0.3 + 0.7 * v)) as i32);
        p.show(RECT { left: (fw - w) / 2, top: 0, right: (fw + w) / 2, bottom: g }, (255.0 * v.max(0.05)) as u8);
        pump(); frames += 1; if k >= 1.0 { return frames; } } };
    p.show(RECT { left: fw / 3, top: 0, right: fw * 2 / 3, bottom: fh / 3 }, 10); let _ = ShowWindow(win, SW_SHOWNOACTIVATE);
    println!("  grow frames {}", anim(true)); grab(mine, "5a-before-swap");
    b.alpha(255); let _ = ShowWindow(win, SW_HIDE); pump(); pump(); grab(rect(h), "5b-real-after-swap"); println!("  real banner at {:?}", rect(h));
    watch(h, 900, t0, |_, _| {});
    p.show(whole, 255); let _ = ShowWindow(win, SW_SHOWNOACTIVATE); pump(); b.alpha(0); pump(); grab(mine, "5c-before-shrink");
    println!("  shrink frames {}", anim(false)); let _ = ShowWindow(win, SW_HIDE);
    id.Hide(&t)?; watch(h, 1200, t0, |_, _| {});
    let _ = ToastNotificationManager::History()?.RemoveGroupedTagWithId(h!("sample"), h!("venu-banner-test"), h!("{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe"));
    let _ = DestroyWindow(win); println!("done"); Ok(())
} }

```
