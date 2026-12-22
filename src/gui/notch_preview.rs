//! Miniatures of the notch for Settings.
//!
//! The Classic view's small previews, shape tiles and art are egui drawings
//! built from the very outline the real notch fills ([`NotchShape`]), the
//! user's [`ShapeConfig`], the theme's palette and the split/pod layout
//! maths in [`crate::notch::layout`]. They are static: they ask egui for no
//! frames of their own.
//!
//! The New View stage ([`stage`]) is the notch itself, drawn off screen by
//! its own painter, so it matches the desktop exactly.

use eframe::egui::{self, Color32, Mesh, Pos2, Rect, Rounding, Sense, Shape, Stroke, Vec2};

use crate::config::{AppConfig, ShapeConfig, SlideKind};
use crate::notch::geom::NotchShape;
use crate::notch::layout::{self, PodKind};
use crate::notch::theme::Palette;

/// Which state of the notch to draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// The resting pill.
    Pill,
    /// The open panel (a scaled-down stand-in).
    Panel,
}

/// What to draw inside the pill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Content {
    /// A plain face, for judging the silhouette.
    Plain,
    /// Split segments and satellite pods as configured on the Layout tab.
    Layout,
}

const HEIGHT: f32 = 156.0;
const SIDE_MARGIN: f32 = 18.0;

fn rgba(c: [f32; 4], alpha: f32) -> Color32 {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(byte(c[0]), byte(c[1]), byte(c[2]), byte(c[3] * alpha))
}

/// Draw the preview across the available width.
pub fn show(ui: &mut egui::Ui, cfg: &AppConfig, mode: Mode, content: Content) {
    let (frame, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), HEIGHT), Sense::hover());
    let painter = ui.painter_at(frame);
    paint_desktop(&painter, frame);

    let look = &cfg.notch.shape;
    let pal = palette(cfg);
    let floating = cfg.notch.offset_y > 0;
    let top = frame.top() + if floating { 12.0 } else { 0.0 };
    let cx = frame.center().x;

    if mode == Mode::Panel {
        let (w, h) = (300.0, 104.0);
        let pill_h = cfg.notch.collapsed_height as f32;
        let shape = slab(
            cx - w * 0.5,
            top,
            w,
            h,
            look.radius_at(pill_h, 1.0) * 0.8,
            look.shoulder_at(1.0) * 0.8,
            floating,
            look,
            1.0,
        );
        paint_slab(&painter, &shape, cfg, &pal, 1.0);
        let ink = rgba(pal.text_hi, 1.0);
        painter.text(
            Pos2::new(shape.left + 26.0, shape.top + 34.0),
            egui::Align2::LEFT_CENTER,
            "9:41",
            egui::FontId::monospace(26.0),
            ink,
        );
        painter.text(
            Pos2::new(shape.left + 28.0, shape.top + 62.0),
            egui::Align2::LEFT_CENTER,
            "TUESDAY",
            egui::FontId::monospace(9.0),
            rgba(pal.text_lo, 1.0),
        );
        return;
    }

    // -- the pill, with whatever the layout puts beside and around it -------
    // At least one line of pill text plus the padding, as on the notch.
    let h = (cfg.notch.collapsed_height as f32)
        .max(cfg.notch.padded_pill_height(18.0))
        .clamp(24.0, 52.0);
    let center_w = (cfg.notch.collapsed_width as f32).clamp(110.0, 240.0);
    let (left_kind, right_kind) = if content == Content::Layout {
        let [l, r] = layout::split_targets(&cfg.notch.split, None);
        (l, r)
    } else {
        (None, None)
    };
    // Moving text sizes its segment to the text, measured in the pill's
    // font, exactly as the notch does; everything else has a fixed width.
    let text_size = cfg.marquee.pill_font(13.0);
    let moving_text = cfg.text.trim();
    let text_width = painter
        .layout_no_wrap(
            moving_text.to_owned(),
            egui::FontId::proportional(text_size),
            Color32::WHITE,
        )
        .size()
        .x;
    let segment_width = |kind: SlideKind| match kind {
        SlideKind::Marquee => layout::text_segment_width(text_width),
        other => layout::segment_width(other),
    };
    let left_w = left_kind.map(segment_width).unwrap_or(0.0);
    let right_w = right_kind.map(segment_width).unwrap_or(0.0);

    let shoulder = if floating { 0.0 } else { look.shoulder_at(0.0) };
    let pod_shoulder = if floating {
        0.0
    } else {
        layout::pod_shoulder(shoulder)
    };
    let pods: Vec<(usize, PodKind)> = if content == Content::Layout && cfg.notch.pods.enabled {
        // A representative pair: an agent at work and a running timer.
        [PodKind::Agent, PodKind::Timer]
            .into_iter()
            .take(cfg.notch.pods.limit())
            .enumerate()
            .collect()
    } else {
        Vec::new()
    };
    let pod_reach: f32 = pods
        .iter()
        .map(|(_, k)| k.width() + layout::POD_GAP + shoulder + pod_shoulder * 2.0)
        .fold(0.0, f32::max);

    // Scale everything down if the real thing would not fit the column.
    let natural = left_w + center_w + right_w + 2.0 * (shoulder + pod_reach);
    let scale = ((frame.width() - SIDE_MARGIN * 2.0) / natural).min(1.0);
    let s = |v: f32| v * scale;

    let w = s(left_w + center_w + right_w);
    let radius = look.radius_at(h, 0.0);
    let main = slab(
        cx - w * 0.5,
        top,
        w,
        h,
        radius,
        shoulder,
        floating,
        look,
        0.0,
    );

    // Pods first: in the notch they bud out from under the slab.
    for (index, kind) in &pods {
        let (l, r) = layout::pod_span(
            *index,
            1.0,
            main.left,
            main.right,
            main.flare,
            s(kind.width()),
            pod_shoulder,
        );
        let pod = slab(l, top, r - l, h, radius, pod_shoulder, floating, look, 1.0);
        paint_slab(&painter, &pod, cfg, &pal, 1.0);
        paint_pod_face(&painter, &pod, *kind, cfg, &pal);
    }

    paint_slab(&painter, &main, cfg, &pal, 1.0);

    // Segments, left to right, with a hairline between them.
    let mut x = main.left;
    let parts = [
        (left_kind, s(left_w)),
        (None, s(center_w)),
        (right_kind, s(right_w)),
    ];
    let mut first = true;
    for (i, (kind, width)) in parts.into_iter().enumerate() {
        if width <= 0.5 {
            continue;
        }
        if !first {
            painter.line_segment(
                [
                    Pos2::new(x, main.top + h * 0.3),
                    Pos2::new(x, main.bottom - h * 0.3),
                ],
                Stroke::new(1.0_f32, rgba(pal.rule, 1.0)),
            );
        }
        first = false;
        let cell = Rect::from_min_max(Pos2::new(x, main.top), Pos2::new(x + width, main.bottom));
        let split_shown = left_kind.is_some() || right_kind.is_some();
        let (text, size) = match (i, kind) {
            (1, _) if split_shown => ("Main face", 12.0),
            (1, _) => ("9:41", 12.0),
            // The user's own moving text, at the size the notch draws it.
            (_, Some(SlideKind::Marquee)) => (moving_text, text_size),
            (_, Some(kind)) => (sample(kind), 12.0),
            _ => ("", 12.0),
        };
        painter.text(
            cell.center(),
            egui::Align2::CENTER_CENTER,
            text,
            egui::FontId::proportional((size * scale).max(9.5)),
            rgba(if i == 1 { pal.text_mid } else { pal.text_hi }, 1.0),
        );
        x += width;
    }

    if content == Content::Plain {
        painter.circle_filled(
            Pos2::new(main.left + 20.0, main.top + h * 0.5),
            3.0,
            rgba(cfg.notch.accent, 1.0),
        );
    }
}

