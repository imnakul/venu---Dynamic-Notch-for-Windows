# Decisions

Trade-offs the owner decided, newest first. Each entry says what was chosen, what was rejected and why.

## 2026-12-29 — Less background processor use

- eframe is copied into `vendor/eframe` with one change: its event loop waits when the window due for a repaint is hidden. Rejected answering the hidden window’s paint requests from Venu, which would fight the event loop from outside, and upgrading egui, which is a much larger change. Check whether the copy is still needed at the next egui upgrade.
- The banner is scrolled by the desktop compositor (DirectComposition). The cost is a graphics device held while a banner is on. Drawing every frame stays as the fallback for PCs without one, phrases too long for one texture, and clickable banners with a see-through background.
- Settled moving text in the notch is scrolled the same way, in a small click-through window the notch owns. The faded ends are thin slices of falling opacity. Rejected Windows.UI.Composition, which can fade with a mask but ran 4% slow on a 120 Hz screen and does not report where the text is, so the text jumped when the notch took it back.
- A chosen frame rate below the screen’s is stepped by Venu, because the compositor only runs at the screen’s own rate.
- The Dock still re-reads its state every 850 ms while it is on. It covers many things Windows does not announce in one place, and the slow part already runs on another thread.

## 2026-12-24 — One look for the whole app

- The Dock, Control Center and menus take their accent and font from the notch. Rejected a separate accent and font for each, which meant three settings to keep matching by hand, and following the Windows accent, which would ignore a choice already made in Venu.
- Sizes, text strengths and parts shared by the glass surfaces live in `src/design.rs`. They are defaults only: the user’s own roundness, opacity and scale always win, and a roundness of 0 is square all the way in.
- An accent too dark to see on glass is lightened just enough to reach 4.5:1. The saved colour is not changed.
- See-through themes get a soft dark backing behind small text. Rejected a stronger tint over the whole panel, which would undo the transparency the user picked.
- Settings keeps its own accent, light and dark themes, and row layout. It shares only the sizes, corners and switch, because it is a window to read, not glass over the desktop.
- Switch Windows captions use the notch font, and fall back to Segoe UI for a title that font cannot spell. The choice is made per title, so one caption never mixes two fonts.
- A test fails when a Settings file uses a size outside the shared steps. Rejected a written rule alone, which is how the sizes drifted apart.

## 2026-12-24 — Windows draws the glass

- Put a click-through window holding Windows’ own live blur directly under each glass surface, and stop hiding Venu from screen capture. The surfaces keep their painting, input and drag and drop. See [the spec](specs/host-backdrop-glass.md) and `src/underlay.rs`.
- Rejected the spec’s first design, which split every surface into an input window and a composed picture. It needed a graphics device, per-frame uploads, click regions and device-loss recovery for the same result.
- Rejected the Magnification API, which can capture the screen without Venu in it. It crashed when its window was resized in our test, and WebRTC avoids it with several monitors for the same reason.
- Before Windows 11, keep the sampled blur and stay hidden from capture rather than lose the blur. With transparency effects off or energy saver on, use a solid fill.
- Accept Windows’ fixed blur strength. Frosted, Blurred and Acrylic differ only in tint, and the flash’s strength sets how much of the screen the blur covers.
- Add `windows-core` as a direct dependency. It was already built as part of `windows`, whose `implement` macro needs it by name.

## 2026-12-22 — Control Center settings

When the Control Center preview sits above its controls, scroll both together so the large drawer leaves every control reachable. Keep the title and notch recovery buttons fixed. The enlarged preview and side-by-side layout keep their existing space.

The sample Tray and Notifications lists take the wheel over the panel body while more rows are available. At either end the Settings page takes over. The arrows move one row at a time. Sample actions never reach real apps.

## 2026-12-22 — Direct app controls in Control Center and the Dock

- Supersedes the automatic Windows tray handoff from December 19. Keep the glass menu usable even when Explorer exposes no button. Ask for the app’s menu only when a live button is available and keep Open Windows tray explicit.
- Close window lets the app handle unsaved work or hide in the tray. Following feedback on 1289a18, End task immediately stops the verified process and any tray activity it owns, matching the Windows taskbar. Unsaved work can be lost. Avoid guessing across unrelated instances. Restart still asks for confirmation and waits for normal exit to prevent a second copy.
- Read CPU, memory and GPU once a second while the menu is open. No background polling. Updated 2026-12-24: count the app’s helper processes too, use private memory as Task Manager does, and leave out apps started from it that have their own window. See [Dock](specs/dock.md).

