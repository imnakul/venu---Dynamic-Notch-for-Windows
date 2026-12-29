# Changelog

What's new in each version of Venu, written for the people who use it.

## [Unreleased]

## [0.11.1] - 2026-12-29

### Improved

- The Dock, Control Center and their menus now use the accent colour and font you chose for the notch.
- Control Center is laid out on one grid: titles, icons, switches and sliders line up on every tab, and long notifications wrap neatly with the title on its own.
- The Dock menu, the notch menu and window previews now share the same row height, text size, switches and rounded corners.
- Your roundness setting now applies to everything inside Control Center and the menus, down to fully square.
- Small text in the notch is easier to read in the Dark and Light themes, including times, hints and switched-off toggles.
- Progress tracks, rows and outlines in the notch now show at their intended strength. Before, they were almost invisible.
- Moving Text now fades out at the edges in every theme, glass included.
- App names in alerts are centered and no longer cut short when they fit. Your PC no longer shows an extra subtitle and a cut-off “Live” label.
- Control Center sliders keep the knob inside the track at 0% and 100%, and hover highlights follow each card’s rounded corners.
- Every Settings page now shares one layout: names on the left, controls lined up on the right, and help text next to the setting it explains.
- Some Settings names are clearer, such as “Side padding”, “Sideways offset” and “Clicks pass through”. The Dock has its own icon in the sidebar.
- Switched-off toggles that can’t be used yet are now visible in the Light theme.
- Switch Windows shows window names in the font you chose for the notch.
- Your PC now says “Plugged in” and “On battery” instead of capital-letter labels.
- The banner uses far less processor time. Windows now scrolls it, so Venu draws the text once instead of on every frame.
- Moving text in the notch uses far less processor time in the same way, once it has settled.
- The pulsing dot in the Status and Notifications widgets takes less processor time.

### Fixed

- Closing Settings no longer leaves Venu using a whole processor core in the background.

## [0.11.0] - 2026-12-24

### New

- Hold your mouse’s Back or Forward button to use Switch Windows. A quick tap still goes back or forward.

### Improved

- On Windows 11, the Dock, Control Center, notch, menus, previews and flash now appear in screenshots, screen recordings and screen sharing, glass included. Windows draws the blur, so Frosted, Blurred and Acrylic now differ only in tint.
- The Dock no longer disappears for a moment after you take a screenshot.
- The right-click menu for a running app now adds GPU, updates every second and counts the app’s helper processes. Before, it read only one process, so CPU often showed 0 and RAM was wrong.
- Close window and End task now update the Dock as soon as the window is gone.
- The “Clicks pass through the notch” line in Settings now shows only on notch pages.
- Choosing a custom hold key now shows a button to set it and a Cancel button. Leaving the page brings the dropdown back.

## [0.10.0] - 2026-12-22

### New

Turn on **Dock**, **Control Center** and **Switch Windows** independently under **Preferences › Features**. Each has its own Settings page. What’s new opens once after installation or an update, and New badges point to the new switches.

#### Dock

- Replace the Windows taskbar with a glass Dock. Start opens the Windows Start menu. Maximized windows leave room for the Dock, and Venu restores the taskbar on exit.
- Follow Windows pin and unpin changes automatically. Add your own pins, folders and separators. Open apps appear after a divider. Choose Keep in Venu to keep a Windows pin independently.
- Right-click and choose Unlock Dock to reorder items within a section or drop files from Explorer. Pin order is saved separately from Windows. Running apps keep their order until closed or the Dock is disabled.
- Hover to magnify icons above the active window. Optional window previews show each window side by side. Click a preview to switch, or click an app to open, focus, minimize or restore its most recent window.
- Choose Instant, Quick Genie or MacDock Genie for supported launches, minimizes and restores. Maximizing stays instant. Right-click menus on the Dock and notch use glass and a sliding highlight.
- Choose Compact, Standard or Spacious spacing. Adjust icon size, padding, glass opacity, rounded corners, icon backgrounds and the gap below the Dock. Set the gap to zero for a flush edge, or add Christmas snow.
- Show a separate clock and tray panel at the same height as the Dock. Size the clock text and tray icons independently. With Control Center off, the panel opens Windows controls.

#### Control Center

- Open it from Venu’s tray menu or the Dock clock panel. It slides up from the bottom and closes when you click outside. Switch between Controls, Tray and Notifications for Wi-Fi, Bluetooth, sound, supported brightness controls, media, tray apps, a calendar and alerts.
- Right-click a running app in Control Center or the Dock to see CPU and RAM usage. Close window lets the app handle unsaved work. **End task stops the selected process immediately, including its tray activity. Unsaved work can be lost.**
- Use the Dock menu for recent files. In Control Center, show, minimize or restart supported apps, view app details, open the file location or request an app’s own menu. You choose when to open the Windows tray.
- Windows handles new network passwords and device pairing. Dismissing a notification here only clears it in Venu.