/// The theme's palette with the user's finish strengths applied, exactly as
/// the painter does at the start of every frame.
fn palette(cfg: &AppConfig) -> Palette {
    let mut pal = Palette::for_theme(cfg.notch.theme);
    let look = &cfg.notch.shape;
    pal.edge[3] *= look.outline_strength();
    pal.sheen[3] *= look.sheen_strength();
    pal.shadow_strength *= look.shadow_strength();
    pal
}

#[allow(clippy::too_many_arguments)]
fn slab(
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    radius: f32,
    shoulder: f32,
    floating: bool,
    look: &ShapeConfig,
    t: f32,
) -> NotchShape {
    NotchShape {
        left,
        top,
        right: left + width,
        bottom: top + height,
        radius_top: if floating { radius } else { 0.0 },
        radius_bottom: radius,
        flare: if floating { 0.0 } else { shoulder },
        ..NotchShape::default()
    }
    .styled(look, t)
}

/// A soft "desktop" behind the notch, so it reads as sitting on a screen.
fn paint_desktop(painter: &egui::Painter, frame: Rect) {
    let mut sky = Mesh::default();
    let top = Color32::from_rgb(38, 44, 74);
    let bottom = Color32::from_rgb(18, 20, 34);
    sky.colored_vertex(frame.left_top(), top);
    sky.colored_vertex(frame.right_top(), top);
    sky.colored_vertex(frame.right_bottom(), bottom);
    sky.colored_vertex(frame.left_bottom(), bottom);
    sky.add_triangle(0, 1, 2);
    sky.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(sky));
}

/// Shadow, glass, outline and sheen — the painter's slab, in egui.
fn paint_slab(
    painter: &egui::Painter,
    shape: &NotchShape,
    cfg: &AppConfig,
    pal: &Palette,
    alpha: f32,
) {
    // The slab: a fan from inside it round the rim.
    let rim: Vec<Pos2> = shape
        .rim_points()
        .into_iter()
        .map(|(x, y)| Pos2::new(x, y))
        .collect();
    // Feather the shadow along the actual contour. Rectangular shadows
    // show through cut corners and create a second bottom edge on glass.
    let strength = (pal.shadow_strength * alpha * 0.28).clamp(0., 0.55);
    if strength > 0.001 {
        let mut shadow = Mesh::default();
        let center_x = 0.5 * (shape.left + shape.right);
        for (i, p) in rim.iter().enumerate() {
            let depth = ((p.y - shape.top) / shape.height().max(1.)).clamp(0., 1.);
            let outward =
                ((p.x - center_x) / ((shape.right - shape.left) * 0.5).max(1.)).clamp(-1., 1.);
            shadow.colored_vertex(
                *p,
                Color32::from_black_alpha((255. * depth * strength) as u8),
            );
            shadow.colored_vertex(
                *p + Vec2::new(outward * 5., depth * 11.),
                Color32::TRANSPARENT,
            );
            if i > 0 {
                let j = i as u32 * 2;
                shadow.add_triangle(j - 2, j - 1, j);
                shadow.add_triangle(j - 1, j + 1, j);
            }
        }
        painter.add(Shape::mesh(shadow));
    }
    let fill = rgba(cfg.notch.surface, alpha);
    let centre = Pos2::new(
        (shape.left + shape.right) * 0.5,
        shape.top + shape.height() * 0.45,
    );
    let mut mesh = Mesh::default();
    mesh.colored_vertex(centre, fill);
    for p in &rim {
        mesh.colored_vertex(*p, fill);
    }
    let n = rim.len() as u32;
    for i in 1..n {
        mesh.add_triangle(0, i, i + 1);
    }
    mesh.add_triangle(0, n, 1);
    painter.add(Shape::mesh(mesh));

    // Hairline round the free edges (never along a fused top: that is the
    // screen's edge), then the specular lip across the top of the slab.
    let edge = rgba(pal.edge, alpha * 0.72);
    let look = &cfg.notch.shape;
    if edge.a() > 0 {
        let mut ring = rim.clone();
        if !shape.fused() {
            ring.push(rim[0]);
        }
        if look.brackets {
            // HUD: only the stretches of outline inside the corner boxes.
            let boxes = shape.bracket_boxes();
            let inside = |p: Pos2| {
                boxes
                    .iter()
                    .any(|&(l, t, r, b)| p.x >= l && p.x <= r && p.y >= t && p.y <= b)
            };
            for pair in ring.windows(2) {
                if inside(pair[0]) && inside(pair[1]) {
                    painter.line_segment(
                        [pair[0], pair[1]],
                        Stroke::new(2.0_f32, rgba(pal.text_lo, alpha * 0.75)),
                    );
                }
            }
        } else {
            painter.add(Shape::line(ring, Stroke::new(1.0_f32, edge)));
        }
    }
    if look.bevel {
        let inner_edge = rgba(pal.text_lo, alpha * 0.35);
        if inner_edge.a() > 0 {
            let mut inner: Vec<Pos2> = shape
                .inset(crate::notch::paint::BEVEL_INSET)
                .rim_points()
                .into_iter()
                .map(|(x, y)| Pos2::new(x, y))
                .collect();
            if !shape.fused() {
                inner.push(inner[0]);
            }
            painter.add(Shape::line(inner, Stroke::new(1.0_f32, inner_edge)));
        }
    }
    let sheen = rgba(pal.sheen, alpha * 0.55);
    if sheen.a() > 0 {
        let lip = shape.top + shape.height() * 0.42;
        let inner: Vec<Pos2> = shape
            .inset(0.9)
            .rim_points()
            .into_iter()
            .map(|(x, y)| Pos2::new(x, y))
            .collect();
        for pair in inner.windows(2) {
            if pair[0].y <= lip
                && pair[1].y <= lip
                && (!shape.fused() || pair[0].y > shape.top + 1.)
            {
                painter.line_segment([pair[0], pair[1]], Stroke::new(0.8_f32, sheen));
            }
        }
    }
}

