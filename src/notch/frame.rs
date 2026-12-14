//! The notch's geometry for one frame: how big each slide wants to be, the
//! silhouette for the current state, and the split segments and pods laid
//! out against it.
//!
//! Pure functions of the config and [`NotchState`], with no Win32, so the
//! notch window and the Settings preview draw the same shapes from the same
//! numbers.

use crate::config::{AppConfig, MediaConfig, SlideKind};
use crate::notch::anim::{lerp, smoothstep};
use crate::notch::geom::{self, NotchShape};
use crate::notch::layout::{self, PodKind};
use crate::notch::paint::{PodDraw, Scene, SegmentDraw};
use crate::notch::state::NotchState;
use crate::notch::theme;

/// How much the closed pill grows under the cursor, in pixels.
pub const PEEK_GROW_W: f32 = 10.0;
pub const PEEK_GROW_H: f32 = 2.0;

/// Height of what a pod draws: one line or an icon.
pub const POD_CONTENT_H: f32 = 18.0;

/// The width and height of the alert pill.
pub const TOAST_SIZE: (f32, f32) = (380.0, 44.0);

/// Resolve one override against the value it falls back to. Zero means
/// "inherit", which is what every per-slide size field stores when untouched.
fn override_or(value: u32, base: f32, floor: f32) -> f32 {
    if value > 0 {
        (value as f32).max(floor)
    } else {
        base
    }
}

/// Height of what a slide draws on the resting pill, in pixels, so padding
/// can be kept above and below it. Zero for a picture, which fills the pill.
pub(crate) fn pill_content_height(cfg: &AppConfig, slide: SlideKind) -> f32 {
    match slide {
        SlideKind::Wallpaper => 0.0,
        // A small label over a large value.
        SlideKind::Stats => 28.0,
        // Moving text has its own font size.
        SlideKind::Marquee => (cfg.marquee.pill_font(theme::SIZE_PILL) * 1.35).ceil(),
        // One line of pill text.
        _ => 18.0,
    }
}

/// Collapsed size a single slide wants, in pixels.
///
/// The moving-text slide can ask for its own: a scrolling line needs width to
/// be readable in a way a clock does not. Because this is blended across the
/// carousel, scrolling between slides while the notch is open resizes it
/// smoothly rather than snapping when it finally closes. The height is never
/// less than the slide's content plus the pill padding.
pub fn slide_collapsed_size(cfg: &AppConfig, slide: SlideKind) -> (f32, f32) {
    let base_w = cfg.notch.collapsed_width as f32;
    let base_h = cfg.notch.collapsed_height as f32;
    let padded = cfg
        .notch
        .padded_pill_height(pill_content_height(cfg, slide));

    let (w, h) = match slide {
        SlideKind::Marquee => (
            override_or(cfg.marquee.collapsed_width, base_w, 40.0),
            override_or(cfg.marquee.collapsed_height, base_h, 16.0),
        ),
        // Three metrics need enough room to breathe even when the ordinary
        // collapsed pill is configured for a clock or a short status line.
        SlideKind::Stats => (base_w.max(260.0), base_h.max(30.0)),
        // Room for the wave, the title and three music controls.
        SlideKind::Media => (base_w.max(300.0), base_h),
        _ => (base_w, base_h),
    };
    (w, h.max(padded))
}

/// Expanded size a single slide wants, in pixels.
///
/// A photo wants a different aspect ratio than a line of text does, and a long
/// line of text wants a different one again. `0` means "inherit". The floor is
/// the slide's own collapsed size, so an override can never ask the panel to
/// open smaller than the pill it grew out of.
pub fn slide_expanded_size(cfg: &AppConfig, slide: SlideKind) -> (f32, f32) {
    let (min_w, min_h) = slide_collapsed_size(cfg, slide);
    let base_w = (cfg.notch.expanded_width as f32).max(min_w);
    let base_h = (cfg.notch.expanded_height as f32).max(min_h);

    match slide {
        SlideKind::Wallpaper => (
            override_or(cfg.wallpaper.panel_width, base_w, min_w),
            override_or(cfg.wallpaper.panel_height, base_h, min_h),
        ),
        SlideKind::Marquee => (
            override_or(cfg.marquee.panel_width, base_w, min_w),
            override_or(cfg.marquee.panel_height, base_h, min_h),
        ),
        // Leave enough height for the overview heading, three values and the
        // power/memory footer, while still allowing the width to follow the
        // user's chosen notch size.
        SlideKind::Stats => (base_w.max(min_w), base_h.max(164.0)),
        // The player is centred and stacked: narrower and taller than the
        // other pages unless the user sized it themselves.
        SlideKind::Media => (
            override_or(
                cfg.notch.media.panel_width,
                MediaConfig::AUTO_WIDTH.max(min_w),
                min_w,
            ),
            override_or(
                cfg.notch.media.panel_height,
                MediaConfig::AUTO_HEIGHT.max(min_h),
                min_h,
            ),
        ),
        _ => (base_w, base_h),
    }
}

