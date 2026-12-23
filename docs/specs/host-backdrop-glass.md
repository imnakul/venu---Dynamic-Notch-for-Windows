# Windows-drawn glass (host backdrop) — spec
- Tier: complex · Snapshot: c384bef, 2026-12-19
- Branch: continue on `feat/venu-dock` (the user's current branch) unless told otherwise.

## As built (2026-12-24)
Where this section differs from the rest of the spec, this section wins.
- `src/underlay.rs` replaces `src/compose/`. Each existing layered window stays
  as it is and gets one click-through window directly beneath it, holding only
  the host-backdrop blur clipped to the glass. There is no input/visual split,
  surface upload, WARP device, `move_into`, hit region or device-loss path, so
  AC-4, AC-5, AC-13, AC-14 and AC-16 need no new code.
- Shadows and anything else under a glass shape are cut out before the tint
  (`underlay::punch`), which covers I3.
- Control Center and the Switch Windows plate and hint, missing below, are
  covered too: they share the Dock’s `Layer`.
- Before Windows 11 the sampled blur and its capture exclusion stay
  (`BackdropCache` is not deleted), instead of the tint-only fallback in I8
  and the Accent path in AC-15. I1 and AC-2 therefore hold on Windows 11 only.
- With transparency off or energy saver on, a solid fill replaces the blur.
- On-screen probes: `cargo test glass_is_in_screenshots -- --ignored --test-threads=1`.
- Not checked yet: the manual checks at the end, mixed-DPI monitors, Windows 10.

## In plain words
Today the Dock, the clock/tray panel, the Dock menus, the window previews,
the notch (Frosted, Blurred and Acrylic looks) and the flash all disappear
from screenshots, screen recordings and screen sharing. After this change
they show up in all of them, glass included. The frosted look stays, but
Windows itself now draws the blur, so the three blurred notch looks will
differ only in their tint, not in how strong the blur is. Nothing else
looks or behaves differently: clicks, drag and drop, animations and the
Settings preview stay as they are. It ships in four parts: Dock and
tray first, then menus and previews, then the notch, then the flash.

## Goal and user story
As a Venu user I can take a screenshot, record my screen or share it in a
call and see Venu's Dock, notch and panels exactly as I see them, glass blur included.

## Scope
- A shared composition module (`src/compose/`) on the overlay thread that
  creates one `Windows.UI.Composition` compositor and the glass windows built on it.
- Every Venu glass surface moves to it: Dock (`dock::render::Layer`, tray
  panel, Dock menus, previews), notch (all themes; only blur themes get
  the backdrop), flash (Frosted and Blur backgrounds).
- Every `WDA_EXCLUDEFROMCAPTURE` call and the self-screenshot blur
  (`BackdropCache`) are removed.
- A solid fallback when Windows transparency is off, energy saver is on,
  or the host backdrop is not supported.
- Copy, CHANGELOG and announcement card updates.

## Out of scope
- New looks, new blur strength settings, or new themes.
- The Settings window (egui) and its live preview: it keeps painting
  offscreen without a backdrop.
- The Genie animation windows (`src/dock/genie.rs`) and the floor
  reservation window: they draw no glass.
- GPU (hardware) D3D devices. WARP only (see Decisions).

## Current behavior
Facts confirmed at c384bef:
- `src/notch/backdrop.rs`: `BackdropCache::sample` takes a GDI `StretchBlt` from
  the screen DC behind the window and downscales it. That is the blur. Because
  it would capture itself, each window first calls `exclude_from_capture(hwnd)`
  (about :268, `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)`). That
  same flag hides the window from every screenshot and recorder.
- Dock family: `src/dock/render.rs:189` `Layer::new(tray)` creates a
  `WS_EX_NOACTIVATE|TOOLWINDOW|TOPMOST|LAYERED` popup ("VenuDockSurface",
  wndproc `super::proc`, `DragAcceptFiles` unless `tray`) and sets
  `blur = exclude_from_capture(hwnd)` at :224. `Layer::glass` (:245) resamples every 250 ms or when
  `at` moves (downscale 14, brush opacity 0.72), then fills the tint and
  calls `sheen`. `begin` (:288) returns the `ID2D1DCRenderTarget`.
  `present`/`present_alpha` (:300/:302) call `UpdateLayeredWindow(ULW_ALPHA)`.
  `Layer::draw` (:325) fills near-zero-alpha rects between raised icons at
  :335–358 so clicks there hit the Dock and not the desktop.
- `Layer::new` users: Dock `src/dock/mod.rs:361`, menu `src/dock/menu.rs:188`,
  preview `src/dock/preview.rs:384`, tray `src/dock/status.rs:297`; tests at
  `src/dock/taskbar.rs:267`, `src/dock/tests.rs:116/250/326`,
  `src/dock/preview.rs:671`. `glass` callers: `render.rs:363`, `menu.rs:465`,
  `preview.rs:480`, `status.rs:342`. Each draws its shadows before calling
  `glass` (for example `menu.rs:452–460`).
- `menu.rs:446` sets a grow transform on the target before drawing, so the
  glass shape is scaled by the target transform. `menu.rs:557` fades with
  `present_alpha`.
- Notch: `src/notch/window.rs:555` layered window; `capture_excluded`
  field (:348, :420, :527); :1150–1172 turns exclusion on for
  Frosted/Blurred/Acrylic; `visible_rect` (:667) trims the window every frame
  to the drawn area (its comment says this avoids a black slab in screenshots
  under exclusion); present at about :2165–2225 calls `painter.paint(...,
  origin, self.capture_excluded, menu)` and then `UpdateLayeredWindow` on the visible sub-rect.
- `src/notch/paint.rs:655` `paint(...)`: `BeginDraw`/`Clear`, then pod and
  main shadows via `paint_shadow` (:1289), then at :739 `if
  self.pal.blur_backdrop && may_capture` gathers slab and pod geometries and
  calls `paint_backdrop` (:1118), then `paint_glass`. `paint_panels.rs:217`
  `paint_menu` draws its shadow (:255–260), then the backdrop if `may_capture` (:263).
- Themes: `src/notch/theme.rs` `blur_backdrop`/`blur_downscale`: Frosted
  true/8, Blurred true/18, Acrylic true/12, others false/0.
- Flash: `src/flash/window.rs:133–143` excludes when
  `cfg.bg_kind.samples_desktop()` (Frosted, Blur; `src/config.rs:2078`);
  `src/flash/renderer.rs:236` owns a `BackdropCache`; `fill_blurred` (:952) samples it.
- `src/gui/banner_flash_pages.rs:844–852` tells the user the flash is
  "kept out of screenshots and screen sharing" while Frosted or Blur is on.
- `src/main.rs:157–240` `run_overlay_thread`: one "Venu overlay" thread,
  `CoInitializeEx(COINIT_APARTMENTTHREADED)`, creates `NotchManager`,
  `FlashManager` and `dock::Manager`, runs a `PeekMessageW` loop with
  `FrameTimer`, and ticks all of them. All glass windows live on this thread.
- `src/notch/surface.rs`: `D2DSurface` is a DC render target on a 32-bit
  premultiplied BGRA DIB, thread-local `ID2D1Factory`, scale via `SetDpi`
  (:118–131), `read_rgba` for tests and the Settings preview.
- Settings preview (`src/notch/preview.rs:263/299`, `src/gui/notch_preview.rs`)
  calls the real notch painter offscreen; its blur themes never sample.

## Proposed behavior and invariants
Each glass surface becomes two windows:
1. **Input window**: the existing hwnd, same class, wndproc, `DragAcceptFiles`
   and position logic. Its ex-style becomes `WS_EX_NOREDIRECTIONBITMAP |
   TOOLWINDOW | TOPMOST | NOACTIVATE` (no `LAYERED`), so it is invisible but
   still gets the mouse. A window region (`SetWindowRgn`) limits clicks to the
   drawn shape.
2. **Visual window**: a new click-through popup (`WS_EX_NOREDIRECTIONBITMAP |
   TOPMOST | TOOLWINDOW | NOACTIVATE | LAYERED | TRANSPARENT`) sized to a
   fixed canvas. It holds a composition tree:
   `root (opacity) → under sprite → backdrop sprite(s) → over sprite`.
   - under/over sprites show `CompositionDrawingSurface`s filled from two
     `D2DSurface` DIBs (what is drawn before the glass, and what is drawn after it).
   - Each backdrop sprite uses `Compositor::CreateHostBackdropBrush()` at
     opacity 0.72, clipped with a `CompositionGeometricClip` whose path is the
     exact glass shape.

Invariants:
- I1. No Venu window ever has a display affinity other than `WDA_NONE`.
- I2. The painters keep drawing on `D2DSurface` (DC render target). Only the
  presenter changes. Settings preview, PNG dumps and pixel tests keep working.
- I3. The blur appears only inside the glass shape. Shadows never sit under
  the backdrop (they go to the under surface).
- I4. Everything for one frame (surface uploads, clips, offsets, opacity) is
  set in the same overlay-thread iteration, so it commits as one batch.
- I5. The visual window is moved or resized only when its canvas changes
  (monitor, work area, DPI, config). Per-frame motion moves sprites, not windows.
- I6. The host backdrop is enabled on a visual window once, before the
  desktop target is created, and never re-applied to a live window.
- I7. Hide and show always apply to both windows of a surface.
- I8. If the compositor can't be created, Venu still runs. It uses the
  legacy presenter (today's layered window and `UpdateLayeredWindow`) with no
  blur and no exclusion.

## States and transitions
| State | Event | Next state | What the user sees |
|---|---|---|---|
| Startup | compositor created | Composed | Glass with Windows blur; visible in captures |
| Startup | compositor creation fails | Legacy | Today's look minus the blur (tint only); visible in captures |
| Composed, Blur | transparency off / energy saver on (seen within 1 s) | Composed, Solid | Backdrop sprites hidden; tint-only look (same as today's no-capture path) |
| Composed, Solid | transparency on and energy saver off | Composed, Blur | Blur back on the next frame |
| Composed | backdrop unsupported (Windows 10 before 1903) | Composed, Solid permanently | Tint-only look |
| Composed | `BeginDraw` returns `DXGI_ERROR_DEVICE_REMOVED` / `D2DERR_RECREATE_TARGET` | Rebuilding | Last committed frame stays on screen |
| Rebuilding | shared device recreated next tick | Composed | Normal |
| Any shown | surface hides | Hidden | Both windows hidden; no leftover blur rectangle |
| Composed | monitor / DPI / work-area change | Composed | Canvas resized once, then redrawn |

## Acceptance criteria
- AC-1. Given the Dock is shown over a striped window, when the screen is
  read with GDI (`GetDC(NULL)` + `GetPixel`), then the area inside the
  plate is blurred (neighbour-pixel contrast at most 20 % of the bare stripes)
  and differs from the bare stripes. This proves the Dock and its blur are in the capture.
- AC-2. Given any combination of Dock, tray panel, Dock menu, preview, notch
  (every theme) and flash (every background) is shown, when
  `GetWindowDisplayAffinity` is read for every Venu hwnd, then it returns `WDA_NONE`.
- AC-3. Given AC-1's setup, then pixels 4 px or more outside the plate's
  glass shape keep at least 90 % of the bare-stripe contrast (the clip works).
- AC-4. Given the Dock is shown, when the mouse is over the plate or over a
  raised icon slot, `WindowFromPoint` returns the Dock input hwnd. When it
  is 2 px above the highest slot's top or 2 px outside the plate sideways,
  it returns the window below.
- AC-5. Given the Dock, when a file is dropped on an icon, then the existing
  drop handling runs (the input window keeps `WS_EX_ACCEPTFILES`).
- AC-6. Given Composed/Blur, when `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\EnableTransparency`
  becomes 0, then within 1 s no backdrop sprite is visible and the plate
  shows only its tint. Setting it back to 1 restores the blur within 1 s.
- AC-7. As AC-6, for energy saver (`GetSystemPowerStatus().SystemStatusFlag == 1`).
- AC-8. Given a Dock menu fading out with `present_alpha(…, a)`, then the
  root visual opacity is `a / 255` and the blur fades with the content.
- AC-9. Given any shown surface, when it hides, then `IsWindowVisible` is
  false for both its input and visual windows.
- AC-10. Given the notch in Frosted, Blurred or Acrylic with flared shoulders
  (`flare > 0`) and two pods, then the blur fills exactly the slab and pod
  shapes (AC-3 probe on the slab interior and on a point outside the flare
  curve), and a GDI capture shows no black or empty rectangle around the notch.
- AC-11. Given the existing painter tests, Settings preview tests and PNG
  probes, when run after the change, they all pass unchanged.
- AC-12. Given the flash with Frosted or Blur, when it shows, then it appears in a GDI capture and AC-2 holds. The Settings note about screenshots is gone.
- AC-13. Given `compose::Shared` fails to initialise (forced by a test-only
  switch), then every surface still shows through the legacy presenter and
  AC-2 holds.
- AC-14. Given a Dock menu with its shadow, then a pixel in the centre of the
  glass reads the same (±2 per channel, read from the over surface's DIB) as
  with the shadow loop disabled.
- AC-15. Given Windows build 18362–22000, then the host backdrop is enabled
  through `SetWindowCompositionAttribute(ACCENT_ENABLE_HOSTBACKDROP = 5)`
  exactly once, at visual window creation. Given build 22000 or later, it uses
  `DwmSetWindowAttribute(DWMWA_USE_HOSTBACKDROPBRUSH = 17, TRUE)`. Given earlier builds, the mode is Solid.
- AC-16. Given nothing changed between two ticks, then `GlassWindow::frame` uploads nothing.

## Ordering contracts
**Frame present (every surface):**
1. The painter draws into the over `D2DSurface`. At the glass call it moves
   what is already drawn (the shadows) into the under surface, clears the over
   surface and records the glass shape in device pixels (see the plan for `split`).
2. `EndDraw` both surfaces.
3. If a surface's frame counter changed, resize its drawing surface when the
   content size grew, then upload: `BeginDraw` on the drawing surface, `SetDpi(96, 96)`, translate
   by the returned offset, `Clear(transparent)`, draw the DIB as a bitmap,
   `EndDraw`.
4. Update backdrop sprites: count, offset, size and clip. Build a new
   `CompositionPath` only when the shape changed. Hide spare sprites.
5. Set the sprite offsets (`content_at - canvas_origin`) and the root opacity.
6. Show only when the surface was hidden: show the visual window first,
   then the input window. All of steps 3–6 happen in the same tick (I4).
- Stale work: none can arrive later. Everything is synchronous on the
  overlay thread, and composition commits at the end of the iteration.

**Hide:** hide the input window first (no clicks on an invisible surface),
then the visual window. Sprites keep their last content for the next show.

**Visual window creation:** create the hwnd → enable the host backdrop once
(AC-15) → `ICompositorDesktopInterop::CreateDesktopWindowTarget(hwnd, true)` →
build the root and sprites → set `target.Root`. If any step after the hwnd fails,
destroy the hwnd and use the legacy presenter for this surface.

**Destruction:** clear `target.Root`, drop the target and visuals, then
`DestroyWindow(visual)`, then the input window.

**Device lost:** set a `lost` flag on `Shared`. On the next tick, build a new
WARP device, `ID2D1Device` and `CompositionGraphicsDevice` first, then
recreate each window's drawing surfaces and mark them dirty. Drop the old
device last. Until then nothing new is uploaded and the last frame stays.

**Canvas change (monitor, DPI, work area):** `SetWindowPos(visual, canvas)`
first, then the new sprite offsets, then the frame.

**Fallback re-check:** at most once per second in `tick`. A change affects
the next frame only.

## Implementation plan
Phases ship one at a time. Each phase removes the exclusion for its own
surfaces and must leave the build, tests and clippy green.

### Phase 1: shared module, Dock and tray
- `Cargo.toml`: add `windows` features `implement`, `Foundation`,
  `Foundation_Numerics`, `Graphics`, `Graphics_DirectX`, `System`,
  `UI`, `UI_Composition`, `UI_Composition_Desktop`,
  `Win32_System_WinRT_Composition`, `Win32_System_WinRT_Graphics_Direct2D`.
  Use the exact names found in windows 0.58's `Cargo.toml`. `windows-0.58.0`
  is in the local cargo registry; the working spike at
  `E:\Developing\Temptesting\venu-glass-spike` shows the needed set.
- `src/compose/mod.rs`: `Shared` is a thread-local, lazily created (`Option<Rc<Shared>>`). Fields:
  - the `DispatcherQueueController` from `CreateDispatcherQueueController(DQTYPE_THREAD_CURRENT, DQTAT_COM_STA)`;
  - the `Compositor`;
  - a WARP `ID3D11Device` (`D3D11_CREATE_DEVICE_BGRA_SUPPORT`);
  - an `ID2D1Device` created from the same thread-local factory as `D2DSurface`
    (cast to `ID2D1Factory1`), exposed from `surface.rs`;
  - the `CompositionGraphicsDevice` from `ICompositorInterop::CreateGraphicsDevice`;
  - `lost: Cell<bool>`.
  
  It also owns `pub fn mode() -> GlassMode`, cached and refreshed at most once a second.
- `src/main.rs:157–240`: call `compose::init()` right after
  `CoInitializeEx`, before the managers are created, and keep the controller
  alive until the thread exits. The existing `PeekMessageW` loop already pumps
  the queue.
- `src/compose/policy.rs` (pure):
  - `GlassMode { Blur, Solid }`;
  - `fn decide(transparency: bool, energy_saver: bool, method: Option<HostBackdropMethod>) -> GlassMode`;
  - `enum HostBackdropMethod { Dwm, Accent }`;
  - `fn method_for_build(build: u32) -> Option<HostBackdropMethod>`: 22000 or later is `Dwm`, 18362–21999 is `Accent`, earlier is `None`. Read the build with `RtlGetVersion`.
- `src/compose/clip.rs`: a `#[implement(IGeometrySource2D,
  IGeometrySource2DInterop)]` wrapper around `ID2D1Geometry` (pattern from the
  spike; in 0.58 the traits are implemented on `<Name>_Impl`), and
  `fn path(compositor, geometry) -> CompositionPath`. For several shapes, wrap
  them in an `ID2D1GeometryGroup` with `D2D1_FILL_MODE_WINDING`. If composition rejects
  a group, union them with `CombineWithGeometry` into one `ID2D1PathGeometry` (Assumption A2).
- `src/compose/window.rs`: `GlassWindow` owns the visual hwnd, target, root,
  under/over sprites and drawing surfaces, a `Vec` pool of backdrop sprites,
  the last uploaded frame counters and the last clip geometries. API:
  - `new(canvas: RECT) -> Result<Self>`
  - `set_canvas(RECT)`
  - `frame(&mut self, under: &D2DSurface, over: &D2DSurface, shapes: &[ID2D1Geometry], content_at: POINT, opacity: f32)`
  - `show()`, `hide()`
  
  It follows the ordering contracts above. Shapes are in content device pixels.
  The backdrop sprite opacity is 0.72; when `GlassMode::Solid`, no backdrop
  sprite is visible.
- `src/notch/surface.rs`:
  - add `pub fn frame(&self) -> u64`: a counter bumped on every `EndDraw`, through a new `end_draw` helper or by the callers.
  - add `pub fn move_into(&mut self, other: &mut D2DSurface)`: `Flush` this target, `ensure` the
    other to the same size, copy the DIB bytes, then `Clear(transparent)` on this target.
  - expose the factory as `ID2D1Factory1` for `Shared`.
- `src/dock/render.rs`, `Layer`:
  - Fields: add `under: D2DSurface`, `glass: Option<GlassWindow>`,
    `shapes: Vec<ID2D1Geometry>`, `split_done: bool`. Remove `cache`,
    `sample` and `blur`.
  - `new` (:189): when `compose::Shared` exists, create the hwnd with the input ex-style
    (Proposed behavior 1) and a `GlassWindow` whose canvas is the
    monitor rect of the Dock (Dock: the full monitor width and height
    so magnification, menus and previews never leave it). Otherwise keep
    today's layered style (legacy). Remove the `exclude_from_capture` call.
  - `begin` (:288): also clear `shapes` and set `split_done = false`.
  - `glass` (:245):
    - In composed mode, on the first call per frame: `surface.move_into(&mut under)`
      (shadows go under), set `split_done`, and push the rounded rect geometry
      transformed by the target's current transform and DPI scale into
      `shapes` (`ID2D1Factory::CreateTransformedGeometry`). Then fill the tint and
      `sheen` exactly as today. A later call in the same frame only pushes its shape.
    - In legacy mode or Solid: tint and sheen only.
  - `present_alpha` (:302): composed → `glass.frame(&under, &surface,
    &shapes, at, alpha / 255.)`, then size and move the input window to
    `at`/`size` and apply the hit region. Legacy → today's `UpdateLayeredWindow`.
    When `split_done` is false, the under surface is uploaded empty once (or its sprite hidden).
  - Hit region: add `pub fn set_hit(&mut self, rects: &[RECT], rounded: Option<(RECT, i32)>)`
    building an `HRGN` (`CreateRoundRectRgn` for the plate, `CreateRectRgn` for
    slots, `CombineRgn(RGN_OR)`), then `SetWindowRgn(input, rgn, false)` only when the
    rects changed. Dock `draw` (:325) calls it with the plate and the raised
    slot rects it computes at :337–358, and keeps the near-zero fills only in legacy mode.
    Menu, preview and tray call it with their plate rect.
  - Hide paths (`mod.rs:811/920` and every `ShowWindow(..., SW_HIDE)` on a
    `Layer` hwnd): route through a new `Layer::hide()` that does input then visual (I7).
- `src/dock/status.rs:297/342`: no change beyond `set_hit`. The tray uses the shared `Layer`.
- Tests that call `Layer::new` run on test threads without `compose::init`,
  so they get the legacy presenter and keep reading `surface.read_rgba()`.

### Phase 2: Dock menus and previews
- `src/dock/menu.rs:188/465/557` and `src/dock/preview.rs:384/480/614`: no
  drawing changes. They already call `begin` → shadows → `glass` → content
  → `present(_alpha)`. Add `set_hit` with the visible plate rect, scaled by
  the grow factor `k` for the menu (`menu.rs:439–452`). Verify AC-14 on the menu.

### Phase 3: notch
- `src/notch/paint.rs:655`: replace `may_capture: bool` with `split:
  Option<&mut GlassSplit>`. Define `pub struct GlassSplit { pub under: D2DSurface, pub shapes: Vec<ID2D1Geometry> }` in `paint.rs`.
  At :739, when `self.pal.blur_backdrop` and `split` is `Some`:
  `surface.move_into(&mut split.under)`, then push the slab and pod geometries
  (already built there), translated by the device scale, into `split.shapes`.
  Do not call `paint_backdrop`. When `split` is `None` (Settings preview,
  tests, legacy, Solid), behave as today with `may_capture = false`.
- `src/notch/paint_panels.rs:217/263`: same change for the menu card. It
  reuses the same `GlassSplit`: the card shape is pushed. If the main split
  already happened this frame, do not call `move_into` again; the card's
  shadow stays in the over surface (Decision D6).
- `src/notch/window.rs`:
  - :555 input ex-style in composed mode;
  - remove `capture_excluded` (:348/:420/:527) and the block at :1150–1172;
  - the `GlassWindow` canvas is the full placement frame
    (`placement.x/y/w/h`), changed only when the placement changes;
  - present (:2165–2225) paints the full placement into the over surface
    and calls `glass.frame(...)` with `content_at = (placement.x, placement.y)`;
  - in composed mode `visible_rect` (:667) feeds only the hit region
    (slab ∪ pods ∪ menu card, from the same geometry the painter uses) and
    the input window's size. Delete the black-slab comment. Legacy keeps
    today's trimming.
- `src/notch/preview.rs:299` and the Settings preview call `paint(..., None, ...)`.
- `src/notch/theme.rs`: keep `blur_downscale` only if something else still reads it; otherwise delete it (clippy will say).

### Phase 4: flash, then cleanup
- `src/flash/window.rs:133–143`: delete the affinity block. The window becomes
  input/visual like the others; the canvas is the monitor rect.
- `src/flash/renderer.rs:236/952`: drop `BackdropCache`. `fill_blurred` becomes
  the split point (move_into plus push the rounded rect). Solid/legacy draws
  the existing non-desktop fill for that background.
- `src/gui/banner_flash_pages.rs:844–852`: delete the screenshot note and its `if`.
- `src/notch/backdrop.rs`: delete `BackdropCache`, `exclude_from_capture`
  and `include_in_capture` once nothing uses them. A grep for
  `EXCLUDEFROMCAPTURE|exclude_from_capture|BackdropCache` over `src/` must return nothing.
- CHANGELOG Unreleased, under the existing Dock entry, add this line:
  "Venu's Dock, notch, menus, previews and flash now appear in screenshots,
  screen recordings and screen sharing. Windows now draws the glass blur."
- `src/gui/announcements.rs`: add the same sentence as a bullet on the
  `glass-dock` card.

## UI details
- No new controls. One string is removed (Phase 4). The look matches today:
  backdrop opacity 0.72 under the same tint and sheen.
- Visible change, accepted by the user (1B): the blur strength is Windows'
  fixed level, so Frosted (8), Blurred (18) and Acrylic (12) no longer differ
  in blur strength, only in tint.

## Skills to load
desktop-app, testing, diff-review (after implementation).

## Test matrix
| AC or risk | Level | File | Scenario |
|---|---|---|---|
| AC-15, fallback | unit | `src/compose/policy.rs` | `method_for_build` at 17763, 18362, 19045, 21999, 22000, 26100; `decide` for all 8 bool/method combinations |
| AC-4 | unit | `src/dock/render.rs` tests | region rect builder: plate + raised slots produce the expected rect list; a point 2 px above the highest slot is outside |
| AC-16 | unit | `src/compose/window.rs` tests | an unchanged frame counter means no upload (counter-based helper, pure) |
| `move_into` | unit | `src/notch/surface.rs` tests | draw red, `move_into` → under reads red, over reads transparent; sizes match |
| AC-14 | unit | `src/dock/tests.rs` | menu drawn with and without shadows: centre pixel of the over DIB equal ±2 |
| AC-11, I2 | existing | all current tests | `cargo test` green, unchanged |
| AC-1, AC-3 | ignored probe | `src/dock/tests.rs` `probe_glass_capture` | on the overlay-like thread: `compose::init`, striped window, Dock layer composed, GDI contrast inside ≤ 20 % and outside ≥ 90 % of bare (method from the spike) |
| AC-2 | ignored probe | `src/dock/tests.rs` `probe_no_affinity` | create each surface, `GetWindowDisplayAffinity == WDA_NONE` |
| AC-9 | ignored probe | `src/dock/tests.rs` | show then hide: both hwnds invisible |
| AC-10 | ignored probe | `src/notch/` tests | flared Frosted notch over stripes: inside blurred, outside flare curve sharp |
| AC-12 | ignored probe | `src/flash/` tests | flash Blur shows; affinity `WDA_NONE`; centre contrast blurred |
| AC-13 | unit | `src/compose/mod.rs` | a forced-failure switch makes `Shared::get()` return `None`; `Layer::new` then builds a layered window |
| I1 | grep | Verification step | no affinity or capture-blur code left in `src/` |

## Verification
- Implementer runs, per phase: `cargo build`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test`, and the ignored probes for that phase
  (`cargo test probe_ -- --ignored --test-threads=1`), plus the existing genie,
  dock, reservation, panel, preview, popup, hover, chevron and settings probes.
- `grep -rn "EXCLUDEFROMCAPTURE\|exclude_from_capture\|BackdropCache" src` returns nothing after Phase 4.
- Later (not the implementer): a release build, and the manual checks below on Windows 10 and 11.

## Manual checks
- Snipping Tool (rectangle and window), Win+PrtScn, OBS (display capture),
  Xbox Game Bar recording, and a Teams or Meet screen share: Dock, tray,
  menu, preview, notch in all three blur themes and the flash are visible with blur.
- Toggle Settings › Personalization › Colors › Transparency effects, and energy saver.
- Per-monitor DPI (100 %/150 %), moving the Dock between monitors, unplugging a monitor.
- Click-through just above the plate and between magnified icons; drag a
  file onto a Dock icon; right-click menu grow and fade; preview hover linger.
- Windows 10 22H2 (Accent path): no dwm crash after an hour of use with theme changes.
- Flash at 4K: frame time stays under 8 ms on WARP (record the number in the report).
- `dxgkrnl` reset (Win+Ctrl+Shift+B): glass comes back within a second.

## Facts, decisions, assumptions
**Facts**
- F1. Spike (`E:\Developing\Temptesting\venu-glass-spike`, `cargo run --offline`):
  a `NOREDIRECTIONBITMAP|TOPMOST|TOOLWINDOW|NOACTIVATE|LAYERED|TRANSPARENT`
  window with `DWMWA_USE_HOSTBACKDROPBRUSH`, a `DesktopWindowTarget` and a
  host backdrop sprite clipped by a trapezoid `CompositionPathGeometry`
  (built from an `ID2D1PathGeometry` through `IGeometrySource2DInterop`)
  measured, with GDI on the screen DC: bare stripes contrast 127.0, inside the
  glass 0.1, outside the shape 131.9. The blur shows in a GDI capture, works
  on a never-activated window, and the path clip is exact.
- F2. Muelle (`E:\Developing\Temptesting\Muelle`) uses the same window split,
  a WARP D3D11 device, the host backdrop brush, a rounded-rect clip only, and
  solid glass when transparency is off or energy saver is on. Its Windows 10
  path enables `ACCENT_ENABLE_HOSTBACKDROP` once on a new window only,
  because re-applying it on a live window can crash `dwmcore`.
- F3. All glass windows are created and ticked on one thread (`src/main.rs:157–240`).

**Decisions**
- D1. Keep the painters on `D2DSurface` and upload the DIBs into
  composition drawing surfaces. *My take:* it is the same per-frame copy that
  `UpdateLayeredWindow` does today. It leaves the painters, the Settings
  preview and every pixel test untouched, instead of moving about 100 uses of
  `ID2D1DCRenderTarget` to a device context.
- D2. WARP device. *Common practice* (Muelle): it is stable and has almost no device loss. Drawing is already CPU (DC render target), so there is no regression.
- D3. A fixed canvas per visual window (monitor for Dock and flash, placement
  frame for the notch). *My take:* moving a composition window every frame can show its old position for one frame; moving sprites inside a still window cannot.
- D4. Shadows go to an under surface through `move_into` at the glass call.
  *My take:* it keeps the old stacking (shadow, then blur, then tint) with
  no call-site changes for the Dock family.
- D5. Window region for hits instead of alpha hit testing. Shadows stop
  catching clicks, which is a small improvement.
- D6. A notch menu card opened over the notch keeps its shadow in the over
  surface when the main split already happened. Its shadow lies over the
  notch's tint, not under a backdrop, so there is no visible difference.
- D7. Backdrop opacity stays 0.72 to match today's look.
- D8. Keep the legacy presenter only for "no compositor" and tests (I8).

**Assumptions** (check while implementing and report)
- A1. Venu is per-monitor DPI aware (the manifest), so composition sizes are in physical pixels.
- A2. `CompositionPath` accepts an `ID2D1GeometryGroup`. If it doesn't, union the shapes into one path.
- A3. `SetWindowRgn` on a `NOREDIRECTIONBITMAP` window limits hit testing as on a normal window.
- A4. `D2D1CreateFactory` on this thread returns a factory that casts to `ID2D1Factory1`.

## Open questions
- Q1. Is the fixed, Windows-level blur strength acceptable for Frosted,
  Blurred and Acrylic (the user locked 1B; restated for the record)? If not,
  a later spec could add a tinted noise layer to tell them apart.
- Q2. Should the flash (Phase 4) be included now or dropped? It is the most
  expensive surface at 4K. Default: included.

## Implementer report format
Per AC: done / partial / not done, with file:line or test name. Then: deviations, assumptions A1–A4 confirmed or not,
open questions, checks run with results (including the probe numbers for
AC-1/AC-3/AC-10 and the 4K flash frame time), files changed. Report after each phase.

## Handoff retro
(Filled in after implementation.)
