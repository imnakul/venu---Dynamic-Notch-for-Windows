# Settings preview drawn by the real notch painter — spec
- Tier: complex · Snapshot: 8ec9696, 2026-12-14

## Goal and user story
### Feature previews, 2026-12-21 (snapshot `0c0034f`)

- A scrolling notch keeps requesting frames while the text moves. Static or hidden text can sleep.
- Dock shows the real icon order, tray, appearance settings and hover magnification. Clicking a preview never launches or switches apps.
- Switch Windows uses sample windows with the real carousel layout, gesture sensitivity, background and accent. Test wheel, swipe, reversal and reduced motion.
- Control Center has an independent page when enabled. Show the actual drawer with local sample controls, tray and alerts. Only tab navigation is interactive. Never read private window images or notifications or change desktop state.
- Keep the scene chooser, enlarge button and narrow layouts. Skip rendering for hidden pages. Verify navigation, motion, rendered images and build.

### Notch
The notch preview on the Settings stage (New View) looks exactly like the notch on the desktop, for every widget, shape, theme and state, and keeps matching after future changes to the notch, because it is drawn by the same Direct2D painter. It shows the user's real data: the song playing, CPU, the clock, the calendar, the timer.

## Scope
- The New View stage (`notch_preview::stage`): resting pill, split segments, pods, opening and closing, the open panel, the test alert, border effects, the shape-tile hover preview.
- A pure geometry module shared by the notch window and the preview.
- A preview renderer that owns its own `Painter`, `D2DSurface` and `NotchState` on the Settings thread.

## Out of scope
- The Classic view's small `notch_preview::show` preview, the shape thumbnails (`thumbnail`), `material`, `news_art` and the border-effect tiles. They stay egui drawings.
- Clicking things inside the previewed panel (music controls, toggles, shelf). Clicks there do nothing.
- Blurring the stage background under the Frosted, Blurred and Acrylic themes.

## Prerequisites
None.

## Current behavior
- The stage is an egui re-implementation of the notch: `src/gui/notch_preview.rs` `stage` (911–1620), `slab` (240), `paint_slab` (279), `sample` (400), `paint_pod_face` (418). Faces are sample strings (`sample`), music is three sample `TRACKS` (880) with sample transport buttons, Stats is one line instead of three columns, the Media pill has no controls. Open/close is an egui glide (`motion::animate`, `STAGE_OPEN_SECS` 0.25 / `STAGE_CLOSE_SECS` 0.20), not the notch's springs.
- The real notch draws through `Painter::paint` (`src/notch/paint.rs` 627–860) into a `D2DSurface` (`src/notch/surface.rs`), a DC render target over a top-down premultiplied BGRA DIB. The window computes the silhouette in `NotchWindow::current_shape` (`src/notch/window.rs` 773) and pods and segments in `build_scene` (883), from `NotchState` (`src/notch/state.rs` 46) and `Placement`. Slide sizes come from `slide_collapsed_size` / `slide_expanded_size` (348, 376); `pill_content_height` (329); `POD_CONTENT_H` (286).
- The alert pill reads `notify::global_store().active_toast` in three places in `paint.rs` (796, 871, 1398). The stage's test alert (`trigger_alert`, 834) must never reach the desktop notch (`src/gui/notify_pages.rs` 413–420).
- `Painter::new` spawns its own `MediaWatcher` thread (`paint.rs` 300; poll 900 ms, `media.rs` 23).
- The shadow's mask bounds are the surface size in pixels taken as DIPs (`paint_shadow`, `paint.rs` 1264–1280).
- Settings runs on the main thread (`main.rs` 325, eframe); the notch on the overlay thread, which holds the config write lock for each tick (`notch/mod.rs`).

## Proposed behavior and invariants
- The preview's pixels come from `Painter::paint` with the stage's config (including a hovered shape preset copy). No egui code draws the notch on the stage.
- Geometry is shared: `NotchWindow::current_shape`/`build_scene` and the preview call the same pure functions. With the same config and state they return the same `NotchShape` and `Scene`.
- Motion is the notch's: `NotchState::tick` drives expand, carousel, split segments, peek, marquee and border effects; pods use `step_pods`; the alert uses `toast_progress`.
- The preview never writes config, never touches `notify::global_store` and never sends media commands.
- One media poller per process: the notch and the preview share it.
- Rendering is crisp: the render target's DPI is `96 × stage scale × pixels_per_point`, and the image is placed on whole physical pixels.

