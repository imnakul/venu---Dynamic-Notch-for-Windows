//! The notch as the Settings stage shows it: the notch's own state, geometry
//! and painter, run on the Settings thread and read back as pixels.
//!
//! Nothing here reaches the notch on screen. The stage keeps its own
//! [`NotchState`], its sample alert goes through [`ToastFeed::Fixed`] rather
//! than the notification store, and music is only ever read.

use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};

use crate::config::{AppConfig, SlideKind};
use crate::notch::audio::AudioMeter;
use crate::notch::frame;
use crate::notch::geom::NotchShape;
use crate::notch::layout::{self, PodCandidates, PodKind};
use crate::notch::notify::ToastAlert;
pub use crate::notch::paint::Motion;
use crate::notch::paint::{Blur, Painter, Scene, ToastFeed};
use crate::notch::state::NotchState;
use crate::notch::surface::D2DSurface;

/// The longest single step. Longer gaps are walked in steps this size, so
/// springs stay stable and timers keep their pace.
const STEP: f32 = 0.05;

/// Time beyond this after a stall (Settings hidden, a long frame) is
/// dropped rather than played out.
const MAX_GAP: f32 = 2.0;

/// The largest picture side, in pixels.
const MAX_SIDE: u32 = 4096;

/// Every pod the user switched on shows, as if each activity were running,
/// so the stage shows what they look like.
pub const SAMPLE_PODS: PodCandidates = PodCandidates {
    agent: true,
    timer: true,
    calendar: true,
    media: true,
};

/// What the stage asks of the notch this frame.
#[derive(Debug, Clone, Default)]
pub struct Drive {
    /// Open: chosen, or held open by hover.
    pub open: bool,
    /// The widget on the resting face.
    pub resting: Option<SlideKind>,
    /// The split segment the notch was opened from, if any. It opens onto
    /// that widget, as the notch does.
    pub open_onto: Option<SlideKind>,
    /// The pointer is over the resting notch: it grows a touch.
    pub hovered: bool,
    /// The sample alert, while it shows.
    pub toast: Option<ToastAlert>,
    /// Width of the moving text in the pill's font, when the renderer could
    /// measure it.
    pub text_width: Option<f32>,
}

/// The stage's notch state, stepped like the notch's own.
pub struct Model {
    pub state: NotchState,
    toast: Option<ToastAlert>,
    /// Showing the segment it was opened from rather than the resting face.
    onto: bool,
    moving: bool,
}

/// What the painter needs for one frame, in DIPs.
#[derive(Debug, Clone, Copy)]
pub struct Geometry {
    pub shape: NotchShape,
    pub scene: Scene,
    /// The picture: the notch, its pods and everything drawn around them.
    pub size: (f32, f32),
    /// Where the slab's top centre sits in the picture.
    pub anchor: (f32, f32),
}

impl Model {
    pub fn new(cfg: &AppConfig) -> Self {
        Self {
            state: NotchState::new(cfg),
            toast: None,
            onto: false,
            moving: false,
        }
    }

    /// Play `secs` of time, in steps short enough for the springs.
    pub fn advance(&mut self, cfg: &AppConfig, drive: &Drive, secs: f32) {
        let mut left = secs.clamp(0.0, MAX_GAP);
        let offset = self.state.marquee_offset;
        let mut moving = false;
        loop {
            let dt = left.min(STEP);
            self.step(cfg, drive, dt);
            moving |= self.moving;
            left -= dt;
            if left <= 0.0 {
                break;
            }
        }
        self.moving =
            moving || (offset != self.state.marquee_offset && !cfg.text.trim().is_empty());
    }

    /// Bring everything to rest at once, for the first frame: the stage
    /// should open on the notch as it is, not on it growing in.
    pub fn settle(&mut self, cfg: &AppConfig, drive: &Drive) {
        for _ in 0..200 {
            let offset = self.state.marquee_offset;
            self.step(cfg, drive, STEP);
            if !self.moving {
                self.moving = offset != self.state.marquee_offset && !cfg.text.trim().is_empty();
                break;
            }
        }
    }

    /// Whether something is still on its way and the next frame differs.
    pub fn moving(&self) -> bool {
        self.moving
    }

