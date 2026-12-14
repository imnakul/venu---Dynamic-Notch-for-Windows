//! A live miniature of the notch for the Shape and Layout tabs.
//!
//! Built from the very outline the real notch fills ([`NotchShape`]), the
//! user's [`ShapeConfig`], the theme's palette and the split/pod layout
//! maths in [`crate::notch::layout`], so what the sliders show is what the
//! notch draws. It is a static drawing: it asks egui for no frames of its own,
//! so an open Settings window costs nothing while you are not touching it.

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
        SlideKind::Usage => "Context 64%",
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
// One persistent preview above the New View editors. It is drawn from the
// same outline, palette and sizes as the notch, on a painted landscape (no
// files, no fetches). Everything it changes — open or resting, the scene,
// the enlarged state, the sample track — lives in egui memory and is never
// written to the configuration.

use super::controls;
use super::motion;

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
fn paint_scene(painter: &egui::Painter, frame: Rect, scene: Scene) {
    let key = egui::Id::new(("dusk", scene.label()));
    let ctx = painter.ctx();
    let tex = ctx
        .data(|d| d.get_temp::<egui::TextureHandle>(key))
        .unwrap_or_else(|| {
            let mut img = image::load_from_memory(include_bytes!("../../assets/settings-dusk.png"))
                .expect("bundled landscape")
                .into_rgb8();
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
    let mut rect = egui::epaint::RectShape::filled(frame, 9., Color32::WHITE);
    rect.fill_texture_id = tex.id();
    rect.uv = uv;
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

/// How long the stage's notch takes to open and to close, and to swap its
/// contents.
pub const STAGE_OPEN_SECS: f64 = 0.25;
pub const STAGE_CLOSE_SECS: f64 = 0.20;
pub const STAGE_FADE_SECS: f64 = 0.15;

/// The glide's duration toward `open`.
pub fn glide_secs(open: bool) -> f64 {
    if open {
        STAGE_OPEN_SECS
    } else {
        STAGE_CLOSE_SECS
    }
}

/// The notch's own resting or expanded size, in its pixels.
pub fn native_size(cfg: &AppConfig, open: bool) -> Vec2 {
    if open {
        Vec2::new(
            cfg.notch.expanded_width as f32,
            cfg.notch.expanded_height as f32,
        )
    } else {
        Vec2::new(
            cfg.notch.collapsed_width as f32,
            (cfg.notch.collapsed_height as f32).max(cfg.notch.padded_pill_height(18.0)),
        )
    }
}

/// The size between resting (`t` = 0) and expanded (`t` = 1).
pub fn glide_size(cfg: &AppConfig, t: f32, resting_scale: f32, expanded_scale: f32) -> Vec2 {
    let t = t.clamp(0.0, 1.0);
    native_size(cfg, false) * resting_scale * (1. - t) + native_size(cfg, true) * expanded_scale * t
}

/// The scale that fits the expanded notch inside `room`, never enlarging.
/// The resting pill has its own limit so it stays readable on short windows.
pub fn fit_scale(cfg: &AppConfig, room: Vec2) -> f32 {
    let open = native_size(cfg, true);
    (room.x / open.x.max(1.0))
        .min(room.y / open.y.max(1.0))
        .clamp(0.05, 1.0)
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
    playing: bool,
    track: usize,
    segments: [Option<SlideKind>; 2],
    pods: [Option<PodKind>; 2],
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
            playing: true,
            track: 0,
            segments: [None; 2],
            pods: [None; 2],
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
    egui::Id::new("stage_alert_until")
}

/// Show the sample alert on the stage for `secs`, counted from this press.
pub fn trigger_alert(ctx: &egui::Context, secs: f32) {
    let until = ctx.input(|i| i.time) + secs.max(0.5) as f64;
    ctx.data_mut(|d| d.insert_temp(alert_id(), until));
    ctx.request_repaint();
}

/// Seconds the sample alert has left, or `None` when it is not showing.
pub fn alert_left(ctx: &egui::Context) -> Option<f64> {
    let until: f64 = ctx.data(|d| d.get_temp(alert_id()))?;
    let left = until - ctx.input(|i| i.time);
    (left > 0.0).then_some(left)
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

const TRACKS: [(&str, &str); 3] = [
    ("A Moment Apart", "Sample · 2:41"),
    ("Night Drive", "Sample · 3:12"),
    ("Low Tide", "Sample · 4:05"),
];

// Retain the outgoing face until it has slid away. Reversing a toggle
// reuses the displayed width, including during a partial transition.
fn side_glide<T: Copy>(
    ctx: &egui::Context,
    id: egui::Id,
    shown: &mut Option<T>,
    target: Option<T>,
    width: f32,
) -> f32 {
    let value = motion::animate(
        ctx,
        id,
        width,
        glide_secs(target.is_some()),
        motion::GLIDE,
        true,
    );
    if target.is_some() || value <= 0.0 {
        *shown = target;
    }
    value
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

    let alert = alert_left(&ctx);
    if let Some(left) = alert {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
    }

    // -- geometry -----------------------------------------------------------
    const TOOLS: f32 = 48.0;
    let wrap_reminder = input.banner.is_some() && frame.width() < 520.;
    let tools_height = TOOLS + if wrap_reminder { 40. } else { 0. };
    let room = Vec2::new(
        frame.width() - 32.,
        frame.height() - tools_height - if cfg.notch.offset_y > 0 { 24. } else { 8. },
    );
    let open_scale = fit_scale(cfg, room);
    let open_target = state.open() || alert.is_some();
    let t = motion::animate(
        &ctx,
        stage_id().with("glide"),
        open_target as u8 as f32,
        glide_secs(open_target),
        motion::GLIDE,
        true,
    );
    let fade = motion::animate(
        &ctx,
        stage_id().with("fade"),
        open_target as u8 as f32,
        STAGE_FADE_SECS,
        motion::GLIDE,
        false,
    );
    let rest = native_size(cfg, false);
    let kind = input.widget.unwrap_or(SlideKind::Clock);
    let targets = layout::split_targets(&cfg.notch.split, Some(kind));
    let text_size = cfg.marquee.pill_font(13.);
    let widths = [0, 1].map(|i| {
        let width = match targets[i] {
            Some(SlideKind::Marquee) => layout::text_segment_width(
                painter
                    .layout_no_wrap(
                        cfg.text.trim().to_owned(),
                        egui::FontId::proportional(text_size),
                        Color32::WHITE,
                    )
                    .size()
                    .x,
            ),
            Some(k) => layout::segment_width(k),
            None => 0.,
        };
        side_glide(
            &ctx,
            stage_id().with(("segment", i)),
            &mut state.segments[i],
            targets[i],
            width,
        )
    });
    // Demonstrate enabled activities without starting any desktop sessions.
    let live = layout::PodCandidates {
        agent: true,
        timer: true,
        calendar: true,
        media: true,
    };
    let wanted = layout::wanted_pods(&cfg.notch.pods, live, &[Some(kind), targets[0], targets[1]]);
    let seated = layout::assign_sides(state.pods, wanted);
    let amounts = [0, 1].map(|i| {
        side_glide(
            &ctx,
            stage_id().with(("pod", i)),
            &mut state.pods[i],
            seated[i],
            seated[i].is_some() as u8 as f32,
        )
    });
    let flare = if cfg.notch.offset_y > 0 {
        0.
    } else {
        cfg.notch.shape.shoulder_at(0.)
    };
    let reach = (0..2)
        .filter_map(|i| {
            state.pods[i].map(|k| {
                amounts[i] * (k.width() + layout::POD_GAP + 2. * layout::pod_shoulder(flare))
            })
        })
        .fold(0f32, f32::max);
    let total = rest.x + widths[0] + widths[1] + 2. * (flare + reach);
    let rest_scale = (room.x / total.max(1.))
        .min(room.y / rest.y.max(1.))
        .min(1.);
    let scale = rest_scale + (open_scale - rest_scale) * t;
    let mut size = glide_size(cfg, t, rest_scale, open_scale);
    let [left, right] = widths.map(|w| w * rest_scale * (1. - t));
    size.x += left + right;
    let floating = cfg.notch.offset_y > 0;
    let half = size.x * 0.5;
    // Monitor coordinates apply to the desktop only. Keep the same anchor
    // when navigating between editors or changing the preview's size.
    let top = frame.top() + if floating { 14. } else { 0. };
    let centre_x = frame.center().x;

    let look = &cfg.notch.shape;
    let pal = palette(cfg);
    let rest_h = native_size(cfg, false).y;
    let shoulder = if floating {
        0.0
    } else {
        look.shoulder_at(t) * scale
    };
    let shape = slab(
        centre_x - half,
        top,
        size.x,
        size.y,
        look.radius_at(rest_h, t) * scale,
        shoulder,
        floating,
        look,
        t,
    );
    for (i, pod) in state.pods.iter().enumerate() {
        let Some(k) = *pod else { continue };
        let amount = amounts[i] * (1. - t);
        if amount < 0.001 {
            continue;
        }
        let ps = layout::pod_shoulder(flare) * rest_scale;
        let (l, r) = layout::pod_span(
            i,
            amount,
            shape.left,
            shape.right,
            shoulder,
            k.width() * rest_scale,
            ps,
        );
        let pod = slab(
            l,
            top,
            r - l,
            rest.y * rest_scale,
            look.radius_at(rest_h, 0.) * rest_scale,
            ps,
            floating,
            look,
            1.,
        );
        let mut clip = frame;
        if i == 0 {
            clip.min.x = shape.right;
        } else {
            clip.max.x = shape.left;
        }
        let mut p = painter.with_clip_rect(clip);
        p.set_opacity(amount);
        paint_slab(&p, &pod, cfg, &pal, 1.);
        if rest_scale >= 0.9 && matches!(k, PodKind::Timer | PodKind::Agent) {
            paint_pod_face(&p, &pod, k, cfg, &pal);
        } else {
            let label = match k {
                PodKind::Calendar => "12m",
                PodKind::Media => "Playing",
                PodKind::Agent => "0:42",
                PodKind::Timer => "24:13",
            };
            p.text(
                Pos2::new((l + r) * 0.5, (top + pod.bottom) * 0.5),
                egui::Align2::CENTER_CENTER,
                label,
                super::theme::medium(12. * rest_scale),
                rgba(pal.text_hi, 1.),
            );
        }
    }
    paint_slab(&painter, &shape, cfg, &pal, 1.0);
    let fx = &cfg.notch.border_effect;
    super::effect_preview::paint(&painter, fx, &shape, fx.scope.visibility(t));
    let body = Rect::from_min_max(
        Pos2::new(shape.left, shape.top),
        Pos2::new(shape.right, shape.bottom),
    );
    super::slots::PREVIEW_RECTS.set(&ctx, (frame, body));
    let inner = painter.with_clip_rect(body.intersect(frame));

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
    // Over the notch by position, not by widget. The transport buttons on an
    // open notch take the pointer's hover, so asking the notch closed it
    // under them, the buttons went, it opened again, and it stuck halfway.
    let over = ui.rect_contains_pointer(body.intersect(frame)) && !input.blocked;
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

    // -- contents, crossfaded -------------------------------------------------
    let ink = |a: f32| rgba(pal.text_hi, a);
    let soft = |a: f32| rgba(pal.text_lo, a);
    let rest_a = 1.0 - fade;
    if rest_a > 0.01 {
        let mut body = body;
        body.min.x += left;
        body.max.x -= right;
        for (i, (width, edge, dir)) in [(left, body.left(), -1.), (right, body.right(), 1.)]
            .into_iter()
            .enumerate()
        {
            let Some(face) = state.segments[i] else {
                continue;
            };
            if width < 1. {
                continue;
            }
            let cell = Rect::from_center_size(
                Pos2::new(edge + dir * width * 0.5, body.center().y),
                Vec2::new(width, body.height()),
            );
            let a = rest_a * (width / 32.).min(1.);
            inner.line_segment(
                [
                    Pos2::new(edge, body.top() + body.height() * 0.3),
                    Pos2::new(edge, body.bottom() - body.height() * 0.3),
                ],
                Stroke::new(1., rgba(pal.rule, a)),
            );
            let (label, sz) = if face == SlideKind::Marquee {
                (cfg.text.trim(), text_size)
            } else {
                (sample(face), 12.)
            };
            inner
                .with_clip_rect(cell.intersect(inner.clip_rect()))
                .text(
                    cell.center(),
                    egui::Align2::CENTER_CENTER,
                    label,
                    egui::FontId::proportional(sz * scale),
                    ink(a),
                );
        }
        let inner = inner.with_clip_rect(body.intersect(inner.clip_rect()));
        let text = match kind {
            SlideKind::Marquee => cfg.text.trim(),
            SlideKind::Media => TRACKS[state.track % TRACKS.len()].0,
            other => sample(other),
        };
        let media = kind == SlideKind::Media && body.width() >= 156.;
        let side = (body.height() - 12.).clamp(14., 26.);
        let gap = if body.width() >= 224. { 13. } else { 8. };
        let margin = if media { side + gap + 10. } else { 6. };
        let bounds = body.shrink2(Vec2::new(margin, 0.));
        let mut job = egui::text::LayoutJob::simple_singleline(
            text.to_owned(),
            super::theme::medium(
                (if body.width() >= 224. {
                    14.0_f32
                } else {
                    12.5_f32
                } * scale)
                    .max(10.),
            ),
            ink(rest_a),
        );
        job.wrap.max_width = bounds.width().max(1.);
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        let galley = inner.layout_job(job);
        // Keep the title optically centered. Artwork and equalizer travel
        // with its measured width instead of hugging the outer corners.
        if media {
            let distance = galley.size().x * 0.5 + gap + side * 0.5;
            let art =
                Rect::from_center_size(body.center() - Vec2::new(distance, 0.), Vec2::splat(side));
            let mut cover = inner.clone();
            cover.set_opacity(rest_a);
            paint_scene(&cover, art, Scene::Dusk);
            let wave = body.center() + Vec2::new(distance, 0.);
            for (i, h) in [0.34, 0.64, 0.92, 0.48, 0.79, 0.56, 0.38]
                .into_iter()
                .enumerate()
            {
                let center = wave + Vec2::new((i as f32 - 3.) * side / 7., 0.);
                let height = if state.playing { h * side } else { 3. };
                inner.rect_filled(
                    Rect::from_center_size(center, Vec2::new(side / 10., height)),
                    1.2,
                    rgba(cfg.notch.accent, rest_a),
                );
            }
        }
        inner
            .with_clip_rect(bounds.intersect(inner.clip_rect()))
            .galley(
                egui::pos2(
                    (body.center().x - galley.size().x / 2.).max(bounds.left()),
                    body.center().y - galley.size().y / 2.,
                ),
                galley,
                ink(rest_a),
            );
    }
    if fade > 0.01 {
        let kind = state
            .hover_face
            .filter(|face| input.on.contains(face))
            .unwrap_or(kind);
        let a = fade;
        let pad = (22.0 * scale).max(10.0);
        let left = body.left() + pad + shoulder;
        let line = |y: f32| body.top() + body.height() * y;
        if alert.is_some() {
            let chip = Rect::from_min_size(Pos2::new(left, line(0.18)), Vec2::new(54.0, 16.0));
            inner.rect_filled(chip, Rounding::same(8.0), rgba(cfg.notch.accent, a * 0.9));
            inner.text(
                chip.center(),
                egui::Align2::CENTER_CENTER,
                "SAMPLE",
                egui::FontId::proportional(9.5),
                Color32::from_white_alpha((a * 255.0) as u8),
            );
            inner.text(
                Pos2::new(left, line(0.48)),
                egui::Align2::LEFT_CENTER,
                "Venu · This is a test",
                egui::FontId::proportional((17.0 * scale).max(11.0)),
                ink(a),
            );
            inner.text(
                Pos2::new(left, line(0.7)),
                egui::Align2::LEFT_CENTER,
                "Alerts from your allowed apps will look like this.",
                egui::FontId::proportional((12.0 * scale).max(9.5)),
                soft(a),
            );
        } else if kind == SlideKind::Media {
            let side = (body.height() * 0.46).min(body.width() * 0.25);
            let art = Rect::from_min_size(Pos2::new(left, line(0.16)), Vec2::splat(side));
            paint_scene(
                &inner.with_clip_rect(art.intersect(inner.clip_rect())),
                art,
                Scene::Ocean,
            );
            let (title, sub) = TRACKS[state.track % TRACKS.len()];
            inner.text(
                Pos2::new(art.right() + pad * 0.6, art.top() + side * 0.32),
                egui::Align2::LEFT_CENTER,
                title,
                egui::FontId::proportional((16.0 * scale).max(11.0)),
                ink(a),
            );
            inner.text(
                Pos2::new(art.right() + pad * 0.6, art.top() + side * 0.72),
                egui::Align2::LEFT_CENTER,
                sub,
                egui::FontId::proportional((11.0 * scale).max(9.5)),
                soft(a),
            );
            // Transport: changes the sample only.
            let cy = line(0.8);
            let gap = (34.0 * scale).max(22.0);
            let glyph = (9.0 * scale).max(6.0);
            for (i, id) in ["prev", "play", "next"].into_iter().enumerate() {
                let c = Pos2::new(body.center().x + (i as f32 - 1.0) * gap, cy);
                let hit = Rect::from_center_size(c, Vec2::splat(glyph * 2.6));
                let label = match (id, state.playing) {
                    ("prev", _) => "Previous sample track",
                    ("next", _) => "Next sample track",
                    (_, true) => "Pause sample",
                    _ => "Play sample",
                };
                let r = ui.interact(hit.intersect(frame), stage_id().with(id), Sense::click());
                r.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, a > 0.5, label)
                });
                let hovered = r.hovered() && a > 0.5;
                if hovered {
                    inner.circle_filled(c, glyph * 1.3, Color32::from_white_alpha(22));
                }
                if r.clicked() && a > 0.5 && !input.blocked {
                    match id {
                        "prev" => state.track = (state.track + TRACKS.len() - 1) % TRACKS.len(),
                        "next" => state.track = (state.track + 1) % TRACKS.len(),
                        _ => state.playing = !state.playing,
                    }
                }
                let stroke = Stroke::new(1.6, ink(a));
                match (id, state.playing) {
                    ("prev" | "next", _) => {
                        let dir = if id == "next" { 1.0 } else { -1.0 };
                        let tip = c + Vec2::new(glyph * 0.6 * dir, 0.0);
                        inner.add(Shape::convex_polygon(
                            vec![
                                tip,
                                c + Vec2::new(-glyph * 0.5 * dir, -glyph * 0.6),
                                c + Vec2::new(-glyph * 0.5 * dir, glyph * 0.6),
                            ],
                            ink(a),
                            Stroke::NONE,
                        ));
                        let bar = c.x + glyph * 0.75 * dir;
                        inner.line_segment(
                            [
                                Pos2::new(bar, c.y - glyph * 0.6),
                                Pos2::new(bar, c.y + glyph * 0.6),
                            ],
                            stroke,
                        );
                    }
                    (_, true) => {
                        for dx in [-0.3, 0.3] {
                            let x = c.x + glyph * dx;
                            inner.line_segment(
                                [
                                    Pos2::new(x, c.y - glyph * 0.65),
                                    Pos2::new(x, c.y + glyph * 0.65),
                                ],
                                Stroke::new(2.2, ink(a)),
                            );
                        }
                    }
                    _ => {
                        inner.add(Shape::convex_polygon(
                            vec![
                                c + Vec2::new(glyph * 0.7, 0.0),
                                c + Vec2::new(-glyph * 0.45, -glyph * 0.7),
                                c + Vec2::new(-glyph * 0.45, glyph * 0.7),
                            ],
                            ink(a),
                            Stroke::NONE,
                        ));
                    }
                }
            }
        } else if kind == SlideKind::Clock {
            inner.text(
                Pos2::new(left, line(0.4)),
                egui::Align2::LEFT_CENTER,
                "9:41",
                egui::FontId::monospace((34.0 * scale).max(14.0)),
                ink(a),
            );
            inner.text(
                Pos2::new(left + 2.0, line(0.68)),
                egui::Align2::LEFT_CENTER,
                "TUESDAY",
                egui::FontId::monospace((10.0 * scale).max(8.0)),
                soft(a),
            );
        } else {
            inner.text(
                Pos2::new(left, line(0.26)),
                egui::Align2::LEFT_CENTER,
                kind.label().to_uppercase(),
                egui::FontId::proportional((10.0 * scale).max(8.0)),
                soft(a),
            );
            let text = if kind == SlideKind::Marquee {
                cfg.text.trim()
            } else {
                sample(kind)
            };
            inner.text(
                Pos2::new(left, line(0.52)),
                egui::Align2::LEFT_CENTER,
                text,
                egui::FontId::proportional((20.0 * scale).max(12.0)),
                ink(a),
            );
        }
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
        let (switch, _) = row.allocate_exact_size(Vec2::new(156., 34.), Sense::hover());
        let dark = Color32::from_rgba_unmultiplied(16, 17, 26, 232);
        let edge = Stroke::new(1., Color32::from_rgb(61, 62, 75));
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