## States and transitions
| State | Event | Next | User sees |
|---|---|---|---|
| Resting | pointer over the notch body for `hover_delay_ms` | Opening | pill peeks under the pointer, then opens with the notch's spring |
| Resting | Expanded chosen | Opening | opens |
| Open | pointer leaves and Resting chosen | Closing | closes with the spring |
| Resting | wheel ≥ 24 pt | Resting, other widget | `StageAction::Widget(next)`; the face changes with the carousel spring |
| Resting, split hovered segment | hover opens | Open onto that segment's widget | panel of that widget |
| Resting | Test alert pressed | Alert | the real alert pill (380 × 44) with the sample message and the glow, for the configured duration |
| Alert | pointer opens the notch | Open | alert pill gives way, as on the desktop |
| Any | renderer creation fails | Same | stage background, tools and hover still work; no notch picture; one `eprintln!` |

## Acceptance criteria
- AC-1 Given default config resting on Media, when the stage settles, then the preview's notch body (`PREVIEW_RECTS` body) is `slide_collapsed_size(Media)` scaled by the stage scale, within 1 pt. (False at snapshot: the stage used `native_size`, 300 vs `collapsed_width`.)
- AC-2 Given the stage open at 60 Hz frames, when Expanded is chosen, then the preview state's `expand` reaches 1.0 and the body equals `slide_expanded_size(Media)` × open scale within 1 pt; choosing Resting returns `expand` to 0.0. No config is written.
- AC-3 Given the glide mid-flight, when the target reverses, then the next frame's `expand` differs from the previous one by less than one frame of spring motion (no jump).
- AC-4 Given `NotchShape`/`Scene` from `notch::frame::shape`/`scene`, then `NotchWindow` uses exactly these functions (no second copy), and the existing window tests pass.
- AC-5 Given the sample alert triggered, when the stage is resting, then the preview's `toast_progress` goes to 1, the body widens to 380 × 44 and `notify::global_store().active_toast` stays `None`.
- AC-6 Given the D2D renderer, when one resting frame is rendered, then the pixel at the slab centre is opaque (alpha ≥ 200) and the image corners outside the shadow reach are fully transparent.
- AC-7 Given the notch window and the preview both alive, then only one media poll thread runs (`MediaWatcher::shared` returns the same instance while any holder lives).
- AC-8 Given a scale below 1 (`SetDpi`), then the shadow mask covers the whole surface (bounds in DIPs = pixels ÷ scale).

## Ordering contracts
- Per frame, on the Settings thread: read input → step the preview model (`dt` from egui time, clamped 0..0.1 s) → compute geometry → render into the surface → copy pixels into the egui texture (`TextureHandle::set`) → paint the image → set `PREVIEW_RECTS` → hover/wheel for the next frame. The texture is replaced only after a successful render; on a render error the last texture stays.
- The shared media watcher: a static `Weak`; `shared()` upgrades it or spawns a new one. The poll thread stops when the last `Arc` drops (existing `Drop`).
- The renderer lives in a thread-local on the Settings thread; it is created on the first stage frame and never sent across threads.