#### Switch Windows

- Hold Alt or a custom key and move the mouse horizontally or scroll to browse live previews. The current window starts in the center with the last used window on the left. Release to switch or press Esc to cancel.
- Tune swipe and scroll sensitivity independently. Choose a frosted, tinted, clear or solid background and an optional delayed hint. The selected window grows and gains an accent border. Alt + Tab still works.

#### AI usage without hooks

- Enable local reading under Widgets › AI usage for Claude Code and Codex. Expand the notch for rolling 24-hour and seven-day counts, reported limits and reset times.
- Add a separate history folder for a second profile per tool. Optionally refresh primary account limits through Codex.

#### Settings previews

- Try Dock magnification, browse sample windows and switch Control Center tabs without changing your desktop. Scroll sample tray apps and notifications with the wheel or arrows. At either end, keep scrolling to move the Settings page.
- Scrolling text now keeps moving in the notch preview.

## [0.9.0] - 2026-12-14

### New
- **Smoother animation on fast screens.** The notch, banner and flash now
  animate at your screen's refresh rate, such as 120, 144 or 240 Hz, instead
  of at most 60 fps. Preferences › Animation offers a **Custom** rate and
  **Save battery**, which limits animation to 60 fps. A still notch costs
  nothing extra. (#21)
- **Updates in one click.** Preferences › General shows your version and
  checks GitHub for a new one. Press **Update** and Venu downloads it, checks
  it against GitHub's checksum, installs it and restarts. Venu also checks on
  its own once a day and marks Preferences with a dot when an update is ready;
  turn this off with **Check automatically**. Nothing installs until you press
  Update. The Microsoft Store version keeps updating through the Store.

### Changed
- Preferences opens on **General** first in New View. Old View keeps its
  order.

### Fixed
- Animation no longer drops to about 30 fps on PCs where Windows' timer is
  coarse; frames are now timed with a precise timer.
- A frosted box no longer appears around the notch after opening Settings.
  It happened when another program had a window with the same title as
  Venu's Settings, and Settings put its glass on the notch instead.
- **Glass strength** and the **Custom** frame rate now sit on the same line
  as their label in New View.

## [0.8.0] - 2026-12-14

### New
- **Edit Moving text in Widgets.** Enter your message directly above Motion,
  even with Banner off. Banner uses the same message when enabled.
- **New View for Settings.** The notch's settings are split into
  **Appearance** (Shape, Surface, Typography, Effects), **Layout** and
  **Behaviour**, with Banner and Flash grouped under **On screen**.
  **Preferences** comes last in the page list, under a thin line, as it
  applies to the whole Settings window; the bottom of the sidebar keeps
  only **Star on GitHub**, the greeting and the version. Every page works like Appearance: one tab
  per part, bold headings, and settings laid out flat on the page instead
  of in folds and panels. A small **New** badge marks the view switcher
  centred above the settings content until you first switch views.
  **Star on GitHub** opens Venu's repository from the sidebar.
  The title bar and logo stay aligned when switching between
  **Old View**, **New View** and **Experimental**. Experimental puts the preview
  beside the controls on wide windows and above them on smaller ones.
  Choose a view by name in Preferences › General. Venu remembers your choice.
  A wave in your accent colour follows the direction of the selected icon.
  Turn on Reduce motion for a short fade instead.
  While clicks pass through the notch, a line under the title bar offers
  **Turn off** and **Reset controls** on every page. Both are also in
  Behaviour and the tray menu, and both can be undone.
  Settings opens at up to 1140 × 820. Use the title bar to maximise or
  restore the window. **Pin Settings above other windows** is in Preferences
  › General. In Appearance › Shape, select **Resting** or **Expanded**
  to adjust that shape with the same two sliders. Corner style, details
  and finish now appear directly below them. Settings rows have even
  padding above and below their controls, with room above **Reset to Classic**.
  The sidebar heart now
  matches the greeting's text size.
- **What's new.** A bell at the top of Settings shows a dot when there are
  updates you haven't read. Each card takes you straight to the setting it
  describes.
- **Settings theme.** Choose **Glass + tint**, **Dark** or **Light** for the
  Settings window in Preferences › Theme. The notch keeps its own colours,
  and your glass strength is kept for when you switch back. Light mode
  uses larger, lighter labels and descriptions. Scroll to the end of any
  page to see the full final row.
- **Interaction sounds** and **Reduce motion** in Preferences › General.
  Sounds are short and quiet and can be turned off; reduce motion (or
  Windows' own animation setting) swaps movement for quick fades.
- **Live notch preview.** In New View, a preview of your notch on a desktop
  sits above the settings. Hover it to open it, scroll on it to change
  widgets, switch between **Resting** and **Expanded**, pick another
  background or enlarge it. **Send a test notification** now plays a sample
  there instead of on your desktop. The preview stays centred on every
  page, including Layout. Split widgets, activity pods and border effects
  now appear in that same preview. Placement controls still move the desktop notch.
  The preview is drawn by the notch itself, so every widget, shape and
  movement matches your desktop notch, with your real song, time and system
  stats. The test notification shows the real alert pill and brings an open
  preview back to rest first.
- **Find any setting and undo changes.** Press Ctrl+F or click
  **Search settings** to search every setting, in either view; each result
  shows its current value and Enter takes you there.
  Ctrl+Z undoes your last change in Settings and Ctrl+Shift+Z redoes it.
- **Shape tiles.** In New View, notch shapes are shown as pictures. Hover one
  to preview it, click to use it, as the line under the tiles reminds you;
  **All shapes** shows the rest. **Float below the top edge** sits with
  them in Appearance › Shape, with a **Gap from top** slider while it is
  on; Layout › Position keeps the sideways offset.
- **Preview reminder.** The Banner preview can show a three-second sample
  inside Settings without touching your schedule.
- On narrow windows the Settings menu folds to icons, with names on hover.

### Fixed
- Opening the music player no longer flashes the album art on the left for
  a moment before it settles in the centre.
- The What's new panel's scrollbar no longer sits on top of the cards.
- Picking a wallpaper image that can't be opened now keeps your current
  picture and says so, instead of showing a blank preview.
- If Venu can't save your settings, Settings now says so and offers
  **Retry**. Your last saved file is kept intact until a save succeeds.
- Connecting Windows notifications twice, or disconnecting while Windows is
  still asking, can no longer leave the wrong connection state behind.
- **Reset controls** in Settings now also turns the notch back on, the same
  as the tray menu.
- Undoing or redoing **Pin Settings above other windows** now moves the
  window too, not just the switch.
- A shape you were hovering on another tab no longer stays stuck on the
  notch preview.
- The notch opens on hover again while another app keeps an invisible
  full-screen layer on screen, such as a screen dimmer. Venu now pauses
  hover only for an exclusive game, presentation mode, or the app you are
  using filling the notch's screen.
- Hovering the middle of the notch preview no longer leaves it stuck
  halfway open with two faces on top of each other, and the
  "Scroll to change widget" hint no longer covers the open preview.
- Hovering a tab shows its highlight with room either side of the name.
- Settings no longer shows the close delay twice, in either view. It lives
  under Controls › Close › **After**, where it applies, and search finds it
  there. New View's Behaviour page calls its first section **General**.
- Running a second copy of Venu from another folder no longer takes over
  **Launch on startup**. The copy you turned it on in keeps starting with
  Windows; turn it on in another copy to switch.
- In Experimental, the accent swatches move onto their own line when the
  column is too narrow, instead of running into the label.
- Wording is consistent: British spelling and sentence case in Banner,
  Flash and Layout (for example **Colour**, **Centre**, **Maximise window**),
  and the Offset hint now names the **Down** slider.
- Plainer option names: notification borders are now **Countdown border**,
  **Rainbow edge**, **Rainbow wave** and **Neon glow**, the automatic
  resting widget is **Automatic**, and names such as **Now playing**,
  **Focus timer** and **Font family** use sentence case.

## [0.7.0] - 2026-11-28

New looks for the notch, and a Settings window rebuilt around one clean,
consistent design.

### New
- **A redesigned Settings window.** Buttons, dropdowns, text boxes, sliders,
  checkboxes, switches and tabs now share one look: the same height, corners,
  outline and colours everywhere. Buttons come in clear kinds (main action,
  normal, quiet, and red for removing or clearing), dropdowns show a chevron,
  sliders have a slim track with a round knob, and everything gives a small
  press response. Controls are solid while the window and cards stay glass
  with your accent tint, so a bright desktop no longer washes controls out.
- **A simpler Settings window.** The sidebar now lists Venu's three features:
  **Notch** (its pages fold open under it: Appearance, Widgets and
  Notifications), **Banner** and **Flash**, with **Settings**
  pinned at the bottom. Each page is one scrolling list of sections instead
  of tabs, and search jumps straight to the section you pick.
- **Appearance in one place.** The notch's look, size, position and behaviour
  share one page, with tabs at the top (Look, Size & position, Behaviour)
  that jump to each part and show where you are.
- **Slides are now Widgets.** Each widget's settings open right under its row
  when you click it, so the list stays short and settings sit beside the
  switch.
- **Clearer, consistent type in Settings.** Headings and labels now use real
  Medium and SemiBold weights instead of thin regular text, on one size scale.
  Group titles are sentence case instead of small grey capitals, help text is
  brighter, and the glass behind the page is never so thin that a bright
  desktop washes the text out.
- **One look for every choice.** Settings that pick one option (theme finish,
  shape, corners, flash content, intervals and more) are dropdowns; the jump
  links at the top of Appearance and the Pill / Open panel preview switch are
  tabs with a sliding underline.
- **Switch features on and off in one place.** Settings › Features turns the
  Notch, Banner and Flash on or off; a feature that is off leaves the
  sidebar. New installs start with just the notch.
- **Edge Marquee is now Banner:** a strip of text across the screen, still or
  scrolling, anywhere you place it.
- **Seven new notch shapes.** Settings › Notch › Appearance › Shape adds
  **Squircle** (longer, gentler curves), **Tech** (cut corners with three
  small tick marks), **Tech clean** (cut corners, no marks), **HUD** (the
  outline only round the corners), **Slanted** (sides that lean in toward the
  bottom, open or closed), **Bevel** (a second line just inside the outline)
  and **Tab** (a small handle under the middle of the resting pill). A
  **Corners** row puts round, squircle, cut or slanted corners on any style,
  and a **Details** row turns brackets, bevel and the tab on or off. They work
  attached to the top edge or floating.
- **Padding for the resting pill.** Settings › Notch › Appearance ›
  Size › Collapsed has two new sliders: padding top & bottom, and padding
  left & right. The pill grows taller when its content needs it, so the Stats
  pill no longer touches its edges.

### Improved
- Settings: each section's settings now sit on a card, one setting per row
  with a thin line between rows; switches sit at the right edge like every
  other control; every dropdown highlights its picked option the same way;
  units sit inside the value box.
- Settings: the Settings row now sits right under the features, below a
  divider line; the bottom of the sidebar shows only the greeting and version.
- Settings: Appearance is split into three tabs (Look, Size & position,
  Behaviour) instead of one long page; each section heading folds its
  section away with a click; dropdowns sit on the same line as their label;
  and pages have even room on every side.
- When the notch floats, the notification glow now runs all the way round it,
  including along the top.
- When the notch floats, its hover area no longer grows extra space beside
  the top corners.

## [0.6.1] - 2026-10-27

### New
- **Choose and arrange your features in one list.** Settings › General ›
  Features shows every feature with an on/off switch. Drag a row to change the
  order the notch and the scroll wheel go through (or focus it and press
  Alt + Up / Down). A feature you switch off keeps its place for when you
  switch it back on.
- **Music pod** beside the notch now shows the album cover next to the live
  wave, so it reads as music at a glance.

### Improved
- The right-click menu uses the same dark background and text colours as
  Settings, so it stays readable on any wallpaper or theme.
- Options you can combine in Settings › General › Controls (open with, close
  with, where the menu and the scroll wheel work) are now on/off switches.
- Release builds can be code-signed, so Windows can show Venu's publisher
  instead of an unknown-app warning once signing is set up.

## [0.6.0] - 2026-10-27

The notch is now as easy to click as it is to hover, and it does a lot more.

### New
- **Open and close the way you like.** Open with a hover, a click, or both;
  pick a click gesture (such as Ctrl + click) so it never opens by accident.
  Close with Esc, a click outside, or by moving the cursor away. Everything
  is in one place: Settings › General › Controls.
- **Right-click menu** on the notch's own glass, with smooth animation and
  arrow keys: Settings, keep open, pause hover, clicks pass through, pages and
  quit. It works even while clicks pass through.
- **Never stuck.** The tray menu and the top of Settings can turn click-through
  off or reset all the notch's controls in one click.
- **Keyboard shortcuts** you record yourself, such as Ctrl + Alt + N to open or
  close the notch.
- **Shelf:** pin files, folders, apps and scripts, plus the newest files of a
  folder like Screenshots. Drop files on the notch to pin them. Venu keeps the
  path only, never a copy.
- **Clipboard history** (off by default, memory only): one click copies an
  earlier snippet again.
- **Now Playing, redesigned:** a centred player with large artwork, the
  timeline, and a live wave that moves with the music, plus play controls
  right on the closed pill.
- **Split pill and satellite pods:** show more than one thing on the pill, and
  live activities beside it.
- **Notch shape:** roundness, shoulders, outline, sheen and shadow, with
  presets.
- **Status:** tick items off and add new ones right in the notch.
- **Windows notifications** from every app, in the Microsoft Store version.

### Improved
- Hover highlights, a hand cursor and a soft ripple on everything clickable.
- Settings can be resized, scrolls in every direction, shows every tab, and
  takes a soft tint of your accent colour.
- In the Microsoft Store version, starting with Windows uses Windows' own
  startup setting and respects it if you turn Venu off there.

### Fixed
- Even padding at both ends of a split pill, and moving text sized to fit.

## [0.5.2] - 2026-10-21

### Improved
- **Lighter, quicker start-up.** When you sign in to Windows, Venu now starts
  with just the notch and its tray icon. The Settings window is only created
  the first time you open it, so Venu uses less memory while it sits in the
  tray, and Settings reliably comes back when you open it again from the tray.

## [0.5.1] - 2026-10-21

### Fixed
- **Glass notch looks like one piece again.** On the see-through themes, a
  faint band showed across the top of the resting pill, and the open notch
  looked like a separate darker panel under a lighter strip. The notch's
  shadow was showing through the glass; it now only falls around the notch.

## [0.5.0] - 2026-10-21

The biggest update yet: a redesigned Settings window, three new slides, border
effects for the notch, and a lighter, smoother notch overall.

### New slides
- **Focus Timer.** A Pomodoro timer right in the notch: focus rounds, short
  breaks and a long break after the set. Start, pause and skip from the open
  notch; the resting pill shows the countdown. The notch tells you when each
  round ends, and breaks can start on their own.
- **Calendar.** See what's next without opening anything. Paste your Google
  Calendar or Outlook iCal link (or point it at an `.ics` file) and the notch
  shows your next meeting, how long until it starts, and what comes after.
  Recurring meetings, moved meetings and all-day events are all understood.
- **Quick Toggles.** One click to mute your microphone, mute your sound, switch
  Windows between dark and light mode, or keep your PC awake.

### Border effects
- The notch can now play an effect around its edge: **Rainbow**, **Glass
  reflection**, **Colour sweep** (left to right, right to left, or there and
  back), **Breathing glow**, **Aurora**, **Comet**, **Neon sign**,
  **Heartbeat** and **Fire**.
- Play an effect every so often (you choose how often, from 5 seconds to 10
  minutes) or **continuously**.
- Choose where it plays: **always**, **only on the resting pill**, or **only on
  the open panel**.
- A **live preview** in Settings shows the effect on a miniature notch as you
  change it.
- Effects cost nothing between runs, and a continuous effect is drawn at a
  gentle 30 frames a second.

### Alerts
- **Battery alerts.** A quick alert when you plug your charger in or out, and
  when your battery runs low (you pick the level). Desktops stay quiet.
- **Cleaner notification settings.** Add any app by name, remove apps with one
  click, pick each app's colour, and send yourself a test alert. The local
  address for scripts and AI agents now comes with a ready-to-copy example.

### A new Settings window
- **Glass design.** The window is frosted glass over your desktop, with a
  *Glass strength* slider to make it clearer or more solid.
- **Your accent colour.** Pick from eight colours or any colour you like;
  switches, tabs, sliders and the selected page all follow it.
- **Easier to find things.** Seven pages in three groups (Notch, On screen,
  App), each split into tabs, plus a **search box** (press Ctrl+F) that jumps
  straight to any setting.
- **Floats beside your work.** A fixed-size window that stays above other
  windows (unpin it if you prefer), with its own title bar.
- **Sliders everywhere.** Every number is now a slider, and they all line up.
- **Switches instead of checkboxes**, smooth gliding tabs, and Geist Mono for
  numbers.
- **Simpler wallpaper picker.** Browse for an image and see exactly how the
  notch will frame it, with zoom.

### The notch itself
- **A smoother shape.** The corners where the notch meets the top of your
  screen now curve continuously, so the notch looks like part of the display,
  open or closed.
- **Uses less of your PC.** The notch only redraws when something on it
  actually changes, and reads GPU activity less often.
- **New icon.** Venu now uses its own logo in the taskbar, the tray, the
  Start menu and the installer.

## [0.4.3]

- Whole-PC Stats slide (CPU, memory, GPU and power) and Geist typography.
- Fixed a crash at startup caused by a bad Devanagari font.