/// Something representative for a side segment to show.
fn sample(kind: SlideKind) -> &'static str {
    match kind {
        SlideKind::Clock => "9:41 AM",
        SlideKind::Stats => "CPU 12%  RAM 41%",
        SlideKind::Media => "Lofi Study",
        SlideKind::Marquee => "Stay focused...",
        SlideKind::Timer => "FOCUS 24:13",
        SlideKind::Calendar => "12m Standup",
        SlideKind::Usage => "AI usage",
        SlideKind::Notifications => "2 new",
        SlideKind::Status => "Ship the notch",
        SlideKind::Wallpaper => "Photo",
        SlideKind::Shelf => "3 pinned",
        SlideKind::Clipboard => "Copied text",
        SlideKind::Controls => "Toggles",
    }
}

fn paint_pod_face(
    painter: &egui::Painter,
    pod: &NotchShape,
    kind: PodKind,
    cfg: &AppConfig,
    pal: &Palette,
) {
    let cy = (pod.top + pod.bottom) * 0.5;
    let ink = rgba(pal.text_hi, 1.0);
    let mono = egui::FontId::monospace(11.0);
    match kind {
        PodKind::Agent => {
            let colour = cfg.notch.notifications.get_app_color("Claude");
            painter.circle_filled(Pos2::new(pod.left + 16.0, cy), 4.0, rgba(colour, 1.0));
            painter.text(
                Pos2::new(pod.right - 12.0, cy),
                egui::Align2::RIGHT_CENTER,
                "0:42",
                mono,
                ink,
            );
        }
        _ => {
            let centre = Pos2::new(pod.left + 16.0, cy);
            painter.circle_stroke(centre, 6.0, Stroke::new(2.0_f32, rgba(pal.rule, 1.0)));
            painter.add(Shape::line(
                (0..=18)
                    .map(|i| {
                        let a = -std::f32::consts::FRAC_PI_2
                            + i as f32 / 18.0 * std::f32::consts::TAU * 0.62;
                        centre + Vec2::new(a.cos(), a.sin()) * 6.0
                    })
                    .collect(),
                Stroke::new(2.0_f32, rgba(cfg.notch.accent, 1.0)),
            ));
            painter.text(
                Pos2::new(pod.right - 12.0, cy),
                egui::Align2::RIGHT_CENTER,
                "24:13",
                mono,
                ink,
            );
        }
    }
}