## Signatures
```rust
// src/notch/frame.rs (new; pure, moved from window.rs)
pub const POD_CONTENT_H: f32 = 18.0;
pub(crate) fn pill_content_height(cfg: &AppConfig, slide: SlideKind) -> f32;
pub fn slide_collapsed_size(cfg: &AppConfig, slide: SlideKind) -> (f32, f32);
pub fn slide_expanded_size(cfg: &AppConfig, slide: SlideKind) -> (f32, f32);
pub fn shape(cfg: &AppConfig, state: &NotchState, center_x: f32, top: f32) -> NotchShape;
pub fn scene(cfg: &AppConfig, state: &NotchState, shape: &NotchShape) -> Scene;
pub fn slide_shows(cfg: &AppConfig, state: &NotchState, kind: SlideKind) -> (bool, bool);
pub fn wave_on_screen(cfg: &AppConfig, state: &NotchState, scene: &Scene) -> bool;
pub fn reach(expand: f32, shape: &NotchShape) -> f32;

// src/notch/surface.rs
pub fn set_scale(&mut self, scale: f32);          // SetDpi(96*scale), kept across rebuilds
pub fn dip_size(&self) -> (f32, f32);             // pixels / scale
pub fn read_rgba(&self, out: &mut Vec<u8>);       // GdiFlush, BGRA→RGBA, premultiplied kept

// src/notch/media.rs
pub fn shared() -> Arc<MediaWatcher>;

// src/notch/paint.rs
pub enum ToastFeed { Live, Fixed(Option<ToastAlert>) }
pub toast: ToastFeed;                              // field on Painter, default Live
pub media: Arc<MediaWatcher>;                      // was MediaWatcher

// src/notch/preview.rs (new)
pub struct Drive { pub open: bool, pub resting: SlideKind, pub open_onto: Option<SlideKind>, pub peek: bool, pub toast: Option<ToastAlert> }
pub struct Model { pub state: NotchState, /* audio meter */ }
impl Model { pub fn new(cfg) -> Self; pub fn step(&mut self, cfg, drive: &Drive, dt: f32); pub fn geometry(&self, cfg) -> Geometry; pub fn moving(&self) -> bool; }
pub struct Geometry { pub shape: NotchShape, pub scene: Scene, pub size: (f32, f32) /* DIPs */, pub anchor: (f32, f32) /* slab centre-top in DIPs */ }
pub struct Renderer { surface: D2DSurface, painter: Painter }
impl Renderer { pub fn new() -> windows::core::Result<Self>; pub fn render(&mut self, cfg, model: &Model, geo: &Geometry, scale: f32, toast: Option<ToastAlert>, out: &mut Vec<u8>) -> windows::core::Result<([usize; 2], Motion)>; }
```

## Files
- May create or change: `src/notch/frame.rs`, `src/notch/preview.rs`, `src/notch/mod.rs`, `src/notch/window.rs`, `src/notch/surface.rs`, `src/notch/paint.rs`, `src/notch/media.rs`, `src/gui/notch_preview.rs`, `src/gui/notify_pages.rs` (alert duration), `src/gui/settings_tests.rs`, `CHANGELOG.md`, `src/gui/announcements.rs`, `docs/DESIGN.md`.
- Must not touch: config schema, the overlay marquee, `effect_preview`, `notch_pages.rs` previews.

## Implementation plan
1. Prefactor `frame.rs`: move `override_or`, `pill_content_height`, `POD_CONTENT_H`, `slide_collapsed_size`, `slide_expanded_size`, `blended_size`, `current_shape`, `build_scene`, `slide_shows`, `wave_on_screen` and the reach formula from `visible_rect` into free functions; the window methods call them with `self.placement.center_x`/`top`. Check: `cargo test --locked --bin venu` passes unchanged.
2. `MediaWatcher::shared` with a static `Mutex<Weak<MediaWatcher>>`; `Painter.media: Arc<MediaWatcher>`. Check: build; notch still shows music.
3. `ToastFeed` on `Painter`; a private `active_toast()` used at the three `active_toast` reads. Live clones from the store.
4. `D2DSurface`: keep the DIB bits pointer; `set_scale`, `dip_size`, `read_rgba`; `paint_shadow` bounds from `dip_size`. Check: notch unchanged at scale 1.
5. `preview.rs`: `Model::step` sets `active` to `resting` (or `open_onto` while open), `peeking`, calls `state.tick(cfg, target, dt)`, steps `toast_progress` toward 1 when a toast is given and the notch is not open, steps pods with every enabled pod kind as live (the old stage rule), measures nothing (`text_segment_width` from the renderer when present), and feeds `wave` from its own `AudioMeter` when `wave_on_screen`. `geometry` builds the shape at centre 0 / top 0, finds the bounds with `reach` and pods, then rebuilds at the offset. `Renderer::render` ensures the surface at `ceil(size × scale)`, sets the scale, paints with `may_capture = false` and no menu, then reads pixels.
6. `stage`: keep the frame, background, tools, banner, hover delay, wheel, segment-hover and `PREVIEW_RECTS`; replace every egui notch drawing with the texture. Scale: `rest = fit(room, resting footprint)`, `open = fit(room, slide_expanded_size(active))`, `scale = lerp(rest, open, expand)`, never above 1. Remove `TRACKS`, sample transport, `side_glide`, the glide/fade animations and egui helpers no other code uses. Repaint: every frame while the model is moving or the painter reports `Continuous`; 1/30 s for `Ambient`; otherwise after 1 s.
7. Tests (below), CHANGELOG, announcement card, DESIGN.md.

