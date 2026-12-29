# CPU investigation

The performance change in PR #1 is present in main and v0.4.1. It gates notch
repaints, but three paths still cause unnecessary work:

- `NotchState::tick` advanced `marquee_offset` whenever the panel was open and
  the deck contained Moving text, including when another slide was visible.
  It also advanced the offset with marquee scrolling disabled. The offset is
  part of `FrameKey`, so these invisible changes caused a full notch repaint
  every tick, bypassing the gate. Visibility now matches the painter, including
  carousel transitions, and static marquees do not advance.
- The overlay loop rendered immediately after every message wake. Its wait
  timeout did not limit rendering when messages arrived early. The loop now
  pumps messages immediately but waits for a frame deadline before ticking
  the renderers. Input traffic cannot increase the intended render cadence.
- Scrolling edge strips still created a text format, shaped a probe, and shaped
  at least 50 repeated phrases per frame, per edge. Text layouts are now cached
  by text, font, spacing, dimensions and edge, and repetitions cover only the
  visible extent plus two copies. Color and speed changes reuse the layout;
  text/font/spacing/geometry changes rebuild it. Zero-speed strips repaint on
  changes and the two-second layout heartbeat instead of every frame.

These fixes do not remove the work needed for visible animation. Moving text,
notification glows and FlashScreen still animate. The notch's ambient pulse and
glass backdrop still repaint at roughly 10 fps, and each such frame still does
Direct2D drawing and a layered-window blit. A collapsed pulse-free slide used to
repaint on the one-second clock key even when it showed no clock; the clock key
now only counts while a Clock slide is visible (see below).
Those are further optimization candidates if profiling shows they dominate.

## Follow-up: brushes, clock key, GPU counter

- Every fill and stroke used to create its own `ID2D1SolidColorBrush`, a few
  hundred COM objects per painted frame. The painter now keeps one per render
  target and recolours it between draw calls.
- `FrameKey::clock` is zero unless a Clock slide is on screen, so a collapsed
  Status, Media or Notifications pill no longer repaints every second. The
  Usage slide had been relying on that repaint to show `/usage` posts, so it
  now has its own revision counter in the key.
- The `GPU Engine(*)` PDH wildcard is collected every other second instead of
  every second, into a reused buffer, without copying each instance name.
  CPU and RAM still sample every second.

Not measured yet; use the procedure below.

## Validation

Five tests exercise the actual state implementation: hidden slides, static
marquees, visible marquees in both sizes, carousel entry, and reverse scrolling.
The hidden-slide and static-marquee tests fail against the original main code;
all five pass with the fix. CI now runs `cargo test --locked` on Windows.

Development validation ran those state tests in a small Linux harness importing
the repository's `config.rs`, `anim.rs` and `state.rs`. All Windows Rust source,
including tests, passed `cargo check --locked --tests --target
x86_64-pc-windows-msvc` using a temporary manifest with resource embedding
excluded: the Linux environment lacks `llvm-rc`. Formatting and patch whitespace
checks passed. Windows linking, visual behavior and CPU usage have not been
measured here; no CPU percentage improvement is claimed.

## Measure on Windows

Build main and this branch with `cargo build --release --locked`. Fully exit Venu
using its tray menu before switching binaries; closing Settings only hides it,
and the single-instance mutex otherwise leaves the old executable running.
Keep the same saved configuration and use the same machine for both builds.

For each build, allow 10 seconds to settle and measure these cases separately:

1. Settings closed, notch collapsed on Status, no edge strips, no active toast
   or flash, pointer away from the notch.
2. The same, with Status pinned open and Moving text still in the deck.
3. Moving text active with its scrolling switch off, then with scrolling on.
4. One edge strip enabled, then all four, then speed set to zero.
5. Repeat with Frosted/Blurred/Acrylic, and with mouse movement over the notch.
6. Open Settings separately to distinguish its rendering cost.

This PowerShell sample reports average CPU over 30 seconds, normalized across
logical processors like Task Manager:

```powershell
$venuProcess = @(Get-Process -Name venu -ErrorAction Stop)
if ($venuProcess.Count -ne 1) { throw "Expected exactly one Venu process" }
$venuProcess = $venuProcess[0]
$logicalProcessors = (Get-CimInstance Win32_ComputerSystem).NumberOfLogicalProcessors
$cpuStart = $venuProcess.TotalProcessorTime.TotalSeconds
$timer = [Diagnostics.Stopwatch]::StartNew()
Start-Sleep -Seconds 30
$venuProcess.Refresh()
$elapsed = $timer.Elapsed.TotalSeconds
$cpuDelta = $venuProcess.TotalProcessorTime.TotalSeconds - $cpuStart
"Average CPU: {0:N2}%" -f (100 * $cpuDelta / $elapsed / $logicalProcessors)
```