## 2026-12-21 — Feature previews in Settings

Show each feature on its own page, with the same scene and enlarge controls. Reuse the Dock’s resolved icons and clock. Use sample windows and sample alerts to keep desktop content private. Gestures and tab changes stay in the preview. See [preview scope](specs/settings-preview-real-painter.md).

## 2026-12-21 — Switch Windows and Dock ordering

Keep the larger center preview to make the selected window easy to recognize. Follow the pointer directly but require a deliberate crossing before changing the outline. When several wheel steps arrive together, keep the destination visible at the side so an early release selects the outlined app.

Use a delayed, optional hint to make the shortcut discoverable while leaving short key taps alone. Allow four backgrounds and keep live previews independent of the background. Keep Windows taskbar pins in sync and store custom order in Venu. Lock the Dock by default to avoid accidental drags and drops. Preserve separate pinned and running sections so moving an app never changes whether it is pinned.

## 2026-12-21 — Window Swipe controls and previews

- Keep only the enable switch under Preferences › Features. Put the gesture, key and sensitivity controls on a dedicated Window Swipe page alongside Dock, Banner and Flash.
- Adjust the input needed to change windows so people can slow down selection without adding a delay to the slide. Keep the previous speed at 100% and remember one value per gesture.
- Replace the side-button assignments and left drag with a held key plus mouse movement or scrolling. Default to Alt and leave normal clicks and Back and Forward navigation available.
- Center the current window, put the most recent one to its left and older ones to its right. Give the selected preview more space and the Settings accent border so the destination is clear before release.
- Track discovery separately so people who have seen Dock and Control Center still see the New badge for Window Swipe.

## 2026-12-20 — Window Swipe

- Keep the slide exclusive to a deliberate swipe. Ordinary Dock switches, Genie and Alt + Tab retain their current behavior.
- Offer Alt + left drag and either side button, preserving the two-button gesture over the notch. Enable independently in Preferences › Features.
- Freeze recent window order during a swipe. Include minimized windows and other screens. Preview on the starting screen and activate only on release, leaving each window on its own screen.

## 2026-12-19 — Tray app menus

- Keep the first right-click in Venu’s glass menu. Open app menu hands off to the app for commands it owns. Explorer may show the hidden icons during this step. If Venu cannot verify the target, leave selection to the user.
- Reuse Explorer’s live buttons without moving the pointer, guessing a click position or opening an app as a substitute for its menu.

## 2026-12-19 — Separate Control Center and update discovery

- Keep the Dock and Control Center switches independent. Open Control Center from Venu’s Windows tray menu without replacing the taskbar. With Control Center off the optional Dock clock still opens the Windows panels.
- Open What’s new once on first launch and each version change. Let a background sign-in defer this until Settings opens. Keep the first visit to Features and individual announcement reads independent so closing the panel never marks a card read.
- Park the Arc discussion in [Parked.md](../Parked.md).

## 2026-12-19 — Dock Control Center (docs/specs/dock.md)

- Use one glass drawer with direct entry to Controls, Tray or Notifications from the clock panel. Keep Windows available for unsupported devices, new network passwords and pairing.
- Show tray apps exposed by Explorer and let Explorer retain ownership of app menus. Taking over the shell can interfere with apps starting while the drawer is open. Dismissals affect Venu history only.

## 2026-12-19 — Genie restore and Dock fit (docs/specs/dock.md)

- Keep a memory-only picture of every window minimized through Venu (8 pictures, 32 MB) until it is restored or closed, and restore from it with a hold and a short fade into the real window. Without a picture, let Windows restore natively instead of capturing the restored window, which caught it blank and flashed. Follows Muelle (`apps/dock/src/flight.rs`: 4 snapshots, native restore without one, a held last frame) and macdockclone (`src/genie.rs`: 32 MB budget, 0.6 s wait, 50 ms paint, 120 ms fade). Rejected macdockclone's disk storage for privacy.
- Space around icons is a percentage of the Dock's height, so it works the same at every Dock size, and the Dock keeps its height while the icons resize. Rejected a pixel value because small Docks would lose their icons first.
- Space below the Dock at 0 means flush with the screen edge with square bottom corners. The default moves to 10 px to keep the earlier floating look.