/// A fixed-size silhouette keeps different presets comparable.
pub fn thumbnail(painter: &egui::Painter, rect: Rect, selected: bool, look: &ShapeConfig) {
    let w = (rect.width() - 20.).min(76.);
    let h = 27.;
    let shape = slab(
        rect.center().x - w * 0.5,
        rect.center().y - h * 0.5,
        w,
        h,
        look.radius_at(48., 0.) * 0.56,
        look.shoulder_at(0.) * 0.56,
        false,
        look,
        0.,
    );
    let fill = if selected {
        super::theme::accent()
    } else {
        super::theme::text_secondary()
    };
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.center(), fill);
    let points = shape.rim_points();
    for &(x, y) in &points {
        mesh.colored_vertex(Pos2::new(x, y), fill);
    }
    let n = points.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, i + 1, (i + 1) % n + 1);
    }
    painter.add(Shape::mesh(mesh));
    let mut path: Vec<_> = points.iter().map(|&(x, y)| Pos2::new(x, y)).collect();
    // Rim sampling includes coincident points at joins. A closed stroke
    // must not double back there or it grows spikes beyond the tile.
    path.dedup_by(|a, b| a.distance_sq(*b) < 0.01);
    if path.len() > 2 && path[0].distance_sq(*path.last().unwrap()) < 0.01 {
        path.pop();
    }
    let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    for pair in path.windows(2) {
        painter.line_segment([pair[0], pair[1]], Stroke::new(0.8, fill));
    }
    if look.bevel {
        let inset = |p: Pos2| rect.center() + (p - rect.center()) * Vec2::new(0.88, 0.76);
        for pair in path.windows(2) {
            painter.line_segment(
                [inset(pair[0]), inset(pair[1])],
                Stroke::new(1., super::theme::card()),
            );
        }
    }
    if look.ticks {
        for dx in [-6., 0., 6.] {
            let c = rect.center() + Vec2::new(dx, h / 2.);
            painter.line_segment(
                [c, c - Vec2::new(0., 4.)],
                Stroke::new(1., super::theme::card()),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// The New View stage
// ---------------------------------------------------------------------------
//
// One persistent preview above the New View editors: the notch drawn by its
// own painter ([`crate::notch::preview`]) with its own state and live data,
// on a painted landscape. Everything the stage changes — open or resting,
// the scene, the enlarged state, the sample alert — stays in Settings and is
// never written to the configuration or shown on the desktop.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering};

use super::controls;
use super::motion;
use crate::notch::anim::lerp;
use crate::notch::frame;
use crate::notch::notify::{Notification, NotificationLevel, ToastAlert};
use crate::notch::preview;

/// Backgrounds the stage can sit on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scene {
    #[default]
    Dusk,
    Ocean,
    Daylight,
    Midnight,
}

impl Scene {
    pub const ALL: [Scene; 4] = [Scene::Dusk, Scene::Ocean, Scene::Daylight, Scene::Midnight];

    pub fn label(self) -> &'static str {
        match self {
            Scene::Dusk => "Dusk",
            Scene::Ocean => "Ocean",
            Scene::Daylight => "Daylight",
            Scene::Midnight => "Midnight",
        }
    }

    /// The prototype's CSS filter for this scene, as a colour transform on
    /// the Dusk artwork.
    fn tint(self, c: [f32; 3]) -> [f32; 3] {
        match self {
            Scene::Dusk => c,
            Scene::Ocean => saturate(hue_rotate(c, 275.0), 0.95),
            Scene::Daylight => saturate(brightness(c, 1.6), 0.5),
            Scene::Midnight => hue_rotate(brightness(c, 0.46), -32.0),
        }
    }
}

fn clamp3(c: [f32; 3]) -> [f32; 3] {
    [
        c[0].clamp(0.0, 1.0),
        c[1].clamp(0.0, 1.0),
        c[2].clamp(0.0, 1.0),
    ]
}

fn brightness(c: [f32; 3], k: f32) -> [f32; 3] {
    clamp3([c[0] * k, c[1] * k, c[2] * k])
}

/// CSS `saturate()`.
fn saturate(c: [f32; 3], s: f32) -> [f32; 3] {
    let [r, g, b] = c;
    clamp3([
        (0.213 + 0.787 * s) * r + (0.715 - 0.715 * s) * g + (0.072 - 0.072 * s) * b,
        (0.213 - 0.213 * s) * r + (0.715 + 0.285 * s) * g + (0.072 - 0.072 * s) * b,
        (0.213 - 0.213 * s) * r + (0.715 - 0.715 * s) * g + (0.072 + 0.928 * s) * b,
    ])
}

/// CSS `hue-rotate()`.
fn hue_rotate(c: [f32; 3], degrees: f32) -> [f32; 3] {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let [r, g, b] = c;
    clamp3([
        (0.213 + 0.787 * cos - 0.213 * sin) * r
            + (0.715 - 0.715 * cos - 0.715 * sin) * g
            + (0.072 - 0.072 * cos + 0.928 * sin) * b,
        (0.213 - 0.213 * cos + 0.143 * sin) * r
            + (0.715 + 0.285 * cos + 0.140 * sin) * g
            + (0.072 - 0.072 * cos - 0.283 * sin) * b,
        (0.213 - 0.213 * cos - 0.787 * sin) * r
            + (0.715 - 0.715 * cos + 0.715 * sin) * g
            + (0.072 + 0.928 * cos + 0.072 * sin) * b,
    ])
}

/// Cache the demo artwork and each colour treatment in this egui context.
pub(super) fn paint_scene(painter: &egui::Painter, frame: Rect, scene: Scene) {
    scene_layer(painter, frame, frame, scene, 9., false);
}
pub(super) fn scene_layer(
    painter: &egui::Painter,
    frame: Rect,
    bounds: Rect,
    scene: Scene,
    radius: f32,
    blur: bool,
) {
    let key = egui::Id::new(("dusk", scene.label(), blur));
    let ctx = painter.ctx();
    let tex = ctx
        .data(|d| d.get_temp::<egui::TextureHandle>(key))
        .unwrap_or_else(|| {
            let mut img = image::load_from_memory(include_bytes!("../../assets/settings-dusk.png"))
                .expect("bundled landscape")
                .into_rgb8();
            if blur {
                let small = image::imageops::thumbnail(
                    &img,
                    120,
                    (img.height() * 120 / img.width()).max(1),
                );
                img = image::imageops::blur(&small, 1.6);
            }
            if scene != Scene::Dusk {
                let mut palette = std::collections::HashMap::new();
                for pixel in img.pixels_mut() {
                    pixel.0 = *palette.entry(pixel.0).or_insert_with(|| {
                        scene
                            .tint(pixel.0.map(|v| v as f32 / 255.))
                            .map(|v| (v * 255.).round() as u8)
                    });
                }
            }
            let t = ctx.load_texture(
                scene.label(),
                egui::ColorImage::from_rgb([img.width() as usize, img.height() as usize], &img),
                Default::default(),
            );
            ctx.data_mut(|d| d.insert_temp(key, t.clone()));
            t
        });
    let size = tex.size_vec2();
    let cover = (frame.width() / size.x).max(frame.height() / size.y);
    let span = frame.size() / (size * cover);
    let uv = Rect::from_min_size(Pos2::new((1. - span.x) * 0.5, (1. - span.y) * 0.55), span);
    let mut rect = egui::epaint::RectShape::filled(bounds, radius, Color32::WHITE);
    rect.fill_texture_id = tex.id();
    let to_uv = egui::emath::RectTransform::from_to(frame, uv);
    rect.uv = to_uv.transform_rect(bounds);
    painter.add(rect);
}

pub(super) fn material(painter: &egui::Painter, rect: Rect, theme: crate::config::NotchTheme) {
    paint_scene(painter, rect, Scene::Dusk);
    painter.rect(
        rect.shrink2(Vec2::new(9., 6.)),
        7.,
        rgba(theme.default_surface(), 1.),
        Stroke::new(1., Color32::from_white_alpha(125)),
    );
}

pub(super) fn news_art(painter: &egui::Painter, rect: Rect) {
    use crate::config::ShapePreset;
    paint_scene(painter, rect, Scene::Dusk);
    for (i, preset) in [ShapePreset::Squircle, ShapePreset::Tech, ShapePreset::Bevel]
        .into_iter()
        .enumerate()
    {
        let mut look = ShapeConfig::default();
        look.apply_preset(preset);
        let center = rect.center() + Vec2::new((i as f32 - 1.) * 92., 0.);
        thumbnail(
            painter,
            Rect::from_center_size(center, Vec2::new(92., 54.)),
            false,
            &look,
        );
    }
}

/// Height of the stage when it is not enlarged: about a quarter of the
/// window, kept small enough that at least two editor rows stay visible.
pub fn compact_height(available: f32) -> f32 {
    const TWO_ROWS: f32 = 2.0 * 48.0 + 64.0;
    (available * 0.325)
        .clamp(150.0, 238.0)
        .min(available - TWO_ROWS)
        .max(96.0)
}

/// The next (or previous) switched-on widget after `current`, wrapping.
pub fn cycle(on: &[SlideKind], current: Option<SlideKind>, forward: bool) -> Option<SlideKind> {
    if on.is_empty() {
        return None;
    }
    let n = on.len();
    let at = current.and_then(|c| on.iter().position(|k| *k == c));
    let next = match (at, forward) {
        (None, _) => 0,
        (Some(i), true) => (i + 1) % n,
        (Some(i), false) => (i + n - 1) % n,
    };
    Some(on[next])
}

/// The stage's own state. Never saved.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StageState {
    pub expanded: bool,
    pub scene: Scene,
    pub enlarged: bool,
    hover_since: Option<f64>,
    hover_open: bool,
    hover_face: Option<SlideKind>,
    wheel: f32,
    /// The pointer was over the notch on the last frame: it grows a touch.
    over: bool,
}