/// Footprint for the slide currently under the carousel, blended across the
/// two it sits between so per-slide sizes animate with the slide rather
/// than snapping when the spring settles.
fn blended_size(
    cfg: &AppConfig,
    state: &NotchState,
    of: fn(&AppConfig, SlideKind) -> (f32, f32),
) -> (f32, f32) {
    let slides = cfg.notch.effective_slides();
    let last = slides.len().saturating_sub(1) as f32;
    let pos = state.carousel.value.clamp(0.0, last);

    let i0 = pos.floor() as usize;
    let i1 = (i0 + 1).min(slides.len() - 1);
    let f = pos - i0 as f32;

    let (w0, h0) = of(cfg, slides[i0]);
    let (w1, h1) = of(cfg, slides[i1]);

    (lerp(w0, w1, f), lerp(h0, h1, f))
}

/// The silhouette for the current state, with the slab's top centre at
/// (`center_x`, `top`).
pub fn shape(cfg: &AppConfig, state: &NotchState, center_x: f32, top: f32) -> NotchShape {
    let t = state.expand.value.clamp(0.0, 1.0);

    let (open_w, open_h) = blended_size(cfg, state, slide_expanded_size);
    let (shut_w, shut_h) = blended_size(cfg, state, slide_collapsed_size);

    // Split segments widen the resting pill either side of its face, and
    // the panel never opens narrower than the pill it grows out of.
    let (split_l, split_r) = state.split_widths();
    let shut_w = shut_w + split_l + split_r;
    // A side segment shares the pill's height, so its content gets the
    // same padding, growing in as the segment does.
    let shut_h = state.split.iter().fold(shut_h, |h, slot| {
        slot.shown.map_or(h, |kind| {
            let want = cfg.notch.padded_pill_height(pill_content_height(cfg, kind));
            h.max(lerp(h, want, slot.amount()))
        })
    });
    let open_w = open_w.max(shut_w);

    let tp = state.toast_progress.value.clamp(0.0, 1.0);
    let (toast_w, toast_h) = TOAST_SIZE;
    let base_w = lerp(shut_w, toast_w, tp);
    let base_h = lerp(shut_h, toast_h, tp);

    // The closed pill grows a touch under the cursor (see `peek`).
    let peek = state.peek.value.clamp(0.0, 1.2) * (1.0 - t);
    let base_w = base_w + PEEK_GROW_W * peek;
    let base_h = base_h + PEEK_GROW_H * peek;

    let w = lerp(base_w, open_w, t);
    let h = lerp(base_h, open_h, t);

    // Roundness and shoulders come from Appearance > Shape; the defaults
    // are the original constants.
    let look = &cfg.notch.shape;
    let radius_bottom = look.radius_at(base_h, t);

    // Fused to the bezel: square top with concave shoulders, open or shut.
    // The shoulders grow with the panel so they stay in proportion;
    // rounding the top corners off instead would leave two slivers of
    // desktop between the panel and the screen edge. Detached: a plain
    // floating panel rounded on all four corners.
    let attached = cfg.notch.offset_y <= 0;
    let (flare, radius_top) = if attached {
        (look.shoulder_at(t), 0.0)
    } else {
        (0.0, radius_bottom)
    };

    NotchShape {
        left: center_x - w * 0.5,
        top,
        right: center_x + w * 0.5,
        bottom: top + h,
        radius_top,
        radius_bottom,
        flare,
        ..NotchShape::default()
    }
    .styled(look, t)
}

/// How far past the silhouette the painter can draw: the shadow, the
/// shoulders and neon bloom, plus rounding either side of fractional edges.
pub fn reach(expand: f32, shape: &NotchShape) -> f32 {
    (theme::shadow_spread(expand) * 1.25 + 2.0)
        .max(shape.flare + 2.0)
        .max(18.0)
}

/// Split segments and pods for this frame, laid out against `shape`.
pub fn scene(cfg: &AppConfig, state: &NotchState, shape: &NotchShape) -> Scene {
    let mut scene = Scene::default();

    let (split_l, split_r) = state.split_widths();
    if let Some(kind) = state.split[0].visible() {
        scene.segments[0] = Some(SegmentDraw {
            kind,
            left: shape.left,
            right: shape.left + split_l,
            alpha: state.split[0].amount(),
        });
    }
    if let Some(kind) = state.split[1].visible() {
        scene.segments[1] = Some(SegmentDraw {
            kind,
            left: shape.right - split_r,
            right: shape.right,
            alpha: state.split[1].amount(),
        });
    }

    let pod_shoulder = layout::pod_shoulder(shape.flare);
    for (i, slot) in state.pods.iter().enumerate() {
        let Some(kind) = slot.visible() else {
            continue;
        };
        let amount = slot.amount();
        let (left, right) = layout::pod_span(
            i,
            amount,
            shape.left,
            shape.right,
            shape.flare,
            kind.width(),
            pod_shoulder,
        );
        // A pod is the pill's satellite: same height and corners as the
        // resting pill, its own smaller shoulders.
        // Pods hold one line or an icon, padded like the pill.
        let pill_h =
            (cfg.notch.collapsed_height as f32).max(cfg.notch.padded_pill_height(POD_CONTENT_H));
        let radius = cfg.notch.shape.radius_at(pill_h, 0.0);
        let floating = shape.flare <= 0.5;
        scene.pods[i] = Some(PodDraw {
            kind,
            // Pods share the corners and slant, never the tab.
            shape: NotchShape {
                left,
                top: shape.top,
                right,
                bottom: shape.top + pill_h,
                radius_top: if floating { radius } else { 0.0 },
                radius_bottom: radius,
                flare: if floating { 0.0 } else { pod_shoulder },
                ..NotchShape::default()
            }
            .styled(&cfg.notch.shape, 1.0),
            alpha: amount,
        });
    }
    scene
}

