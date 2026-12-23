<p align="center">
  <img src="assets/file_00000000305c821187409948f43d9797.png" alt="Venu logo" width="120">
</p>

<h1 align="center">Venu</h1>

<p align="center">
  <strong>Dynamic Notch for Windows</strong>
</p>

<p align="center">
  A native desktop companion for Windows 10 and Windows 11 that brings media controls, notifications, system information, reminders, and AI coding usage into a compact glass notch.
</p>

<p align="center">
  <a href="https://github.com/imnakul/venu---Dynamic-Notch-for-Windows/releases"><img src="https://img.shields.io/github/v/release/imnakul/venu---Dynamic-Notch-for-Windows?style=flat-square&label=download" alt="Latest release"></a>
  <a href="https://github.com/imnakul/venu---Dynamic-Notch-for-Windows/releases"><img src="https://img.shields.io/github/downloads/imnakul/venu---Dynamic-Notch-for-Windows/total?style=flat-square&label=downloads&color=2ea44f" alt="Total downloads"></a>
  <a href="https://github.com/imnakul/venu---Dynamic-Notch-for-Windows/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/imnakul/venu---Dynamic-Notch-for-Windows/ci.yml?branch=main&label=build&style=flat-square" alt="Build status"></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%2F11-0A0A0D.svg?style=flat-square" alt="Platform: Windows">
  <img src="https://img.shields.io/badge/built%20with-Rust-orange.svg?style=flat-square" alt="Built with Rust">
  <img src="https://img.shields.io/badge/license-MIT-blue.svg?style=flat-square" alt="License: MIT">
  <a href="https://discord.gg/tfhY2H5HC3"><img src="https://img.shields.io/badge/chat-on%20Discord-5865F2.svg?style=flat-square&logo=discord&logoColor=white" alt="Chat on Discord"></a>
</p>

<p align="center">
  <img src="assets/file_00000000782082119e0fbfaad14b1fa3.png" alt="Venu Dynamic Notch for Windows showing normal and expanded glass notch states, media controls, AI coding usage tracking for Claude Code, OpenAI Codex and Antigravity, desktop alerts, and system information" width="1200">
</p>

<h3 align="center">▶ Watch Venu in action</h3>

<p align="center">
  <a href="https://youtu.be/aZAr4tOA4N4" title="Watch the Venu demo on YouTube">
    <img width="1920" height="1440" alt="2" src="https://github.com/user-attachments/assets/79307ed3-afec-4356-83ab-a9d7f1d6a62b" />


  </a>
  <br>
  <sub>New notch shapes and the redesigned Settings window (v0.7.0) · 3:32 · <a href="https://youtu.be/aZAr4tOA4N4">Watch on YouTube</a></sub>
</p>

## What is Venu?

Venu brings a Dynamic Island-style experience to Windows and turns the unused space around the top of your desktop into a useful, contextual information surface.

See the time, control media, read notifications, track your current focus, display reminders, monitor AI coding tool usage, and receive alerts from developer tools without constantly switching windows.

Venu is designed to feel native, lightweight, and unobtrusive. It runs locally, uses hardware-accelerated rendering, and does not require an account or cloud service.

## Why Venu?

Your desktop is where you already work. Venu puts useful information where you can see it without adding another full application window.

- Dynamic Notch for Windows
- Optional glass Dock with Windows pins, window previews and a clock panel
- Control Center for quick settings, tray apps and notifications
- Switch Windows with a held key and mouse movement or scrolling
- Live media controls and now-playing information
- Windows desktop notifications
- Claude, Codex, and Antigravity usage tracking
- AI coding workflow notifications
- Scrolling edge marquee for reminders, notes, and text
- Custom glass, acrylic, blur, transparent, dark, and light surfaces
- Wallpaper-aware adaptive colors
- Native Windows system tray integration
- Local configuration with no telemetry or cloud dependency

## AI Coding Usage Tracker

Venu can display AI coding tool usage directly inside the Windows Dynamic Notch.

For Claude Code and Codex, turn on local reading under **Widgets → AI usage**. No hooks are required. Expand the notch to see rolling 24-hour and seven-day token counts, reported limits and reset times. Add a separate history folder for a second profile per tool. Logins sharing one history folder appear together. You can also ask the installed Codex app to refresh limits for its primary profile.

Supported usage views include:

- **Claude Code**: context window, session cost, and rate limits
- **OpenAI Codex**: usage information directly in the notch
- **Google Antigravity**: usage information directly in the notch