impl Default for StageState {
    fn default() -> Self {
        Self {
            expanded: false,
            scene: Scene::Dusk,
            enlarged: false,
            hover_since: None,
            hover_open: false,
            hover_face: None,
            wheel: 0.0,
            over: false,
        }
    }
}

impl StageState {
    /// Hover opens after the configured delay and closes on leave. Returns
    /// the seconds still to wait, if a hover is pending.
    pub fn hover(&mut self, over: bool, now: f64, delay_secs: f64) -> Option<f64> {
        if !over {
            self.hover_since = None;
            self.hover_open = false;
            return None;
        }
        let since = *self.hover_since.get_or_insert(now);
        let left = delay_secs - (now - since);
        if left <= 0.0 {
            self.hover_open = true;
            None
        } else {
            Some(left)
        }
    }

    /// Whether the notch is shown open: chosen, or held open by hover.
    pub fn open(&self) -> bool {
        self.expanded || self.hover_open
    }
}

fn stage_id() -> egui::Id {
    egui::Id::new("settings_stage")
}

pub fn stage_state(ctx: &egui::Context) -> StageState {
    ctx.data(|d| d.get_temp(stage_id())).unwrap_or_default()
}

pub(super) fn set_stage_state(ctx: &egui::Context, state: StageState) {
    ctx.data_mut(|d| d.insert_temp(stage_id(), state));
}

/// Leave the large preview (Escape, a page jump).
pub fn shrink(ctx: &egui::Context) -> bool {
    let mut state = stage_state(ctx);
    let was = state.enlarged;
    state.enlarged = false;
    set_stage_state(ctx, state);
    was
}

fn alert_id() -> egui::Id {
    egui::Id::new("stage_alert")
}

/// Show the sample alert on the stage for `secs`, counted from this press.
/// The stage comes back to rest: an alert shows on the resting notch, so an
/// open one would hide it.
pub fn trigger_alert(ctx: &egui::Context, secs: f32) {
    let secs = secs.max(0.5);
    let until = ctx.input(|i| i.time) + secs as f64;
    ctx.data_mut(|d| d.insert_temp(alert_id(), (until, secs)));
    let mut state = stage_state(ctx);
    state.expanded = false;
    set_stage_state(ctx, state);
    ctx.request_repaint();
}

/// The sample alert while it shows: seconds left and its full length.
fn alert(ctx: &egui::Context) -> Option<(f64, f32)> {
    let (until, secs): (f64, f32) = ctx.data(|d| d.get_temp(alert_id()))?;
    let left = until - ctx.input(|i| i.time);
    (left > 0.0).then_some((left, secs))
}

/// Seconds the sample alert has left, or `None` when it is not showing.
#[cfg(test)]
pub fn alert_left(ctx: &egui::Context) -> Option<f64> {
    alert(ctx).map(|(left, _)| left)
}

/// The sample alert as the notch's alert pill takes it. Only ever handed to
/// the stage's own painter; the desktop notch never sees it.
fn sample_toast(left: f64, secs: f32) -> ToastAlert {
    ToastAlert {
        notification: Notification {
            id: 0,
            app: "Venu".into(),
            title: "This is a test".into(),
            body: "Alerts from your allowed apps will look like this.".into(),
            level: NotificationLevel::Info,
            timestamp_secs: 0,
            time_str: "now".into(),
            read: false,
            source_key: None,
        },
        duration: secs,
        remaining: left as f32,
    }
}

/// The Banner line as the stage shows it.
pub struct Banner {
    pub text: String,
    pub bg: Color32,
    pub fg: Color32,
    pub size: f32,
    pub italic: bool,
    /// The reminder sample is running: outlined and labelled.
    pub reminder: bool,
}