    fn step(&mut self, cfg: &AppConfig, drive: &Drive, dt: f32) {
        let before = self.fingerprint();
        let slides = cfg.notch.effective_slides();
        let index =
            |kind: Option<SlideKind>| kind.and_then(|k| slides.iter().position(|s| *s == k));

        // Opening from a segment shows that widget until the notch has
        // closed again, then jumps back, as the notch does.
        let onto = index(drive.open_onto).filter(|_| drive.open || self.onto);
        let want = onto
            .or(index(drive.resting))
            .unwrap_or(self.state.active)
            .min(slides.len().saturating_sub(1));
        if want != self.state.active {
            self.state.active = want;
            if onto.is_some() || self.onto {
                self.state.carousel.set(want as f32);
            }
        }
        self.onto = onto.is_some();

        let split = &cfg.notch.split;
        self.state.text_segment_width = match drive.text_width {
            Some(width)
                if split.enabled
                    && (split.left == Some(SlideKind::Marquee)
                        || split.right == Some(SlideKind::Marquee)) =>
            {
                layout::text_segment_width(width)
            }
            _ => 0.0,
        };

        self.toast = drive.toast.clone();
        self.state.peeking = drive.hovered && !drive.open && self.toast.is_none();
        self.state.tick(cfg, if drive.open { 1.0 } else { 0.0 }, dt);

        let toast_target = if self.toast.is_some() && !self.state.is_open() {
            1.0
        } else {
            0.0
        };
        self.state.toast_progress.step(toast_target, dt);

        // Pods bud out only while the notch rests, like the notch's.
        let resting = !drive.open
            && self.state.expand.value <= 0.02
            && self.state.toast_progress.value <= 0.01;
        let wanted = if resting {
            let on_pill = [
                slides.get(self.state.active).copied(),
                self.state.split[0].shown,
                self.state.split[1].shown,
            ];
            layout::wanted_pods(&cfg.notch.pods, SAMPLE_PODS, &on_pill)
        } else {
            [None, None]
        };
        self.state.step_pods(wanted, dt);

        self.moving = self.fingerprint() != before;
    }

    /// Geometry changes. Continuous text must not keep settle() spinning.
    #[allow(clippy::type_complexity)]
    fn fingerprint(
        &self,
    ) -> (
        [f32; 8],
        [Option<SlideKind>; 2],
        [Option<PodKind>; 2],
        usize,
    ) {
        let s = &self.state;
        (
            [
                s.expand.value,
                s.toast_progress.value,
                s.carousel.value,
                s.peek.value,
                s.split[0].presence.value,
                s.split[1].presence.value,
                s.pods[0].presence.value,
                s.pods[1].presence.value,
            ],
            [s.split[0].shown, s.split[1].shown],
            [s.pods[0].shown, s.pods[1].shown],
            s.active,
        )
    }

    /// The silhouette, segments and pods, placed in a picture just large
    /// enough for them and everything the painter draws around them.
    pub fn geometry(&self, cfg: &AppConfig) -> Geometry {
        let shape = frame::shape(cfg, &self.state, 0.0, 0.0);
        let scene = frame::scene(cfg, &self.state, &shape);
        let reach = frame::reach(self.state.expand.value, &shape);
        let (mut l, mut r) = (shape.left, shape.right);
        for pod in scene.pods.iter().flatten() {
            l = l.min(pod.shape.left - pod.shape.flare);
            r = r.max(pod.shape.right + pod.shape.flare);
        }
        let (left, top) = ((l - reach).floor(), (shape.top - reach).floor());
        let (right, bottom) = ((r + reach).ceil(), (shape.bottom + reach).ceil());

        let anchor = (-left, -top);
        let shape = frame::shape(cfg, &self.state, anchor.0, anchor.1);
        let scene = frame::scene(cfg, &self.state, &shape);
        Geometry {
            shape,
            scene,
            size: (right - left, bottom - top),
            anchor,
        }
    }
}

/// One rendered frame: rows of premultiplied RGBA.
pub struct Picture<'a> {
    pub size: [usize; 2],
    pub rgba: &'a [u8],
    pub motion: Motion,
}