This makes Venu especially useful for developers who spend most of their day working with AI coding agents. Instead of opening separate dashboards or repeatedly checking terminal output, important usage information can stay visible in the desktop HUD.

Venu also includes notification hooks for developer tools and AI agents such as Claude Code, Codex, and Antigravity, allowing scripts and development workflows to send events directly to the Dynamic Notch.

## Features

### Dock, Control Center and Switch Windows

Enable any of these under **Preferences → Features**. Each opens its own settings page with an interactive preview.

- **Dock** replaces the Windows taskbar while enabled. It follows your Windows pins and leaves room for maximized windows. Add folders and separators, unlock the Dock to reorder items, and choose a Genie style. Hover for window previews or right-click for recent files and app controls.
- **Control Center** opens from Venu’s tray menu or the Dock clock. Switch between quick controls, tray apps and notifications. With Control Center off, the clock panel opens Windows controls.
- **Switch Windows** lets you hold Alt, another key or a side mouse button and swipe the mouse or scroll through window previews. Release to switch or press Esc to cancel. Adjust the background and sensitivity in Settings.

**Close window** lets an app handle unsaved work or stay in the tray. **End task** stops the selected process immediately and can discard unsaved changes.

<p align="center">
  <img src="docs/screenshots/dock-app-menu.png" height="380" alt="Dock app menu with CPU and RAM usage, recent files and window actions">
  <img src="docs/screenshots/control-center-notifications.png" height="380" alt="Control Center calendar and scrollable sample notifications">
</p>

### Dynamic Notch / Desktop HUD

A compact Dynamic Island-style panel that expands when you need it and stays out of the way when you do not.

- Smooth spring-based expansion and collapse
- Open with a **click**, a **hover**, or either; hover waits a moment you choose and ignores the cursor sweeping past on its way to a tab
- No accidental opening while dragging a window or file, or over full-screen apps and games
- Close with **Esc**, a **click outside**, or **moving the cursor away** — any combination, all in Settings › Controls
- Right-click menu on the notch's own glass, with smooth open, close and hover, and arrow keys + Enter: Settings, keep open, pause hover, click-through, pages, quit. It works even while clicks pass through
- Never stuck: **Reset controls** and a click-through switch in the tray menu and at the top of Settings
- Music controls and the live wave right on the closed pill
- Hover highlights, a hand cursor and a soft ripple on everything clickable in the panel
- Pick a click gesture (Ctrl + click, middle click…) and only that opens the notch
- Global keyboard shortcuts you set yourself (default `Ctrl + Alt + N` to open or close, `Ctrl + Alt + C` for click-through)
- A mouse trigger over the notch: middle click, a side button, or Ctrl/Alt/Shift + click (works even with click-through on)
- Scroll to change pages on the open panel and, optionally, on the closed pill
- Top or bottom placement
- Configurable monitor, width, height, and offset
- Multiple information slides
- Mouse wheel navigation
- Pin mode for keeping the panel expanded
- Optional click-through mode
- Automatic mode that can prioritize active notifications, media, or the clock

Available slides include:

- **Status**: Focus and today's priorities
- **Clock**: Large digital clock and date
- **Media**: Current track, artist, artwork, and playback controls
- **Notifications**: Notification center and unread indicators
- **Wallpaper**: Image preview with optional caption
- **Marquee**: Moving reminder or custom text
- **AI Usage**: Claude, Codex, and Antigravity usage information
- **Stats**: whole-PC CPU and physical RAM, the busiest GPU engine, and battery or AC power
- **Focus Timer**: Pomodoro rounds and breaks, with the countdown in the resting pill
- **Calendar**: your next meeting and what follows, from a Google Calendar or Outlook iCal link
- **Quick Toggles**: mute the microphone or sound, switch dark mode, keep the PC awake
- **Shelf**: pinned files, folders, apps and `.bat` scripts, plus the newest files of a folder such as Screenshots; one click opens, right-click copies (Venu stores paths only, never copies)
- **Clipboard**: the last few things you copied, one click to copy again (opt-in, memory only, private content skipped)

<p align="center">
  <img src="docs/screenshots/quick-toggles.png" alt="The open notch on the Quick Toggles slide, with tiles for Microphone, Sound, Dark mode and Keep awake" width="420">
</p>

<p align="center">
  <img src="docs/screenshots/focus-timer-pill.png" alt="The resting notch pill showing the Focus Timer counting down from 25:00" width="560">
  <br>
  <img src="docs/screenshots/quick-toggles-pill.png" alt="The resting notch pill showing the Quick Toggles as four small icons" width="400">