/// What the stage is asked to show this frame.
pub struct StageInput<'a> {
    pub cfg: &'a AppConfig,
    /// The widget on the notch's face.
    pub widget: Option<SlideKind>,
    /// Switched-on widgets in deck order, for the wheel.
    pub on: &'a [SlideKind],
    /// The Banner page is open: show its line, and offer the reminder.
    pub banner: Option<Banner>,
    /// Another surface (the finder, What's new) is in front.
    pub blocked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageAction {
    None,
    /// The wheel moved to another widget.
    Widget(SlideKind),
    /// "Preview reminder" was pressed.
    Reminder,
}

/// The stage's notch: its state, the notch's own painter, and the picture
/// it last drew. Direct2D objects belong to the thread that made them, so
/// this lives beside the Settings window rather than in egui's memory.
struct Live {
    /// The egui context it belongs to.
    key: u64,
    model: preview::Model,
    /// `None` when Direct2D could not start; the stage then shows no notch.
    renderer: Option<preview::Renderer>,
    texture: Option<egui::TextureHandle>,
    /// When the model was last stepped, and what it was asked then.
    time: f64,
    drive: preview::Drive,
}

/// Holds the stage's notch for the thread. When the thread ends without
/// [`release_stage`] the notch is leaked on purpose: Windows runs thread-end
/// cleanup under its loader lock, and releasing Direct2D and media objects
/// there can hang the thread for good.
pub(super) struct Slot<T>(pub Option<T>);

impl<T> Drop for Slot<T> {
    fn drop(&mut self) {
        std::mem::forget(self.0.take());
    }
}

thread_local! {
    static LIVE: RefCell<Slot<Live>> = const { RefCell::new(Slot(None)) };
}

/// Let go of the stage's notch and its drawing resources. Call before the
/// Settings window's thread ends.
pub fn release_stage() {
    let live = LIVE.with_borrow_mut(|slot| slot.0.take());
    drop(live);
}

/// A number for this egui context, so a second context on the same thread
/// (tests) starts its own notch.
pub(super) fn live_key(ctx: &egui::Context) -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    ctx.data_mut(|d| {
        *d.get_temp_mut_or_insert_with(stage_id().with("live"), || {
            NEXT.fetch_add(1, Ordering::Relaxed)
        })
    })
}

/// How open the stage's notch is right now, 0 resting to 1 open. For tests.
#[cfg(test)]
pub fn stage_expand(ctx: &egui::Context) -> Option<f32> {
    let key = live_key(ctx);
    LIVE.with_borrow(|live| {
        live.0
            .as_ref()
            .filter(|l| l.key == key)
            .map(|l| l.model.state.expand.value)
    })
}

/// The resting notch's widest moment in DIPs: its face, side segments,
/// shoulders and pods fully out.
fn resting_footprint(cfg: &AppConfig, kind: SlideKind, text_width: f32) -> Vec2 {
    let (w, h) = frame::slide_collapsed_size(cfg, kind);
    let flare = if cfg.notch.offset_y > 0 {
        0.0
    } else {
        cfg.notch.shape.shoulder_at(0.0)
    };
    let targets = layout::split_targets(&cfg.notch.split, Some(kind));
    let split: f32 = targets
        .iter()
        .flatten()
        .map(|k| match k {
            SlideKind::Marquee => layout::text_segment_width(text_width),
            k => layout::segment_width(*k),
        })
        .sum();
    let on_pill = [Some(kind), targets[0], targets[1]];
    let pods = layout::wanted_pods(&cfg.notch.pods, preview::SAMPLE_PODS, &on_pill)
        .iter()
        .flatten()
        .map(|k| k.width() + layout::POD_GAP + 2.0 * layout::pod_shoulder(flare))
        .fold(0.0, f32::max);
    Vec2::new(w + split + 2.0 * (flare + pods), h)
}