## Known pitfalls
- `D2DSurface::ensure` rebuilds the target: re-apply the DPI after every rebuild.
- `GdiFlush` before reading DIB bits.
- egui `Color32` is premultiplied: swap B and R only; do not unpremultiply.
- Holding the notify store lock while drawing: clone the toast, release the lock.
- The stage cfg may be a shape-preset copy; never cache anything keyed on its address.
- Test contexts run many `ctx.run` calls with large time gaps; clamp `dt`.

## Testing seam
The stage function in a headless egui context (`settings_tests.rs` `stage_frame`), plus pure tests on `frame.rs` and `preview::Model`, plus one D2D render smoke test on `Renderer`.

## Test matrix
| AC or risk | Level | File | Scenario |
|---|---|---|---|
| AC-1 | stage | settings_tests.rs | settle resting; body width vs `slide_collapsed_size` × scale |
| AC-2 | stage | settings_tests.rs | expanded at 60 Hz for 1.5 s → expand 1, body = expanded size × scale; back to 0; config unchanged |
| AC-3 | stage | settings_tests.rs | reverse mid-flight; one-frame delta small |
| AC-4 | unit | frame.rs | shape at expand 0/1 equals collapsed/expanded sizes; window tests still pass |
| AC-5 | unit | preview.rs | toast drive → toast_progress 1, width 380; global store untouched |
| AC-6 | D2D | preview.rs | render resting frame; centre opaque, corners clear |
| AC-7 | unit | media.rs | two `shared()` calls are the same `Arc` |
| AC-8 | D2D | preview.rs | scale 0.5: frame renders; shadow pixel present right of the slab |
| BGRA swap | unit | surface.rs | known pixel round-trips |

## Verification
- `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked --bin venu`.

## Manual checks
- Stage resting/open for Clock, Media, Stats, Calendar, Timer side by side with the desktop notch: same faces and panels.
- Shape tiles hovered: preview changes, config does not.
- Test alert on the Notifications page: real alert pill on the stage, nothing on the desktop.
- Frosted theme: tinted, unblurred (accepted).

## Facts, decisions, assumptions
- Locked (user): the preview uses the real drawing code, matches every widget and shape, and shows live data.
- Decided here: the renderer runs on the Settings thread (works with the notch off; no lock coupling with the overlay thread, which deadlocked once before). Pods in the preview show every enabled kind, as the old stage did, with real faces. Clicks inside the previewed panel do nothing. The sample music tracks are removed.
- Assumption: COM is initialised on the Settings thread by winit (OLE for drag and drop); `Renderer::new` also calls `CoInitializeEx` (STA) and ignores "already initialised".

## Open questions
None.

## Implementer report format
Per AC: done / partial / not done with file:line or test name · deviations · open questions · checks run with results · files changed · learnings (max 3).

## Learnings

Implementation deviations from the signatures above:
- `Drive` has `resting: Option<SlideKind>`, `hovered` (peek comes from hover while closed and no alert) and `text_width` (Moving text segment width, measured by the renderer).
- `Model` steps through `advance(cfg, drive, secs)` (fixed 0.05 s steps, gap capped at 2 s) and `settle(cfg, drive)`; the toast is part of the model, not a `render` argument.
- `Renderer::render(cfg, &mut Model, &Geometry, scale) -> Result<Picture>`; `Picture` borrows the renderer's pixel buffer. `read_rgba(width, height, out)` copies only the used corner because the target only grows.
- `MediaWatcher::shared()` delegates to `shared_in(&Mutex<Weak<_>>)` so its test has its own slot.

Learnings:
- Rust `thread_local!` values are dropped under the Windows loader lock when the thread ends. Dropping Direct2D, DirectWrite or WinRT objects there can hang the thread forever (it hung the test runner). The stage's slot leaks on thread end and Settings calls `notch_preview::release_stage()` in `on_exit`.
- A resting attached notch casts almost no shadow beside the slab: the shadow starts at `top + flare`. Test shadows below the slab.
- Stage sizes in tests are in stage pixels after the fit scale; compare proportions (width / height) when the footprint can change, not widths.

## Handoff retro
