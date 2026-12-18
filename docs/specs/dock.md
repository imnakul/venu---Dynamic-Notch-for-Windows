# Venu Dock

## Behaviour

Turn on Dock in Preferences › Features and use the dedicated Dock page for settings. Reserve the resting height through the Windows appbar API. Hover may extend above that strip. The Dock follows the notch monitor, sits at the bottom of its work area and leaves Windows in charge of its own taskbar. No menu bar. A separate transparent frame tracks Explorer's notification area when present. It accepts no clicks, reads no tray content and disappears when the tray hides.

Keep pins and user separators in order. Persist file paths, shortcuts, folders and separators in Venu preferences. Mirror Windows pins in taskbar order after Venu pins, matching duplicates. Windows unpinning must never remove local pins. Keep in Venu is available on the Dock menu and in Dock › Pinned items. Save a separate copy of Windows shortcuts, preserving their arguments without overwriting a same-named pin. Drag in from Explorer, use the file or folder pickers or pin an open app from its menu. Right-click to add a divider. Drag to reorder within the pinned area. List unpinned running apps once per executable after an automatic divider. Dots identify running apps. Use a window submenu list for apps with multiple windows.

Adjacent icons share the gap at its actual midpoint. Use the drawn slots for hover, press and release. Exclude deliberate dividers from launch. Windows opens files or folders with the configured handler. A click focuses, minimizes or restores an app. Genie bends a captured window into its app icon for Dock clicks and supported title bar or keyboard minimizations. Prepare one foreground image in memory. Keep transitions scoped to individual windows. Reverse from the last available image when possible. Protected, unsupported, slow or missing images fall back to Windows. Skip protected or unavailable content. Never change global animation preferences.

## Cost and verification

Reuse Venu's frame scheduling and screen selection. Stop drawing settled frames. Read windows and icons outside the drawing loop. Use a bounded snapshot and release temporary animation resources. Keep all window images in memory and clear the last capture after one minute or earlier on restore, deactivation or close.

Run cargo test --release --locked --bin venu. Run `cargo test --release --locked --bin venu dock:: -- --ignored --nocapture --test-threads=1` on an interactive Windows desktop. This reads current pins, briefly reserves and releases a strip on the primary monitor and exercises Genie against a disposable offscreen window. For only the performance check run `cargo test --release --locked --bin venu dock_probe -- --ignored --nocapture`. The probe uses native icon loading, uploads an off-screen Dock and tray, draws a sample graphics mesh, and checks app detection. It writes preview PNGs into the Windows temporary directory. It measures drawing cost, not physical display presentation. Verify real window focus, pinning across restart, a hidden and visible Windows taskbar and multiple screens separately.

References include MacDock src/dock.rs for interaction and src/genie_gpu.rs for the graphics renderer and src/taskbar_pins.rs for reading Explorer’s pin list. See THIRD_PARTY_NOTICES.md for the MIT notice.