/// Draw the stage across the available width. `height` comes from
/// [`compact_height`], or fills the page when enlarged.
pub fn stage(ui: &mut egui::Ui, input: StageInput<'_>, height: f32) -> StageAction {
    let ctx = ui.ctx().clone();
    let cfg = input.cfg;
    let now = ctx.input(|i| i.time);
    let mut state = stage_state(&ctx);
    let mut action = StageAction::None;

    let (frame, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let painter = ui.painter_at(frame);
    paint_scene(&painter, frame, state.scene);
    painter.rect_stroke(
        frame,
        Rounding::same(10.0),
        Stroke::new(1.0, Color32::from_white_alpha(28)),
    );

    let alert = alert(&ctx);
    if let Some((left, _)) = alert {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
    }

    // -- the notch, drawn by its own painter -----------------------------------
    const TOOLS: f32 = 48.0;
    let wrap_reminder = input.banner.is_some() && frame.width() < 520.;
    let tools_height = TOOLS + if wrap_reminder { 40. } else { 0. };
    let floating = cfg.notch.offset_y > 0;
    let room = Vec2::new(
        frame.width() - 32.,
        frame.height() - tools_height - if floating { 24. } else { 8. },
    );
    // Monitor coordinates apply to the desktop only. Keep the same anchor
    // when navigating between editors or changing the preview's size.
    let anchor = Pos2::new(
        frame.center().x,
        frame.top() + if floating { 14. } else { 0. },
    );
    let ppp = ctx.pixels_per_point();
    let key = live_key(&ctx);

    let drawn = LIVE.with_borrow_mut(|slot| {
        let live = match &mut slot.0 {
            Some(live) if live.key == key => live,
            _ => slot.0.insert(Live {
                key,
                model: preview::Model::new(cfg),
                renderer: preview::Renderer::new().ok(),
                texture: None,
                time: f64::NAN,
                drive: preview::Drive::default(),
            }),
        };
        let text_width = live.renderer.as_mut().map(|r| r.text_width(cfg));
        let drive = preview::Drive {
            open: state.open(),
            resting: input.widget,
            open_onto: state.hover_face,
            hovered: state.over,
            toast: alert.map(|(left, secs)| sample_toast(left, secs)),
            text_width,
        };
        if live.time.is_nan() {
            live.model.settle(cfg, &drive);
        } else {
            // Until this frame nothing asked anything new: the time between
            // frames passes under the last frame's asks, and only this
            // frame's slice under the new ones. A click after a quiet spell
            // starts its motion now instead of arriving finished.
            let gap = (now - live.time).max(0.0) as f32;
            let slice = gap.min(1.0 / 60.0);
            live.model.advance(cfg, &live.drive, gap - slice);
            live.model.advance(cfg, &drive, slice);
        }
        live.time = now;
        live.drive = drive;

        let model = &live.model;
        let expand = model.state.expand.value.clamp(0.0, 1.0);
        let slides = cfg.notch.effective_slides();
        let face = slides
            .get(model.state.active)
            .copied()
            .unwrap_or(SlideKind::Clock);
        let attached_flare = |t: f32| {
            if floating {
                0.0
            } else {
                cfg.notch.shape.shoulder_at(t)
            }
        };
        let fit = |size: Vec2| (room.x / size.x.max(1.0)).min(room.y / size.y.max(1.0));
        let mut rest =
            resting_footprint(cfg, input.widget.unwrap_or(face), text_width.unwrap_or(0.0));
        let toast = model.state.toast_progress.value.clamp(0.0, 1.0);
        let (toast_w, toast_h) = frame::TOAST_SIZE;
        rest.x = lerp(
            rest.x,
            rest.x.max(toast_w + 2.0 * attached_flare(0.0)),
            toast,
        );
        rest.y = lerp(rest.y, rest.y.max(toast_h), toast);
        let (open_w, open_h) = frame::slide_expanded_size(cfg, face);
        let open = Vec2::new(open_w + 2.0 * attached_flare(1.0), open_h);
        // Blend the zoom's inverse, not the zoom: the notch grows in a
        // straight line, and size × a straight-line zoom bulges past both
        // ends mid-flight. Size ÷ a straight line only ever moves one way,
        // so the notch on screen goes from rest to open without overshoot.
        let (zoom_rest, zoom_open) = (fit(rest).min(1.0), fit(open).min(1.0));
        let scale = (1.0 / lerp(1.0 / zoom_rest.max(0.05), 1.0 / zoom_open.max(0.05), expand))
            .clamp(0.05, 1.0);

        let geo = model.geometry(cfg);
        let (split_l, split_r) = model.state.split_widths();
        let at = |x: f32, y: f32| {
            anchor + Vec2::new((x - geo.anchor.0) * scale, (y - geo.anchor.1) * scale)
        };
        let body = Rect::from_min_max(
            at(geo.shape.left, geo.shape.top),
            at(geo.shape.right, geo.shape.bottom),
        );
        let moving = model.moving();

        let mut motion = preview::Motion::Still;
        let mut image = None;
        if let Some(renderer) = live.renderer.as_mut() {
            if cfg.notch.usage.local
                && (input.widget == Some(SlideKind::Usage)
                    || state.hover_face == Some(SlideKind::Usage)
                    || live.model.state.split_shows(SlideKind::Usage))
            {
                crate::notch::usage::revision(&cfg.notch.usage, true);
            }
            let picture = renderer.render(cfg, &mut live.model, &geo, scale * ppp);
            if let Ok(picture) = picture {
                motion = picture.motion;
                let pixels = egui::ColorImage::from_rgba_premultiplied(picture.size, picture.rgba);
                match &mut live.texture {
                    Some(texture) => texture.set(pixels, egui::TextureOptions::LINEAR),
                    None => {
                        live.texture = Some(ctx.load_texture(
                            "settings_stage_notch",
                            pixels,
                            egui::TextureOptions::LINEAR,
                        ))
                    }
                }
            }
            if let Some(texture) = &live.texture {
                // One texel to one screen pixel, on the pixel grid.
                let min = at(0.0, 0.0);
                let min = Pos2::new((min.x * ppp).round() / ppp, (min.y * ppp).round() / ppp);
                let size = texture.size_vec2() / ppp;
                image = Some((texture.id(), Rect::from_min_size(min, size)));
            }
        }
        (
            body,
            [split_l * scale, split_r * scale],
            expand,
            moving,
            motion,
            image,
        )
    });
    let (body, [left, right], t, moving, motion, image) = drawn;

    if let Some((texture, rect)) = image {
        painter.image(
            texture,
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    if moving || motion == preview::Motion::Continuous {
        ctx.request_repaint();
    } else if motion == preview::Motion::Ambient {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(1.0 / 30.0));
    } else {
        // The clock, the song and the stats move on by themselves.
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
    }
    super::slots::PREVIEW_RECTS.set(&ctx, (frame, body));

    // -- hover and wheel over the notch --------------------------------------
    let notch = ui.interact(body, stage_id().with("notch"), Sense::hover());
    // The hint belongs to the resting notch; open, it would sit over the
    // panel's own content.
    let notch = if !state.open() && t < 0.01 {
        notch.on_hover_text("Scroll to change widget")
    } else {
        notch
    };
    notch.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, "Notch preview"));
    // Over the notch by position, not by widget, so the tooltip and the
    // picture never take the hover away from it.
    let over = ui.rect_contains_pointer(body.intersect(frame)) && !input.blocked;
    state.over = over;
    let targets = layout::split_targets(&cfg.notch.split, input.widget);
    // Resolve the hovered segment before expansion removes its hit area.
    if !state.open() && t < 0.01 && over && cfg.notch.split.open_hovered {
        state.hover_face = ctx
            .pointer_hover_pos()
            .and_then(|pos| {
                match layout::pill_part(pos.x, body.left(), body.right(), left, right) {
                    layout::PillPart::Left => targets[0],
                    layout::PillPart::Right => targets[1],
                    layout::PillPart::Center => None,
                }
            })
            .filter(|face| input.on.contains(face));
    } else if !over && t < 0.01 || state.expanded || !cfg.notch.split.enabled {
        state.hover_face = None;
    }
    let delay = cfg.notch.input.hover_delay_ms as f64 / 1000.0;
    if let Some(left) = state.hover(over, now, delay) {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
    }
    if over {
        let dy = ctx.input(|i| i.raw_scroll_delta.y);
        state.wheel += dy;
        if state.wheel.abs() >= 24.0 {
            let forward = state.wheel < 0.0;
            state.wheel = 0.0;
            if let Some(kind) = cycle(input.on, input.widget, forward) {
                if Some(kind) != input.widget {
                    action = StageAction::Widget(kind);
                }
            }
        }
    } else {
        state.wheel = 0.0;
    }

    // -- the Banner line --------------------------------------------------------
    if let Some(banner) = &input.banner {
        let strip = Rect::from_min_max(
            Pos2::new(frame.left() + 16.0, frame.bottom() - tools_height - 34.0),
            Pos2::new(frame.right() - 16.0, frame.bottom() - tools_height - 6.0),
        );
        if strip.top() > body.bottom() + 4.0 {
            painter.rect_filled(strip, Rounding::same(6.0), banner.bg);
            if banner.reminder {
                painter.rect_stroke(
                    strip,
                    Rounding::same(6.0),
                    Stroke::new(1.5, super::theme::accent()),
                );
            }
            let mut text = egui::RichText::new(&banner.text)
                .size(banner.size.clamp(11.0, 16.0))
                .color(banner.fg);
            if banner.italic {
                text = text.italics();
            }
            let galley = egui::WidgetText::from(text).into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                egui::TextStyle::Body,
            );
            let pos = Pos2::new(
                strip.left() + 12.0,
                strip.center().y - galley.size().y * 0.5,
            );
            painter
                .with_clip_rect(strip.shrink2(Vec2::new(8.0, 0.0)))
                .galley(pos, galley, banner.fg);
        }
    }

    tools(ui, frame, input, state, action, true)
}