Repeat each sample three times. If CPU remains high, record a CPU Usage sampling
trace with Windows Performance Recorder and inspect Venu's stacks in Windows
Performance Analyzer. In particular, distinguish the overlay thread's
DirectWrite/GDI/Direct2D work from the Settings thread's egui/OpenGL work and
the media poller's WinRT calls before choosing the next optimization.

## Split pill, satellite pods and shape settings

These were designed to cost nothing while they are off and as little as
possible while they are on.

- **No new windows.** Pods and split segments are drawn inside the notch's
  existing layered window. The window's layout frame was already sized to the
  open panel, several times wider than the resting pill; it now also reserves
  the pill's split and pod footprint once, in `compute_placement`, so nothing
  is reallocated while they animate. The blit is still trimmed to what is
  drawn (`visible_rect` now takes the pods in).
- **One backdrop capture** (before Windows 11; later versions blur in
  `src/underlay.rs` without capturing). Glass themes capture the desktop once over the
  bounding box of the notch and its pods, and fill every silhouette from that
  bitmap, instead of one capture per slab.
- **Gated like everything else.** Segments and pods are part of `FrameKey`
  (`scene`, `pod_content`). While they are still, no frame is painted for them.
- **Pods never animate on their own.** A timer or agent pod changes once a
  second; a calendar pod once a minute; the media pod only when the track or
  play state changes. None of them reports ambient motion, so a pod can never
  hold the notch at the ~11 fps ambient cadence.
- **Throttled readers.** What pods could show (timer, media, calendar, agent
  activity) is re-read at most twice a second (`POD_POLL`), and not at all with
  pods off; the media title and calendar lookups allocate, so they are kept off
  the per-tick path. The agent pod's frame key reads elapsed seconds without
  cloning anything.
- **Shape settings are free.** Corner radii and shoulders feed the same outline
  the notch always built; outline, sheen and shadow strengths scale the theme's
  palette once per painted frame.
- **Live data only while visible.** A face in a split segment counts as on
  screen for the frame key, so (for example) Stats sampling and the clock key
  run only while that segment is actually showing.

## Controls, Shelf, Clipboard and the live wave

- **Hover costs what it did.** Click/hover opening, the hover delay, the
  fly-by check and the peek grow are arithmetic on the cursor position the
  notch already read every tick. Full-screen state (`SHQueryUserNotificationState`)
  is read at most once a second.
- **The mouse hook stays one compare for moves.** The trigger and the
  outside-click watch only look at button presses; modifier keys are read only
  on a left press while a modifier trigger is set.
- **Shortcuts are `RegisterHotKey`**, delivered as window messages: no keyboard
  hook, nothing per keystroke.
- **The menu is drawn by the notch** inside its existing layered window: no
  extra window, surface or blit. It exists only while open or fading, and
  repaints only while it moves (open, close, the highlight sliding).
- **Hover and press feedback** reuse the targets clicks already hit-test; the
  highlight and ripple are springs in the frame key, so a still panel under a
  still cursor paints nothing.
- **Shelf work happens off the render thread.** One thread lists the peeked
  folder, checks pinned paths and asks the shell for icons, only while the
  Shelf is in the deck. It sleeps on a folder change notification, not a
  timer. Icons are uploaded to Direct2D once and cached per surface.
- **Clipboard history is event-driven.** A message-only window registered with
  `AddClipboardFormatListener` is told about each copy; nothing polls. Off by
  default, and the thread does not exist while off.
- **The live wave is the one new moving thing.** While music plays and a wave
  is on screen, the default output's peak meter (`IAudioMeterInformation`, a
  shared-memory read) is sampled every 40 ms and the bars repaint at about
  20–25 fps. Paused, hidden or switched off (Slides › Now Playing), it costs
  nothing and the meter is released.
- **The player's timeline repaints once a second** while the player is open,
  from a position the media poller anchors; the poll itself does not cause a
  repaint unless the track, state or position (a seek) actually changed.

## Closing keys, right-click and the pill's music controls