/// Whether a slide of `kind` is on screen as the resting face (or a split
/// segment) and as part of the open panel, matching the painter's fades.
pub fn slide_shows(cfg: &AppConfig, state: &NotchState, kind: SlideKind) -> (bool, bool) {
    let slides = cfg.notch.effective_slides();
    let position = state.carousel.value;
    let expand = state.expand.value;
    let collapsed_visible = 1.0 - smoothstep(0.02, 0.30, expand) > 0.004;
    let expanded_alpha = smoothstep(0.42, 0.96, expand);
    let collapsed =
        collapsed_visible && (slides.get(state.active) == Some(&kind) || state.split_shows(kind));
    let expanded = expanded_alpha > 0.004
        && slides.iter().enumerate().any(|(index, slide)| {
            *slide == kind
                && (index as f32 - position).abs() <= 1.05
                && expanded_alpha
                    * (1.0 - (index as f32 - position).abs())
                        .clamp(0.0, 1.0)
                        .powf(1.4)
                    > 0.006
        });
    (collapsed, expanded)
}

/// Whether any music wave is on screen: the media pod, the Now Playing
/// face on the pill, or the open player.
pub fn wave_on_screen(cfg: &AppConfig, state: &NotchState, scene: &Scene) -> bool {
    let pod = scene
        .pods
        .iter()
        .flatten()
        .any(|pod| pod.kind == PodKind::Media && pod.alpha > 0.01);
    let (collapsed, expanded) = slide_shows(cfg, state, SlideKind::Media);
    pod || collapsed || expanded
}

/// Whether Now Playing shows the stacked player, from the size it opens
/// to. The painter and the click targets both ask here, so they agree at
/// every point of the opening.
pub fn media_stacked(cfg: &AppConfig) -> bool {
    geom::media_stacked(slide_expanded_size(cfg, SlideKind::Media).1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_player_keeps_its_open_layout_while_the_panel_grows() {
        use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
        let mut cfg = AppConfig::default();
        assert!(media_stacked(&cfg), "the default player opens stacked");
        // Partway open the body is still shorter than the stacked minimum.
        let growing = D2D_RECT_F {
            left: 0.0,
            top: 0.0,
            right: 300.0,
            bottom: 120.0,
        };
        assert!(growing.bottom - growing.top < geom::MEDIA_STACKED_MIN_H);
        let stacked = media_stacked(&cfg);
        let art = geom::media_art(growing, 1.0, stacked);
        assert_eq!(
            (art.left + art.right) * 0.5,
            150.0,
            "the art stays centred, not on the left"
        );
        let [_, play, _] = geom::media_transport_buttons(growing, stacked);
        assert_eq!(play.0, 150.0, "the buttons stay centred under it");

        cfg.notch.media.panel_height = 150;
        assert!(!media_stacked(&cfg), "a short player opens side by side");
    }

    #[test]
    fn shape_spans_the_collapsed_size_at_rest_and_the_expanded_size_open() {
        let cfg = AppConfig::default();
        let mut state = NotchState::new(&cfg);
        let slides = cfg.notch.effective_slides();
        let first = slides[0];

        let rest = shape(&cfg, &state, 100.0, 10.0);
        let (w, h) = slide_collapsed_size(&cfg, first);
        assert!((rest.right - rest.left - w).abs() < 0.01);
        assert!((rest.bottom - rest.top - h).abs() < 0.01);
        assert!((rest.left + rest.right - 200.0).abs() < 0.01);
        assert_eq!(rest.top, 10.0);

        state.expand.value = 1.0;
        let open = shape(&cfg, &state, 100.0, 10.0);
        let (w, h) = slide_expanded_size(&cfg, first);
        assert!((open.right - open.left - w).abs() < 0.01);
        assert!((open.bottom - open.top - h).abs() < 0.01);
    }

    #[test]
    fn the_alert_pill_takes_its_own_size() {
        let cfg = AppConfig::default();
        let mut state = NotchState::new(&cfg);
        state.toast_progress.value = 1.0;
        let pill = shape(&cfg, &state, 0.0, 0.0);
        assert!((pill.right - pill.left - TOAST_SIZE.0).abs() < 0.01);
        assert!((pill.bottom - pill.top - TOAST_SIZE.1).abs() < 0.01);
    }
}