</p>
<p align="center"><sub>Focus Timer and Quick Toggles on the resting pill.</sub></p>

### Split Pill

Show more than one thing at a glance without a second notch. With **Settings > General > Layout > Split pill** on, the resting pill keeps its usual face in the middle and adds a fixed face on either side — for example the time on the left and CPU / RAM on the right.

- Any slide can be a side segment: Clock, Stats, Moving text, Timer, Calendar, Now Playing and more
- A side that matches the middle face hides itself, so nothing is ever shown twice
- Hover a side segment and the panel opens straight onto that slide; when it closes, the pill goes back to the face it was resting on

### Satellite Pods

Live activities bud out of the notch as small pods beside it, and merge back into it when you open the panel (**Settings > General > Layout > Satellite pods**).

- **Coding agents at work** — e.g. Claude Code, with how long it has been running (see below)
- **Focus timer** running, with its countdown ring
- **A meeting** happening now or starting soon
- **Music** that is playing
- At most two at once, in priority order; a pod never repeats a face already on the pill
- Hover a pod to open the notch onto its slide

### Notch Shape

**Settings > Appearance > Shape** controls the silhouette and finish, with a live preview:

- Style presets — **Classic**, **Pill**, **Soft**, **Sharp** — as starting points
- Corner roundness for the resting pill and the open panel
- Shoulder size: how the notch melts into the top edge (0 for square shoulders)
- Outline, glass sheen and shadow strength, relative to the chosen theme

### Border Effects

The notch can play an effect around its edge on an interval or continuously: Rainbow, Glass reflection, Colour sweeps, Breathing glow, Aurora, Comet, Neon sign, Heartbeat and Fire. Effects can play on the resting pill, the open panel, or both, and Settings shows a live preview. Nothing is drawn between runs.

<table>
  <tr>
    <td><img src="docs/screenshots/border-effect-rainbow.png" alt="Settings, Appearance, Border effects: the Rainbow border playing on the live preview and on the real notch above the window"></td>
    <td><img src="docs/screenshots/border-effect-neon.png" alt="Settings, Appearance, Border effects: the Neon sign effect glowing cyan on the live preview and on the real notch"></td>
  </tr>
  <tr>
    <td align="center"><sub>Rainbow border</sub></td>
    <td align="center"><sub>Neon sign</sub></td>
  </tr>
</table>

<p align="center">
  <img src="docs/screenshots/border-effect-fire.png" alt="The resting notch pill showing the clock with the Fire effect burning along its edge" width="600">
  <br>
  <sub>Fire, on the resting pill.</sub>
</p>

### Media Controls

Control media playback without leaving your current application.

Venu integrates with Windows System Media Transport Controls to show the currently playing track, artist, artwork, playback state, and controls for play, pause, previous, and next.

- A centred player: the album cover or video thumbnail large in the middle, the title, artist or channel and the app under it, then the timeline and controls
- A live equaliser on the pill and the media pod that follows what is actually playing
- Click the media pod to play or pause, the timer pod to pause or resume

### Notifications

Turn the Dynamic Notch into a lightweight notification hub.

- Live desktop alerts
- Unread notification indicators
- Notification center
- Individual dismissal
- Clear all notifications
- Application-specific colors
- Custom animated notification glow styles
- Local webhook support for external tools and scripts
- Charging, unplugged and low-battery alerts
- **Microsoft Store version:** notifications from every Windows app, with your permission. Windows only lets packaged apps read the notification center, so the portable and installer builds show alerts from the webhook only. Venu keeps the latest four in memory for the session; nothing is written to disk.

### AI Agent and Developer Notifications

Venu can act as a small desktop HUD for your development workflow.

CLI hooks in `scripts/notch-hooks/` allow external tools, build scripts, AI agents, and development workflows to send instant notifications to Venu.

This can be useful for events such as:

- AI coding agent task completion
- Long-running build completion
- Test results
- Deployment status
- Background scripts finishing
- Agent attention or approval requests

Work in progress can also be shown as a satellite pod. Post to `/activity` when something starts, and Venu shows a pod counting up beside the notch:

```bash
curl -X POST http://127.0.0.1:18923/activity -H "Content-Type: application/json" \
  -d '{"app":"Claude","state":"start"}'
```