pub(super) fn tools(
    ui: &mut egui::Ui,
    frame: Rect,
    input: StageInput<'_>,
    mut state: StageState,
    mut action: StageAction,
    notch: bool,
) -> StageAction {
    let ctx = ui.ctx().clone();
    let painter = ui.painter_at(frame);
    let wrap_reminder = input.banner.is_some() && frame.width() < 520.;
    const TOOLS: f32 = 48.;
    // -- tools ------------------------------------------------------------------
    let tools = Rect::from_min_max(
        Pos2::new(frame.left() + 14.0, frame.bottom() - TOOLS),
        Pos2::new(frame.right() - 14.0, frame.bottom() - 14.0),
    );
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(tools)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    row.set_clip_rect(frame.intersect(ui.clip_rect()));
    row.spacing_mut().item_spacing.x = 6.0;
    if !input.blocked {
        let dark = Color32::from_rgba_unmultiplied(16, 17, 26, 232);
        let edge = Stroke::new(1., Color32::from_rgb(61, 62, 75));
        if notch {
            let (switch, _) = row.allocate_exact_size(Vec2::new(156., 34.), Sense::hover());
            painter.rect(switch, 9., dark, edge);
            let glide = motion::animate(
                &ctx,
                stage_id().with("mode"),
                state.expanded as u8 as f32,
                0.2,
                motion::GLIDE,
                true,
            );
            painter.rect_filled(
                Rect::from_min_size(
                    switch.min + Vec2::new(4. + glide * 74., 4.),
                    Vec2::new(74., 26.),
                ),
                6.,
                Color32::from_rgb(54, 55, 65),
            );
            for (i, label) in ["Resting", "Expanded"].into_iter().enumerate() {
                let r = Rect::from_min_size(
                    switch.min + Vec2::new(i as f32 * 78., 0.),
                    Vec2::new(78., 34.),
                );
                let resp = row.interact(r, stage_id().with(label), Sense::click());
                let selected = state.expanded == (i == 1);
                resp.widget_info(|| {
                    egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, label)
                });
                painter.text(
                    r.center(),
                    egui::Align2::CENTER_CENTER,
                    label,
                    super::theme::medium(12.),
                    if selected || resp.hovered() {
                        Color32::WHITE
                    } else {
                        Color32::from_gray(195)
                    },
                );
                if resp.clicked() {
                    state.expanded = i == 1;
                    super::sound::offer(&ctx, super::sound::Cue::Click);
                }
            }
        }
        row.with_layout(egui::Layout::right_to_left(egui::Align::Center), |row| {
            let enlarge = if state.enlarged {
                "Exit large preview"
            } else {
                "Enlarge preview"
            };
            let (rect, response) = row.allocate_exact_size(Vec2::splat(34.), Sense::click());
            let response = response.on_hover_text(enlarge);
            response
                .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, enlarge));
            painter.rect(rect, 9., dark, edge);
            super::paint_icon(
                &painter,
                if state.enlarged {
                    super::Icon::Shrink
                } else {
                    super::Icon::Expand
                },
                rect.center(),
                Color32::WHITE,
            );
            if response.clicked() {
                state.enlarged = !state.enlarged;
                super::sound::offer(&ctx, super::sound::Cue::Click);
            }
            let mut scene = state.scene;
            controls::combo("stage_scene")
                .scene()
                .selected_text(egui::RichText::new(scene.label()).color(Color32::WHITE))
                .width(120.0)
                .show_ui(row, |ui| {
                    for option in Scene::ALL {
                        controls::pick(ui, &mut scene, option, option.label());
                    }
                })
                .on_hover_text("Preview background");
            state.scene = scene;
            if let Some(banner) = &input.banner {
                let label = if banner.reminder {
                    "Showing reminder"
                } else {
                    "Preview reminder"
                };
                let mut extra;
                let row = if wrap_reminder {
                    extra = row.new_child(
                        egui::UiBuilder::new().max_rect(tools.translate(Vec2::new(0., -40.))),
                    );
                    &mut extra
                } else {
                    row
                };
                if row
                    .add(controls::Btn::new(label).small())
                    .on_hover_text("Shows the banner here for three seconds")
                    .clicked()
                {
                    action = StageAction::Reminder;
                }
            }
        });
    }

    set_stage_state(&ctx, state);
    action
}