## 2026-12-19 — Dock previews, spacing and menus (docs/specs/dock.md)

- Show every window of an app as a row of small previews; click one to switch. Keep the larger single preview for one window. Rejected a list of titles because it hides which window is which.
- Split the clock and tray size into Clock text and Tray icons (60–120%), carrying the old value into both.
- Add 0–24 px of space below the Dock and tray, reserved for maximized windows. Paint the reserved strip with the wallpaper (clean floor) instead of leaving the hidden taskbar's dark band.
- The Dock menu grows out of its icon and shrinks back into it; reduced motion fades only. The notch menu uses the same glass and grows from the click point.
- Drop the maximize and restore animation. Keeping it flashed because the window snaps before the overlay can start. The alternative, letting Windows animate maximize, would lose Genie on title-bar minimize; not chosen.

## 2026-12-19 — Dock motion and density (docs/specs/dock.md)

- Offer Instant, Quick Genie and MacDock Genie. Keep the fast version for frequent use and match MacDock’s longer timing for the full effect.
- Use one spacing preference across both panels. Resize tray icons and text together without changing the height of the glass. One 60–120% slider, 90% by default, because the clock read too large at full size.

## 2026-12-19 — Dock interaction (docs/specs/dock.md)

- Keep Restore and Minimize on left-click only. The context menu follows Settings motion and reduced motion. Keyboard actions skip added transitions.
- Match the separate tray to the actual Dock height. Offer optional window previews after hovering.

## 2026-12-18 — Windows taskbar replacement (docs/specs/dock.md)

- Hide the Windows taskbar even at the screen edge. Put Start first and keep system controls and a larger clock separate from the magnifying icons.
- Left-click acts on the app immediately. Access the glass menu only by right-clicking. This supersedes the original click assignment below.

## 2026-12-18 — Dock menus and glass (docs/specs/dock.md)

- Single-click opens app controls. Double-click preserves quick access to the original action. Recent files are read from Windows on demand.
- Keep icon backgrounds and Christmas snow optional. Use stationary snow to keep the Dock idle at rest.

## 2026-12-18 — Genie opening and resizing (docs/specs/dock.md)

- Opening starts at the matching icon for launches from Venu. Restoring also works from outside Venu where supported. Switching between visible windows stays immediate.
- Maximizing and leaving maximized view use the window’s current position so a visible window never jumps to the Dock. Both follow the existing Genie switch.

## 2026-12-18 — Dock integration (docs/specs/dock.md)

- Mirror Windows pins live alongside independently saved Venu pins. A taskbar change must leave local pins and separators intact.
- Include supported title bar and keyboard minimizes as well as Dock clicks. Scope animation changes to the window and keep recent images in memory only.
- Reserve space at the bottom through Windows so maximized windows can use the remaining area. Settings gets a separate Dock page alongside Banner and Flash.

## 2026-12-14 — Check for updates (spec: `docs/specs/update-check.md`)

- **Venu checks on its own, on by default, with a switch.** It checks 30 seconds after launch and then once a day; Preferences › General › Check automatically turns it off. A new version shows in the Updates row and as a dot on the Preferences rail item. Nothing installs until the user presses Update. Rejected: manual checks only (most users would never find new versions).
- **The portable copy swaps itself in place.** It downloads the new exe, renames the running file to `<name>.old`, moves the new file to the same path and restarts; the next launch deletes `.old`. The file keeps its name, so shortcuts and the startup entry keep working. Rejected: opening the GitHub page and leaving the swap to the user.
- **The installed copy runs the installer silently.** `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS /VENURELAUNCH=1`; `venu.iss` starts Venu again only when `VENURELAUNCH=1`, so normal installs behave as before. Needs the updated `venu.iss` in a published release before it works end to end.
- **Every download is checked against the SHA-256 digest GitHub publishes for the asset.** Assets without a digest, or from outside the repo's release download path, are never installed; the row offers the GitHub page instead.
- **Store builds never self-update.** The row says the Store handles updates and shows no buttons.
- **Restart order:** save settings, let go of the single-instance lock, start the new copy with no inherited standard handles, then exit. The new copy, launched with `--updated`, waits up to 15 seconds for the lock.
- **No new crates.** Uses WinRT `HttpClient` and `BCryptHash`, already reachable through `windows` 0.58.