Post `"state":"stop"` when it ends — or just send a normal notification with `"level":"success"` from the same app, which closes it too. Anything not stopped is dropped after an hour. For Claude Code, register `scripts/notch-hooks/claude-activity.ps1` as a `UserPromptSubmit` hook; the existing Stop hook (`claude-notify.ps1`) already ends the pod.

### Edge Marquee

Display scrolling text around the edges of your Windows desktop.

- Top, bottom, left, and right edges
- Custom text and reminders
- Adjustable speed and direction
- Configurable thickness and spacing
- Custom colors and opacity
- Always-on-top support
- Click-through mode
- Unicode support including Latin, Devanagari, CJK, and symbols

Use it for reminders, quotes, status information, temporary notes, or anything you want to keep visible while working.

### Settings Window

A floating glass window that sits beside your work. Seven pages in three groups, each split into tabs, with a search box (Ctrl+F) that jumps straight to any setting.

- Frosted glass over your desktop, with a Glass strength slider
- Your own accent colour for switches, tabs, sliders and the selected page
- Sliders for every number, switches instead of checkboxes, gliding tabs
- A wallpaper picker that shows exactly how the notch will frame your image

<table>
  <tr>
    <td><img src="docs/screenshots/settings-general.png" alt="Venu Settings, General page: switches for showing the notch, keeping it on top, click-through and scroll-to-switch"></td>
    <td><img src="docs/screenshots/settings-accent-and-glass.png" alt="Venu Settings, Preferences page: accent colour swatches and the Glass strength slider"></td>
  </tr>
  <tr>
    <td align="center"><sub>General</sub></td>
    <td align="center"><sub>Accent colour and glass</sub></td>
  </tr>
</table>

<p align="center">
  <img src="docs/screenshots/settings-wallpaper.png" alt="Venu Settings, Slides page, Wallpaper tab: the chosen image framed exactly as the open notch will show it, with a zoom slider" width="720">
  <br>
  <sub>Framing a wallpaper for the notch.</sub>
</p>

### Glass and Surface Themes

Venu includes multiple visual treatments designed to work with different Windows desktops and wallpapers.

- Dark / Obsidian
- Light
- Frosted Glass
- Transparent Glass
- Blurred
- Windows Fluent Acrylic

The notch can sample the desktop wallpaper and extract dominant colors for adaptive accents and themes.

### Modern Color Editor

Venu includes a precision color editor instead of relying on the default Windows color picker.

- 2D saturation and value canvas
- Hue spectrum slider
- Alpha slider
- HEX input
- RGB input
- HSV input
- Curated color swatches
- Live opacity and color preview

### System Tray and Windows Integration

Venu is designed to run quietly in the background.

- System tray support
- Quick controls and Settings access from the tray, plus a Settings button in the notch
- Ordinary launches open quietly in the tray; pass `--settings` to open the Settings window directly
- Single-instance application behavior
- Launch on startup (quiet, tray-only sign-in start)
- Native Windows file dialogs
- Windows 10 and Windows 11 support
- Local JSON configuration

## Privacy First

Venu is designed as a local-first Windows application.

- No account required
- No telemetry
- No cloud dependency
- No mandatory online service
- Configuration stored locally on your PC

AI usage information is displayed locally by Venu based on the integrations and local data available to the application.

## Installation

### Installer (recommended)

