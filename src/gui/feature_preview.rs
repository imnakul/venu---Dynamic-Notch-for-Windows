//! Feature-specific stages share the wallpaper, zoom and controls of the notch stage.
//! All gestures stay in Settings. No window capture or desktop action dispatch.
use super::{
    controls, motion,
    notch_preview::{self as stage, Scene, StageAction, StageInput},
    theme, PageId,
};
use crate::{
    config::AppConfig,
    dock::stage::{Center, Dock, Picture},
    swipe,
};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Id, Rect, Sense, Stroke};
use std::{cell::RefCell, time::Duration};
use windows::Win32::Foundation::{POINT, RECT, SIZE};

pub(super) fn supports(page: PageId) -> bool {
    matches!(
        page,
        PageId::Dock | PageId::ControlCenter | PageId::WindowSwipe
    )
}

enum Native {
    Dock(Box<Dock>),
    Center(Box<Center>),
}
struct Image {
    texture: egui::TextureHandle,
    at: egui::Vec2,
    glass: Rect,
    radius: f32,
}
struct Cache {
    key: u64,
    page: PageId,
    renderer: Native,
    list_scrolling: bool,
    images: Vec<Image>,
}
thread_local! {
    static CACHE: RefCell<stage::Slot<Cache>> = const { RefCell::new(stage::Slot(None)) };
}
pub(super) fn release() {
    drop(CACHE.with_borrow_mut(|slot| slot.0.take()));
}

fn center_tab(ctx: &egui::Context) -> usize {
    ctx.data(|d| d.get_temp(Id::new("cc_stage"))).unwrap_or(0)
}
fn choose(ctx: &egui::Context, index: usize) {
    ctx.data_mut(|d| d.insert_temp(Id::new("cc_stage"), index));
    ctx.request_repaint();
}
const TABS: [&str; 3] = ["Controls", "Tray", "Notifications"];

fn browse(
    ui: &egui::Ui,
    response: &egui::Response,
    name: &str,
    labels: &[&str],
    current: usize,
) -> Option<usize> {
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Other,
            true,
            format!("{name}, {}. Use Left and Right to browse.", labels[current]),
        )
    });
    if !response.has_focus() {
        return None;
    }
    let ctx = &response.ctx;
    ctx.memory_mut(|m| {
        m.set_focus_lock_filter(
            response.id,
            egui::EventFilter {
                horizontal_arrows: true,
                ..Default::default()
            },
        )
    });
    if motion::policy(ctx).keyboard {
        ui.painter()
            .rect_stroke(response.rect, 9., Stroke::new(2., theme::accent()));
    }
    ctx.input_mut(|i| {
        if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) {
            Some(current.saturating_sub(1))
        } else if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) {
            Some((current + 1).min(labels.len() - 1))
        } else {
            None
        }
    })
}
pub(super) fn center_tabs(ui: &mut egui::Ui) {
    if let Some(tab) = controls::tabs(ui, "sample_center_tabs", &TABS, center_tab(ui.ctx())) {
        choose(ui.ctx(), tab);
    }
}