- **Esc, the arrows and Enter are `RegisterHotKey`s held only while needed**:
  Esc while the panel or menu is open, the arrows and Enter while the menu
  is. Nothing listens to the keyboard otherwise.
- **Right-click is read by the existing mouse hook** (a button press, never
  a move), so the menu works with click-through on.
- **The menu's glass** reuses the notch's backdrop capture and glass
  painter for the card's rectangle, only while the menu is on screen.

## Frame pacing (issue #21)

- **The old loop ran at 30–60 fps, never more.** It waited 16 ms with a
  millisecond timeout, and Windows' default timer only wakes every ~15.6 ms,
  so many waits lasted 31 ms. Measured on a dev PC: 38 fps.
- **Frames now wait on a high-resolution waitable timer**
  (`CREATE_WAITABLE_TIMER_HIGH_RESOLUTION`, Windows 10 1803+). It wakes within
  about half a millisecond and does not raise the system-wide timer
  resolution the way `timeBeginPeriod` would. Deadlines advance on a fixed
  grid, so wake-up lateness does not drag the rate down. Measured: 60, 144
  and 240 fps hit exactly (`frame_rate_measured_pacing_reaches_the_target`,
  ignored by default).
- **The rate comes from Preferences › Animation.** Match screen (default)
  reads the notch monitor's refresh rate every 2 s via
  `EnumDisplaySettingsW`; Custom is capped at that rate; Save battery caps
  both at 60. Range 30–240.
- **Idle cost is unchanged.** The rate only applies while something moves;
  a still overlay keeps the 32 ms idle poll and paints nothing. Long-running
  motion (Moving text, banner strips, continuous border effects) does paint
  at the chosen rate, which is what Save battery is for.

## Hidden Settings and the banner

- **A hidden window must not poll.** eframe 0.29 switched its event loop to
  `Poll` for every due repaint and went back to `Wait` only once the frame
  was painted. Windows sends no `WM_PAINT` to a hidden window, so closing
  Settings to the tray could keep a whole core busy. `vendor/eframe` waits
  in that case (`VENU PATCH` in `src/native/run.rs`).
- **The banner is drawn once.** `overlay/gpu_strip.rs` hands the finished
  text to DirectComposition with a looping animation. Venu redraws only when
  the text, look or size changes, and does nothing per frame.
- **Lower frame rates and the fallback run on the banner's own clock** in
  `run_overlay_thread`, so a moving banner no longer runs the notch, Dock and
  Switch Windows at the animation rate too.
- **Staying on top costs a check, not a move.** The strip is raised only when
  another window covers it, not on every frame.
- **Settings repaints on change.** The notch and Dock ask for a frame when
  they change a setting. A 2 s repeat (1 s on Widgets) covers the rest.
- **`tests/startup_smoke.rs` guards this.** It fails when Venu uses more than
  a quarter of a core in the tray or after Settings closes, or half a core
  with a banner on. The limits are wide because CI runs a debug build, often
  without a graphics device. They catch a busy loop, not a small regression.
  Quit Venu before running it: only one copy can run.
- **Measured on a dev PC (debug build, 120 px/s).** Hidden window with a
  repaint due: 98.4% of one core before, 0.0% after
  (`tests/hidden_window.rs`). One top strip in Venu itself: 9.9% drawn every
  frame, 2.6% stepped at 60 fps, too little to measure when the compositor
  scrolls it (`banner_probe`). Both are ignored by default because they open
  windows. The compositor's own work is in `dwm.exe` and was not measured.
- **Moving notch text is drawn once too.** When it has settled,
  `notch/text_strip.rs` shows it in a click-through window above the notch
  and Windows scrolls it. The notch takes it back, at the same position, when
  anything about it changes. It keeps drawing the text itself while the notch
  is moving, a menu is open, the chosen frame rate is below the screen's, or
  the notch blurs a sample of the screen itself (before Windows 11).
- **Measured in `text_strip_probe` (debug build, 120 Hz):** 11 to 19% of one
  core drawn, about 1% when Windows scrolls it, 0.5% for text that stands
  still. The text is within 1 px of where it should be when taken back.
  `dwm.exe` averaged 22% drawn and 24% scrolled over five alternating rounds,
  against 20% with no notch on a busy desktop, so any difference there is
  within the noise.
- **The breathing dot repaints 4 times a second**, not 11 (`PULSE_FRAME`).
  Only the Status widget, and Notifications with something unread, show it.
