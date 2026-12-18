# Venu Dock

## Behaviour

Turn on Dock in Preferences › Features. The Dock follows the notch monitor, sits at the bottom of its work area and leaves Windows in charge of its own taskbar. No menu bar. A separate transparent frame tracks Explorer's notification area when present. It accepts no clicks, reads no tray content and disappears when the tray hides.

Keep pins and user separators in order. Persist file paths, shortcuts, folders and separators in Venu preferences. Start with Explorer. Drag in from Explorer, use the file or folder pickers or pin an open app from its menu. Right-click to add a divider. Drag to reorder within the pinned area. List unpinned running apps once per executable after an automatic divider. Dots identify running apps. Use a window submenu list for apps with multiple windows.

Adjacent icons share the gap at its actual midpoint. Use the drawn slots for hover, press and release. Exclude deliberate dividers from launch. Windows opens files or folders with the configured handler. A click focuses, minimizes or restores an app. Genie bends a captured window into the app's icon. Reverse from the last available image when possible. Protected, unsupported, slow or missing images fall back to Windows. No continuous capture of apps.

## Cost and verification

Reuse Venu's frame scheduling and screen selection. Stop drawing settled frames. Read windows and icons outside the drawing loop. Use a bounded snapshot and release temporary animation resources. Keep all window images in memory and clear the last capture after one minute or earlier on restore, deactivation or close.

Run cargo test --release --locked --bin venu. For the desktop-only performance check run cargo test --release --locked --bin venu dock_probe -- --ignored --nocapture. The probe uses native icon loading, uploads an off-screen Dock and tray, draws a sample graphics mesh, and checks app detection. It writes preview PNGs into the Windows temporary directory. It measures drawing cost, not physical display presentation. Verify real window focus, pinning across restart, a hidden and visible Windows taskbar and multiple screens separately.

References include MacDock src/dock.rs for interaction and src/genie_gpu.rs for the graphics renderer. See THIRD_PARTY_NOTICES.md for the MIT notice.