/// The notch's painter, drawing off screen.
pub struct Renderer {
    surface: D2DSurface,
    painter: Painter,
    audio: AudioMeter,
    pixels: Vec<u8>,
}

impl Renderer {
    pub fn new() -> windows::core::Result<Self> {
        // Text, pictures and album art need COM on this thread. The Settings
        // window has usually started it already; a second start is harmless.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        Ok(Self {
            surface: D2DSurface::new()?,
            painter: Painter::new()?,
            audio: AudioMeter::default(),
            pixels: Vec::new(),
        })
    }

    /// Width of the moving text in the pill's font. Cached by the painter.
    pub fn text_width(&mut self, cfg: &AppConfig) -> f32 {
        self.painter.marquee_text_width(cfg)
    }

    /// Draw `model` at `scale` pixels per DIP.
    pub fn render(
        &mut self,
        cfg: &AppConfig,
        model: &mut Model,
        geo: &Geometry,
        scale: f32,
    ) -> windows::core::Result<Picture<'_>> {
        let scale = scale.clamp(0.05, 8.0);
        let side = |dips: f32| ((dips * scale).ceil() as u32).clamp(1, MAX_SIDE);
        let (w, h) = (side(geo.size.0), side(geo.size.1));

        // The target only grows: a new size every frame of a glide would
        // rebuild it, and every bitmap on it, every frame.
        self.surface.set_scale(scale);
        let (have_w, have_h) = self.surface.size();
        if w > have_w || h > have_h {
            self.surface.ensure(w.max(have_w), h.max(have_h))?;
        }

        let live = cfg.notch.media.live_wave
            && self.painter.media.is_playing()
            && frame::wave_on_screen(cfg, &model.state, &geo.scene);
        model.state.wave = self.audio.tick(live);
        self.painter.toast = ToastFeed::Fixed(model.toast.clone());
        self.painter.paint(
            &mut self.surface,
            cfg,
            &model.state,
            geo.shape,
            &geo.scene,
            (0, 0),
            Blur::Off,
            None,
        )?;
        let motion = self.painter.take_motion();
        self.surface.read_rgba(w, h, &mut self.pixels);
        Ok(Picture {
            size: [w as usize, h as usize],
            rgba: &self.pixels,
            motion,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notch::notify::Notification;

    fn sample_toast() -> ToastAlert {
        ToastAlert {
            notification: Notification {
                id: 0,
                app: "Venu".into(),
                title: "This is a test".into(),
                body: String::new(),
                level: Default::default(),
                timestamp_secs: 0,
                time_str: String::new(),
                read: false,
                source_key: None,
            },
            duration: 5.0,
            remaining: 5.0,
        }
    }

    fn drive(cfg: &AppConfig) -> Drive {
        Drive {
            resting: cfg.notch.effective_slides().first().copied(),
            ..Default::default()
        }
    }

    #[test]
    fn scrolling_text_keeps_frames_coming_only_while_moving() {
        let mut cfg = AppConfig::default();
        cfg.notch.slides = vec![SlideKind::Marquee];
        cfg.text = "Preview".into();
        cfg.animation.speed = 80.;
        cfg.marquee.scroll = true;
        let d = drive(&cfg);
        let mut model = Model::new(&cfg);
        model.settle(&cfg, &d);
        assert!(model.moving());
        for _ in 0..120 {
            let before = model.state.marquee_offset;
            model.advance(&cfg, &d, 1. / 120.);
            assert_ne!(model.state.marquee_offset, before);
            assert!(model.moving());
        }
        cfg.marquee.scroll = false;
        model.advance(&cfg, &d, 1. / 120.);
        assert!(!model.moving());
    }

    #[test]
    fn opening_and_closing_run_the_notch_springs_to_the_end() {
        let cfg = AppConfig::default();
        let mut model = Model::new(&cfg);
        let mut d = drive(&cfg);
        model.settle(&cfg, &d);
        assert!(!model.moving());

        d.open = true;
        model.advance(&cfg, &d, 1.0 / 60.0);
        assert!(model.moving());
        for _ in 0..120 {
            model.advance(&cfg, &d, 1.0 / 60.0);
        }
        assert_eq!(model.state.expand.value, 1.0);
        assert!(!model.moving());

        d.open = false;
        for _ in 0..120 {
            model.advance(&cfg, &d, 1.0 / 60.0);
        }
        assert_eq!(model.state.expand.value, 0.0);
    }

    #[test]
    fn the_sample_alert_takes_the_alert_size_and_stays_off_the_notch() {
        let cfg = AppConfig::default();
        let mut model = Model::new(&cfg);
        let mut d = drive(&cfg);
        model.settle(&cfg, &d);
        d.toast = Some(sample_toast());
        for _ in 0..90 {
            model.advance(&cfg, &d, 1.0 / 60.0);
        }
        assert_eq!(model.state.toast_progress.value, 1.0);
        let geo = model.geometry(&cfg);
        let width = geo.shape.right - geo.shape.left;
        assert!((width - frame::TOAST_SIZE.0).abs() < 0.5, "{width}");
        assert!(crate::notch::notify::global_store()
            .read()
            .active_toast
            .is_none());
    }

    #[test]
    fn opening_from_a_segment_shows_it_until_closed_again() {
        let mut cfg = AppConfig::default();
        let slides = cfg.notch.effective_slides();
        if slides.len() < 2 {
            cfg.notch.slides.push(SlideKind::Media);
        }
        let slides = cfg.notch.effective_slides();
        let mut model = Model::new(&cfg);
        let mut d = drive(&cfg);
        model.settle(&cfg, &d);
        assert_eq!(model.state.active, 0);

        d.open = true;
        d.open_onto = Some(slides[1]);
        model.advance(&cfg, &d, 0.5);
        assert_eq!(model.state.active, 1);

        // Closing keeps the segment's widget until the notch is shut.
        d.open = false;
        model.advance(&cfg, &d, 1.0 / 60.0);
        assert_eq!(model.state.active, 1);
        d.open_onto = None;
        model.advance(&cfg, &d, 1.0 / 60.0);
        assert_eq!(model.state.active, 0);
        assert_eq!(model.state.carousel.value, 0.0);
    }

    #[test]
    fn geometry_holds_the_notch_and_its_shadow() {
        let cfg = AppConfig::default();
        let mut model = Model::new(&cfg);
        model.settle(&cfg, &drive(&cfg));
        let geo = model.geometry(&cfg);
        assert!(geo.shape.left > 0.0 && geo.shape.top > 0.0);
        assert!(geo.shape.right < geo.size.0 && geo.shape.bottom < geo.size.1);
        assert!(((geo.shape.left + geo.shape.right) * 0.5 - geo.anchor.0).abs() < 0.01);
        assert_eq!(geo.shape.top, geo.anchor.1);
    }

    #[test]
    fn the_painter_draws_a_solid_notch_on_a_clear_picture() {
        let cfg = AppConfig::default();
        let mut model = Model::new(&cfg);
        model.settle(&cfg, &drive(&cfg));
        let geo = model.geometry(&cfg);
        let mut renderer = Renderer::new().expect("Direct2D");

        for scale in [1.0, 0.5, 2.0] {
            let picture = renderer
                .render(&cfg, &mut model, &geo, scale)
                .expect("render");
            let [w, h] = picture.size;
            assert_eq!(w, (geo.size.0 * scale).ceil() as usize);
            assert_eq!(picture.rgba.len(), w * h * 4);
            let alpha = |x: f32, y: f32| {
                let (x, y) = ((x * scale) as usize, (y * scale) as usize);
                picture.rgba[(y * w + x) * 4 + 3]
            };
            // The slab, halfway down its middle.
            let mid_y = (geo.shape.top + geo.shape.bottom) * 0.5;
            assert!(alpha(geo.anchor.0, mid_y) >= 200, "scale {scale}");
            // Nothing in the far corner.
            assert_eq!(picture.rgba[3], 0, "scale {scale}");
            // The shadow pools under the slab at every scale.
            assert!(
                alpha(geo.anchor.0, geo.shape.bottom + 3.0) > 0,
                "scale {scale}"
            );
        }
    }
}