pub(super) fn show(
    ui: &mut egui::Ui,
    input: StageInput<'_>,
    height: f32,
    page: PageId,
) -> StageAction {
    let ctx = ui.ctx().clone();
    let state = stage::stage_state(&ctx);
    let (frame, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let p = ui.painter_at(frame);
    stage::paint_scene(&p, frame, state.scene);
    let mut area = frame.shrink2(vec2(12., 5.));
    area.max.y -= 50.;
    super::slots::PREVIEW_RECTS.set(&ctx, (frame, area));
    let blocked = input.blocked || controls::menu_open(&ctx);
    if area.is_positive() && ui.is_rect_visible(frame) {
        let mut available = true;
        if page == PageId::WindowSwipe {
            release();
            carousel(ui, frame, area, input.cfg, state.scene, blocked);
        } else {
            let key = stage::live_key(&ctx);
            let result = CACHE.with_borrow_mut(|slot| -> windows::core::Result<()> {
                let slot = &mut slot.0;
                if slot
                    .as_ref()
                    .is_none_or(|cache| cache.key != key || cache.page != page)
                {
                    let renderer = if page == PageId::Dock {
                        Native::Dock(Box::new(Dock::new()?))
                    } else {
                        Native::Center(Box::new(Center::new()?))
                    };
                    *slot = Some(Cache {
                        key,
                        page,
                        renderer,
                        list_scrolling: false,
                        images: vec![],
                    });
                }
                let cache = slot.as_mut().unwrap();
                let dpi = ctx.pixels_per_point();
                let size = SIZE {
                    cx: (area.width() * dpi).round() as i32,
                    cy: (area.height() * dpi).round() as i32,
                };
                let pointer = ctx
                    .pointer_hover_pos()
                    .filter(|&pt| !blocked && area.contains(pt) && ui.rect_contains_pointer(area))
                    .map(|pt| POINT {
                        x: ((pt.x - area.left()) * dpi) as i32,
                        y: ((pt.y - area.top()) * dpi) as i32,
                    });
                let pictures = match &mut cache.renderer {
                    Native::Dock(dock) => {
                        let dt = ctx.input(|i| i.stable_dt.min(0.05));
                        let (images, moving) = dock.draw(
                            input.cfg,
                            size,
                            dpi,
                            pointer,
                            dt,
                            motion::policy(&ctx).reduced || ctx.input(|i| i.any_touches()),
                        )?;
                        if moving {
                            ctx.request_repaint()
                        } else {
                            ctx.request_repaint_after(Duration::from_secs(1))
                        }
                        images
                    }
                    Native::Center(center) => {
                        if !blocked {
                            let response =
                                ui.interact(area, Id::new("center_preview"), Sense::click());
                            if let Some(tab) =
                                browse(ui, &response, "Control Center", &TABS, center_tab(&ctx))
                            {
                                choose(&ctx, tab);
                            }
                            if let Some(pt) = pointer {
                                let tab = center.tab_at(pt);
                                let page_step = center.page_at(pt);
                                if tab.is_some() || page_step.is_some() {
                                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if response.clicked_by(egui::PointerButton::Primary) {
                                    if let Some(tab) = tab {
                                        choose(&ctx, tab);
                                    } else if let Some(n) = page_step {
                                        center.page(n);
                                    }
                                }
                            }
                            // Consume the smoothing tail as well as the wheel event.
                            // Otherwise the same wheel notch also moves the Settings page.
                            let line = ctx.options(|o| o.line_scroll_speed).max(1.);
                            ctx.input_mut(|i| {
                                let dy = i.raw_scroll_delta.y;
                                if dy != 0. {
                                    cache.list_scrolling = !i.modifiers.command
                                        && pointer
                                            .is_some_and(|pt| center.scroll_at(pt, -dy / line));
                                }
                                if cache.list_scrolling {
                                    i.smooth_scroll_delta.y = 0.;
                                }
                            });
                        }
                        let tab = center_tab(&ctx);
                        let pos = motion::animate(
                            &ctx,
                            Id::new("cc_preview_indicator"),
                            tab as f32,
                            motion::TABS_SECS,
                            motion::GLIDE,
                            true,
                        );
                        let frame = center.draw(input.cfg, size, dpi, tab, pos)?;
                        if center.loading() {
                            ctx.request_repaint_after(Duration::from_millis(100));
                        }
                        frame.map(|f| vec![f])
                    }
                };
                if let Some(pictures) = pictures {
                    // A hover frame updates just the Dock. Reuse the unchanged clock.
                    let layers = if page == PageId::Dock && input.cfg.dock.tray {
                        2
                    } else {
                        1
                    };
                    cache.images.truncate(layers);
                    for (i, pic) in pictures.into_iter().enumerate() {
                        cache.upload(&ctx, i, pic);
                    }
                }
                for image in &cache.images {
                    let at = area.min + image.at / dpi;
                    let bounds = Rect::from_min_size(at, image.texture.size_vec2() / dpi);
                    let plate = Rect::from_min_max(
                        at + image.glass.min.to_vec2() / dpi,
                        at + image.glass.max.to_vec2() / dpi,
                    );
                    stage::scene_layer(&p, frame, plate, state.scene, image.radius / dpi, true);
                    p.image(
                        image.texture.id(),
                        bounds,
                        Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                        Color32::WHITE,
                    );
                }
                Ok(())
            });
            if result.is_err() {
                available = false;
                let r = Rect::from_center_size(area.center(), vec2(232., 46.));
                p.rect_filled(r, 9., Color32::from_rgb(27, 26, 37));
                p.text(
                    r.left_center() + vec2(12., 0.),
                    Align2::LEFT_CENTER,
                    "Preview unavailable",
                    theme::body_font(),
                    Color32::WHITE,
                );
                if !blocked
                    && ui
                        .put(
                            Rect::from_center_size(
                                r.right_center() - vec2(43., 0.),
                                vec2(66., 28.),
                            ),
                            egui::Button::new("Retry"),
                        )
                        .clicked()
                {
                    release();
                    ctx.request_repaint();
                }
            }
        }
        if available && frame.width() > 405. {
            let tip = match page {
                PageId::Dock => "Hover over the icons",
                PageId::WindowSwipe => "Drag or scroll to switch",
                PageId::ControlCenter if center_tab(&ctx) != 0 => "Scroll the sample list",
                _ => "Sample data",
            };
            let r = Rect::from_min_size(frame.left_bottom() + vec2(14., -48.), vec2(160., 34.));
            p.rect_filled(r, 9., Color32::from_rgba_unmultiplied(16, 17, 26, 218));
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                tip,
                theme::medium(12.),
                Color32::WHITE,
            );
        }
    }
    p.rect_stroke(frame, 10., Stroke::new(1., Color32::from_white_alpha(28)));
    stage::tools(ui, frame, input, state, StageAction::None, false)
}

impl Cache {
    fn upload(&mut self, ctx: &egui::Context, i: usize, pic: Picture) {
        let data = egui::ColorImage::from_rgba_premultiplied(
            [pic.size.cx as usize, pic.size.cy as usize],
            &pic.rgba,
        );
        let at = vec2(pic.at.x as f32, pic.at.y as f32);
        let [x, y, r, b] = pic.glass;
        let glass = Rect::from_min_max(pos2(x, y), pos2(r, b));
        if let Some(old) = self.images.get_mut(i) {
            old.texture.set(data, egui::TextureOptions::LINEAR);
            old.at = at;
            old.glass = glass;
            old.radius = pic.radius;
        } else {
            self.images.push(Image {
                texture: ctx.load_texture("feature_preview", data, egui::TextureOptions::LINEAR),
                at,
                glass,
                radius: pic.radius,
            });
        }
    }
}

#[derive(Clone)]
struct Carousel {
    target: usize,
    origin: usize,
    position: f32,
    wheel: swipe::Wheel,
    slide: swipe::WheelSlide,
}
impl Default for Carousel {
    fn default() -> Self {
        Self {
            target: 1,
            origin: 1,
            position: 1.,
            wheel: Default::default(),
            slide: Default::default(),
        }
    }
}

fn carousel(
    ui: &mut egui::Ui,
    frame: Rect,
    area: Rect,
    cfg: &AppConfig,
    scene: Scene,
    blocked: bool,
) {
    const NAMES: [&str; 4] = ["Photos", "Notes", "Music", "Calendar"];
    let ctx = ui.ctx();
    let id = Id::new("preview_carousel");
    let mut c = ctx.data(|d| d.get_temp::<Carousel>(id)).unwrap_or_default();
    let response = ui.interact(
        area,
        id,
        if blocked {
            Sense::hover()
        } else {
            Sense::click_and_drag()
        },
    );
    let now = ctx.input(|i| i.time);
    let reduced = motion::policy(ctx).reduced;
    let mut steps = 0;
    if !blocked && response.hovered() {
        let delta = ctx.input(|i| i.raw_scroll_delta.y);
        if delta != 0. {
            // Convert egui points back into the native wheel's 120 units per notch.
            let line = ctx.options(|o| o.line_scroll_speed).max(1.);
            steps = c
                .wheel
                .steps((delta * 120. / line).round() as i32, cfg.scroll_sensitivity);
        }
    }
    let key = if blocked {
        None
    } else {
        browse(ui, &response, "Switch Windows", &NAMES, c.target)
    };
    if let Some(next) = key {
        c.target = next;
        c.position = next as f32;
        c.slide = Default::default();
        c.wheel = Default::default();
    } else if !blocked && response.dragged() {
        if response.drag_started() {
            c.origin = c.target;
            c.slide = Default::default();
        }
        let dx = ctx.input(|i| {
            i.pointer
                .interact_pos()
                .zip(i.pointer.press_origin())
                .map_or(0., |(p, start)| p.x - start.x)
        });
        let start = ctx
            .pointer_interact_pos()
            .map_or(area.center().x, |p| p.x - dx);
        let travel = if dx < 0. {
            start - area.left()
        } else {
            area.right() - start
        };
        let count = if dx < 0. {
            c.origin
        } else {
            NAMES.len() - 1 - c.origin
        };
        let at = |offset: i32| {
            let v = swipe::position(
                (dx.abs() + offset as f32 * dx.signum()).max(0.) as i32,
                180.,
                1,
                travel as i32,
                count + 2,
                cfg.swipe_sensitivity,
            );
            c.origin as f32 + dx.signum() * (v - 1.)
        };
        let (position, target) = swipe::selection_at(c.target, at);
        c.position = position;
        c.target = target.min(NAMES.len() - 1);
    } else {
        let previous = c.target;
        c.target = swipe::scroll_target(c.target, steps, NAMES.len());
        if response.drag_stopped() {
            c.slide.settle_from(c.position, c.target, now);
        }
        c.position = c.slide.advance(previous, c.target, now);
        if !reduced && c.position != c.target as f32 {
            ctx.request_repaint();
        }
    }
    if reduced {
        c.position = c.target as f32;
        c.slide = Default::default();
    }
    let pos = c.position;
    let p = ui.painter_at(area);
    let panel = area.shrink2(vec2(4., 4.));
    use swipe::Background;
    if cfg.switch_background != Background::None {
        if cfg.switch_background == Background::Frosted {
            stage::scene_layer(&p, frame, panel, scene, 14., true);
        }
        let color = match cfg.switch_background {
            Background::Frosted => Color32::from_rgba_unmultiplied(20, 23, 31, 112),
            Background::Tint => Color32::from_rgba_unmultiplied(20, 23, 31, 82),
            _ => Color32::from_rgb(32, 30, 39),
        };
        p.rect(
            panel,
            14.,
            color,
            Stroke::new(1., Color32::from_white_alpha(40)),
        );
    }
    let field = panel.shrink2(vec2(9., 11.));
    let view = RECT {
        left: 0,
        top: 0,
        right: field.width() as i32,
        bottom: (field.height() - 24.).max(10.) as i32,
    };
    let (first, last, clip) = swipe::visible_strip(view, NAMES.len(), pos, c.target);
    let cards = field.expand(3.);
    let mut passing = cards;
    passing.min.x += clip.left as f32;
    passing.max.x = field.min.x + clip.right as f32;
    for index in (first..=last).filter(|&i| i != c.target).chain([c.target]) {
        let active = index == c.target;
        let d = index as f32 - pos;
        let d = if active { d.clamp(-1., 1.) } else { d };
        let (r, strength) = swipe::preview_layout(view, d);
        let rect = Rect::from_min_max(
            field.min + vec2(r.left as f32, r.top as f32),
            field.min + vec2(r.right as f32, r.bottom as f32),
        );
        let pic = Rect::from_center_size(
            rect.center(),
            vec2(
                rect.width().min(rect.height() * 1.85),
                rect.height().min(rect.width() / 1.85),
            ),
        );
        let paint = p.with_clip_rect(if active { cards } else { passing });
        sample(&paint, pic, index);
        paint.rect_filled(
            pic,
            5.,
            Color32::from_black_alpha((99. * (1. - strength)) as u8),
        );
        let [red, green, blue, _] = cfg.settings_window.accent;
        let accent = Color32::from_rgb(
            (red * 255.) as u8,
            (green * 255.) as u8,
            (blue * 255.) as u8,
        );
        paint.rect_stroke(
            pic.expand(1.),
            6.,
            Stroke::new(
                if active { 2.5 } else { 1. },
                if active {
                    accent
                } else {
                    Color32::from_white_alpha(64)
                },
            ),
        );
        if !active && field.width() < 335. {
            continue;
        }
        let label = Rect::from_center_size(pic.center_bottom() + vec2(0., 14.), vec2(74., 19.));
        paint.rect_filled(label, 9., Color32::from_rgb(32, 30, 39));
        paint.text(
            label.center(),
            Align2::CENTER_CENTER,
            NAMES[index],
            theme::medium(11.),
            if active {
                Color32::WHITE
            } else {
                Color32::from_gray(192)
            },
        );
    }
    ctx.data_mut(|d| d.insert_temp(id, c));
}

// Local window artwork. All dimensions are in a common 320-point canvas.
fn sample(p: &egui::Painter, r: Rect, index: usize) {
    if !p.clip_rect().intersects(r) || r.width() < 2. {
        return;
    }
    let p = &p.with_clip_rect(r);
    let k = r.width() / 320.;
    let at = |x, y| r.min + vec2(x, y) * k;
    let box_at = |x, y, w, h| Rect::from_min_size(at(x, y), vec2(w, h) * k);
    let tint = Color32::from_rgb;
    let ink = tint(242, 241, 248);
    let text = |x, y, s: &str, size, color| {
        p.text(
            at(x, y),
            Align2::LEFT_CENTER,
            s,
            theme::semibold(size * k),
            color,
        );
    };
    p.rect_filled(r, 5., tint(32, 34, 45));
    match index {
        0 => stage::paint_scene(p, r, Scene::Daylight),
        1 => {
            p.rect_filled(box_at(0., 0., 86., 174.), 4., tint(42, 45, 56));
            text(10., 32., "Notebooks", 10., ink);
            for (i, name) in ["Studio", "Travel", "Personal"].iter().enumerate() {
                let y = 55. + 22. * i as f32;
                if i == 0 {
                    p.rect_filled(box_at(6., y - 9., 74., 18.), 4. * k, tint(71, 67, 103));
                }
                p.circle_filled(
                    at(15., y),
                    3. * k,
                    [
                        tint(188, 160, 255),
                        tint(117, 214, 196),
                        tint(253, 180, 119),
                    ][i],
                );
                text(23., y, name, 9., ink);
            }
            text(104., 36., "Weekend plans", 17., ink);
            text(104., 59., "SATURDAY", 9., tint(189, 163, 249));
            for (i, name) in [
                "Pick up the camera",
                "Meet at the station",
                "Walk along the coast",
            ]
            .iter()
            .enumerate()
            {
                let y = 82. + 23. * i as f32;
                p.circle_stroke(at(110., y), 4. * k, Stroke::new(k, tint(182, 172, 230)));
                text(123., y, name, 11., ink);
            }
        }
        2 => {
            p.rect_filled(r, 5., tint(42, 31, 57));
            stage::paint_scene(p, box_at(18., 30., 122., 122.), Scene::Ocean);
            text(157., 57., "Nightfall", 19., ink);
            text(157., 79., "Evening mix", 12., tint(211, 185, 235));
            p.rect_filled(
                box_at(157., 103., 140., 3.),
                k,
                Color32::from_white_alpha(60),
            );
            p.rect_filled(box_at(157., 103., 85., 3.), k, ink);
            p.circle_filled(at(227., 132.), 13. * k, ink);
            for x in [222., 229.] {
                p.rect_filled(box_at(x, 127., 3., 10.), k, tint(42, 31, 57));
            }
        }
        _ => {
            text(20., 33., "December", 17., ink);
            for day in 1..=31 {
                let x = 31. + 42. * ((day - 1) % 7) as f32;
                let y = 60. + 23. * ((day - 1) / 7) as f32;
                if day == 12 {
                    p.circle_filled(at(x, y), 10. * k, tint(110, 88, 220));
                }
                p.text(
                    at(x, y),
                    Align2::CENTER_CENTER,
                    day,
                    theme::medium(11. * k),
                    ink,
                );
            }
        }
    }
    p.rect_filled(box_at(0., 0., 320., 16.), 3. * k, tint(47, 49, 61));
    for x in [281., 295., 309.] {
        p.circle_filled(at(x, 8.), 2. * k, tint(162, 163, 178));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Event;

    fn frame(
        ctx: &egui::Context,
        page: PageId,
        time: f64,
        events: Vec<Event>,
        blocked: bool,
        sensitivity: u16,
        reduced: bool,
    ) {
        let cfg = AppConfig {
            scroll_sensitivity: sensitivity,
            swipe_sensitivity: sensitivity,
            ..Default::default()
        };
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(860., 420.))),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ctx| {
                motion::begin_frame(ctx, reduced, false);
                egui::CentralPanel::default().show(ctx, |ui| {
                    show(
                        ui,
                        StageInput {
                            cfg: &cfg,
                            widget: None,
                            on: &[],
                            banner: None,
                            blocked,
                        },
                        ui.available_height(),
                        page,
                    );
                });
            },
        );
    }

    #[test]
    fn gestures_browse_sample_windows_and_respect_modal_overlays() {
        let ctx = egui::Context::default();
        super::super::setup_custom_fonts(&ctx);
        let mut now = 0.;
        let mut step = |events, blocked| {
            now += 0.04;
            frame(&ctx, PageId::WindowSwipe, now, events, blocked, 100, false);
            ctx.data(|d| d.get_temp::<Carousel>(Id::new("preview_carousel")))
                .unwrap()
                .target
        };
        let center = pos2(430., 112.);
        let wheel = || Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0., -40.),
            modifiers: Default::default(),
        };
        let press = |pressed| Event::PointerButton {
            pos: center,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        assert_eq!(step(vec![Event::PointerMoved(center)], false), 1);
        assert_eq!(step(vec![wheel()], true), 1);
        assert_eq!(step(vec![wheel()], false), 2);
        step(vec![press(true)], false);
        assert_eq!(
            step(vec![Event::PointerMoved(center - vec2(190., 0.))], false),
            1
        );
        assert_eq!(step(vec![Event::PointerMoved(center)], false), 2);
        assert_eq!(step(vec![press(false)], false), 2);
    }

    #[test]
    fn slow_wheel_accumulates_and_reduced_motion_lands_immediately() {
        let ctx = egui::Context::default();
        super::super::setup_custom_fonts(&ctx);
        let wheel = || Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: vec2(0., -1.),
            modifiers: Default::default(),
        };
        let mut t = 0.;
        let mut step = |events| {
            t += 0.02;
            frame(&ctx, PageId::WindowSwipe, t, events, false, 50, true);
            ctx.data(|d| d.get_temp::<Carousel>(Id::new("preview_carousel")))
                .unwrap()
        };
        step(vec![Event::PointerMoved(pos2(420., 140.))]);
        assert_eq!(step(vec![wheel()]).target, 1);
        let c = step(vec![wheel()]);
        assert_eq!((c.target, c.position), (2, 2.));
    }

    #[test]
    fn arrow_keys_browse_both_previews_without_any_slide() {
        for (page, id) in [
            (PageId::WindowSwipe, "preview_carousel"),
            (PageId::ControlCenter, "center_preview"),
        ] {
            let ctx = egui::Context::default();
            super::super::setup_custom_fonts(&ctx);
            let step = |t, events| {
                frame(&ctx, page, t, events, false, 100, false);
            };
            step(0., vec![]);
            ctx.memory_mut(|m| m.request_focus(Id::new(id)));
            step(0.01, vec![]);
            step(
                0.02,
                vec![Event::Key {
                    key: egui::Key::ArrowRight,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                }],
            );
            if page == PageId::ControlCenter {
                assert_eq!(center_tab(&ctx), 1);
            } else {
                let c = ctx.data(|d| d.get_temp::<Carousel>(Id::new(id))).unwrap();
                assert_eq!((c.target, c.position), (2, 2.));
            }
            release();
        }
    }
}