Download `venu-setup-x.y.z.exe` from the [GitHub Releases](https://github.com/imnakul/venu---Dynamic-Notch-for-Windows/releases) page and run it. The installer:

- installs Venu per-user into `%LOCALAPPDATA%\Programs\Venu` — no administrator rights needed
- adds a Start Menu shortcut (and optionally a desktop shortcut)
- offers to enable **Launch on startup**, so Venu is already running quietly in the tray the next time you turn your PC on
- ships an uninstaller that removes all of the above

### Portable

Download `venu-x.y.z.exe` from the Releases page and run it directly. No installation, no admin rights. Venu starts quietly in the tray; choose **Open Settings** from the tray menu or use the notch's Settings button. Run `venu-x.y.z.exe --settings` when you want to open Settings on launch.

Either way, **Launch on startup** can be toggled any time from **Settings > App > Preferences**. The setting lives under your user profile (`HKCU\...\CurrentVersion\Run`), keeps pointing at the copy of Venu you last ran, and a sign-in start stays quiet in the tray instead of opening the settings window. `--startup` and `--minimized` also keep the launch quiet; an explicit `--settings` opens the window even when one of those flags is present. Only one Venu runs at a time.

### Updates

**Preferences > General** shows your version and a **Check for updates** button. When a new release is out, press **Update**: Venu downloads it from GitHub, checks it against the checksum GitHub publishes, and restarts on the new version. The installed copy updates through the installer; the portable copy replaces its own file in place, keeping its name and folder. Venu also checks once a day on its own and puts a dot on **Preferences** when an update is ready. Nothing installs until you press Update, and **Check automatically** turns the daily check off.

### Build from Source

Venu is built with Rust and targets Windows 10 and Windows 11.

Install the stable [Rust toolchain](https://www.rust-lang.org/tools/install), then run:

```bash
git clone https://github.com/imnakul/venu---Dynamic-Notch-for-Windows.git
cd venu---Dynamic-Notch-for-Windows
cargo build --release
```

The compiled executable will be available at:

```text
target/release/venu.exe
```

To build the Windows installer as well, install [Inno Setup 6](https://jrsoftware.org/isinfo.php) and run:

```bash
iscc packaging/venu.iss
```

The setup executable is written to `dist/venu-setup-<version>.exe`. A tooling-free per-user install/uninstall is also available as `scripts/install.ps1` / `scripts/uninstall.ps1`.

## How to Use Venu

### Dynamic Notch

1. Move your cursor to the configured edge of the screen.
2. The Dynamic Notch expands automatically.
3. Scroll over the notch to move between active slides.
4. Use the pin control to keep it expanded.
5. Configure placement, size, monitor, and behavior from Settings > Notch.

### AI Usage Tracker

Open the AI Usage slide to view supported AI coding tool usage directly in the notch. Configure the available integrations from the corresponding Venu settings.

### Edge Marquee

1. Open Settings > Text.
2. Enter the text you want to display.
3. Open Settings > Appearance and select the screen edges.
4. Adjust thickness, spacing, color, and opacity.
5. Configure speed, direction, and click-through behavior under Settings > Behavior.

### Colors and Themes

1. Open any Venu color setting.
2. Select the color capsule to open the color editor.
3. Adjust saturation, brightness, hue, and opacity.
4. Use HEX, RGB, or HSV input when precise values are required.
5. Select a surface theme such as Dark, Frosted, Transparent, Blurred, or Acrylic.

## Configuration

Venu automatically stores preferences and state locally at:

```text
%APPDATA%\venu\config.json
```

To reset Venu to its default configuration, close the application and delete this file.

## Technology

Venu is built as a native Windows desktop application with a focus on performance and responsive visual rendering.

- **Language**: Rust 2021
- **GUI**: egui and eframe
- **Graphics**: Direct2D and DirectWrite through Windows bindings
- **Backdrop**: GDI screen capture with DWM capture exclusion and Direct2D interpolation
- **Media**: Windows System Media Transport Controls (SMTC / WinRT)
- **Typography**: Geist and Geist Mono, with Noto Sans Devanagari and Windows font fallback for multilingual text

## For Developers

Venu is also designed to be useful inside a developer workflow.

External applications can communicate with the Venu notification system through local hooks and the notification webhook. This makes it possible to integrate Venu with scripts, CI workflows, AI coding agents, development tools, and other local applications.

The goal is simple: when something important finishes in the background, your desktop should be able to tell you without forcing you to keep another terminal or dashboard open.

## Roadmap

Venu is actively evolving. Planned and experimental areas include improvements to:

- AI coding tool integrations
- Dynamic Notch information surfaces
- Notification integrations
- Windows desktop integration
- Customization and themes
- Developer automation hooks

## Contributing

Contributions, ideas, and bug reports are welcome.

Questions, ideas, or help with a bug? Join the [Discord server](https://discord.gg/tfhY2H5HC3) and pick **Venu** under **Channels & Roles** to see the Venu channels.

Before submitting changes, run:

```bash
cargo fmt --check
cargo check
```

Please keep changes focused and ensure the project builds without warnings where practical.

## License

Venu is licensed under the [MIT License](LICENSE).

## Keywords

Venu, Dynamic Notch for Windows, Dynamic Island for Windows, Windows Dynamic Island, Windows notch, Windows desktop HUD, Windows desktop companion, Windows notification HUD, Windows media controls, Windows desktop customization, Windows productivity tool, Windows AI coding tools, Claude Code usage tracker, Claude usage tracker, Codex usage tracker, OpenAI Codex usage, Google Antigravity usage tracker, Antigravity usage tracker, AI coding agent notifications, Windows developer tools, Windows Rust application, Rust desktop application, Windows 10, Windows 11.
