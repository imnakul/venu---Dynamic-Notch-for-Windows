//! Composite the outgoing settings frame with the live destination. Only the
//! window's own back buffer is sampled. No pixels leave the graphics device.
use super::{motion, theme, SettingsView, VIEW_OPTIONS};
use eframe::{
    egui, egui_glow,
    glow::{self, HasContext},
};
use parking_lot::Mutex;
use std::sync::Arc;

const DURATION: f64 = 0.480;

#[derive(Clone, Copy)]
struct Sweep {
    start: f64,
    direction: f32,
    reduced: bool,
}

impl Sweep {
    fn new(
        from: SettingsView,
        to: SettingsView,
        start: f64,
        policy: motion::Policy,
    ) -> Option<Self> {
        if from == to || policy.keyboard {
            return None;
        }
        let index = |v| VIEW_OPTIONS.iter().position(|(option, _)| *option == v);
        Some(Self {
            start,
            direction: if index(to) > index(from) { 1. } else { -1. },
            reduced: policy.reduced,
        })
    }

    fn sample(self, now: f64) -> Option<(f32, f32)> {
        let duration = if self.reduced {
            motion::REDUCED_FADE_SECS
        } else {
            DURATION
        };
        let t = ((now - self.start) / duration).clamp(0., 1.);
        // The shader eases both the wave front and the reduced-motion fade.
        (t < 1.).then_some((t as f32, if self.reduced { 0. } else { self.direction }))
    }
}

#[derive(Default)]
pub(super) struct Transition {
    sweep: Option<Sweep>,
    gpu: Arc<Mutex<Renderer>>,
}

impl Transition {
    pub(super) fn paint(
        &mut self,
        ctx: &egui::Context,
        view: SettingsView,
        next: Option<SettingsView>,
        overlay: bool,
    ) {
        if next.is_none() && self.sweep.is_none() {
            return;
        }
        let policy = motion::policy(ctx);
        let mut area = ctx.screen_rect();
        area.min.y = ctx
            .data(|d| d.get_temp(egui::Id::new("header_bottom")))
            .unwrap_or(0.);
        let (now, interacting) = ctx.input(|i| {
            (
                i.time,
                i.raw_scroll_delta != egui::Vec2::ZERO
                    || (i.pointer.any_pressed()
                        && i.pointer.interact_pos().is_some_and(|p| area.contains(p))),
            )
        });
        let previous = self.sweep.take();
        let sample = previous
            .filter(|s| !overlay && !interacting && !policy.keyboard && s.reduced == policy.reduced)
            .and_then(|s| s.sample(now));
        let requested = next.and_then(|to| Sweep::new(view, to, now, policy));
        self.sweep = requested.or(previous.filter(|_| sample.is_some()));
        if self.sweep.is_some() {
            ctx.request_repaint();
        }
        if previous.is_none() && requested.is_none() {
            return;
        }
        let gpu = self.gpu.clone();
        let accent = theme::accent();
        ctx.layer_painter(egui::LayerId::debug())
            .add(egui::PaintCallback {
                rect: area,
                callback: Arc::new(egui_glow::CallbackFn::new(move |info, painter| {
                    let px = info.viewport_in_pixels();
                    // SAFETY: egui_glow invokes us on the current context and
                    // restores its viewport, blending, program and VAO afterward.
                    unsafe {
                        gpu.lock().paint(
                            painter.gl(),
                            [px.width_px, px.height_px],
                            sample,
                            requested.is_some(),
                            accent,
                        );
                    }
                })),
            });
    }

    pub(super) fn destroy(&mut self, gl: &glow::Context) {
        // SAFETY: eframe calls on_exit before destroying the GL context.
        unsafe {
            self.gpu.lock().destroy(gl);
        }
    }
}

#[derive(Default)]
struct Renderer {
    program: Option<glow::Program>,
    failed: bool,
    frames: Option<Frames>,
}

struct Frames {
    size: [i32; 2],
    old: glow::Texture,
    live: glow::Texture,
}

impl Renderer {
    unsafe fn release_frames(&mut self, gl: &glow::Context) {
        if let Some(f) = self.frames.take() {
            gl.delete_texture(f.old);
            gl.delete_texture(f.live);
        }
    }

    unsafe fn destroy(&mut self, gl: &glow::Context) {
        self.release_frames(gl);
        if let Some(program) = self.program.take() {
            gl.delete_program(program);
        }
    }

    unsafe fn paint(
        &mut self,
        gl: &glow::Context,
        size: [i32; 2],
        sample: Option<(f32, f32)>,
        capture: bool,
        accent: egui::Color32,
    ) {
        if self.failed {
            return;
        }
        if self.frames.as_ref().is_some_and(|f| f.size != size) || (sample.is_none() && !capture) {
            self.release_frames(gl);
        }
        if !capture && self.frames.is_none() {
            return;
        }
        let [w, h] = size;
        if w <= 0 || h <= 0 {
            return;
        }
        if self.program.is_none() {
            self.program = compile(gl);
            if self.program.is_none() {
                self.failed = true;
                crate::startup_log::record_event("settings_wave_shader_unavailable");
                return;
            }
        }
        let Some(program) = self.program else { return };
        let target = glow::TEXTURE_2D;
        let copy = |texture| {
            gl.bind_texture(target, Some(texture));
            gl.copy_tex_sub_image_2d(target, 0, 0, 0, 0, 0, w, h);
        };
        if let (Some(f), Some((progress, direction))) = (&self.frames, sample) {
            gl.active_texture(glow::TEXTURE1);
            copy(f.live);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(target, Some(f.old));
            gl.use_program(Some(program));
            let uniform = |name| gl.get_uniform_location(program, name);
            gl.uniform_1_i32(uniform("before").as_ref(), 0);
            gl.uniform_1_i32(uniform("afterView").as_ref(), 1);
            gl.uniform_2_f32(uniform("sweep").as_ref(), progress, direction);
            gl.uniform_3_f32(
                uniform("accent").as_ref(),
                accent.r() as f32 / 255.,
                accent.g() as f32 / 255.,
                accent.b() as f32 / 255.,
            );
            // The samples already contain premultiplied glass alpha. Replace
            // the pixels instead of compositing over the live view twice.
            gl.disable(glow::BLEND);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.active_texture(glow::TEXTURE1);
            gl.bind_texture(target, None);
            gl.active_texture(glow::TEXTURE0);
        }
        if capture {
            // A second click starts from the blended frame just displayed.
            if let Some(f) = &self.frames {
                copy(f.old);
            } else {
                if w.max(h) > gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE) {
                    return;
                }
                let Ok(old) = gl.create_texture() else {
                    return;
                };
                let Ok(live) = gl.create_texture() else {
                    gl.delete_texture(old);
                    return;
                };
                self.frames = Some(Frames { size, old, live });
                for texture in [old, live] {
                    gl.bind_texture(target, Some(texture));
                    for param in [glow::TEXTURE_MIN_FILTER, glow::TEXTURE_MAG_FILTER] {
                        gl.tex_parameter_i32(target, param, glow::LINEAR as i32);
                    }
                    for param in [glow::TEXTURE_WRAP_S, glow::TEXTURE_WRAP_T] {
                        gl.tex_parameter_i32(target, param, glow::CLAMP_TO_EDGE as i32);
                    }
                    gl.tex_image_2d(
                        target,
                        0,
                        glow::RGBA8 as i32,
                        w,
                        h,
                        0,
                        glow::RGBA,
                        glow::UNSIGNED_BYTE,
                        None,
                    );
                    if gl.get_error() != glow::NO_ERROR {
                        self.release_frames(gl);
                        return;
                    }
                }
                copy(old);
            }
        }
        gl.bind_texture(target, None);
    }
}

unsafe fn compile(gl: &glow::Context) -> Option<glow::Program> {
    let version = gl.version();
    let prefix = if version.is_embedded {
        if version.major < 3 {
            return None;
        }
        "#version 300 es\nprecision highp float;\n"
    } else {
        if version.major < 3 {
            return None;
        }
        "#version 130\n"
    };
    let program = gl.create_program().ok()?;
    for (kind, source) in [
        (
            glow::VERTEX_SHADER,
            "out vec2 uv;
        void main() {
            uv = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
            gl_Position = vec4(2.0 * uv - 1.0, 0.0, 1.0);
        }",
        ),
        (glow::FRAGMENT_SHADER, include_str!("view_wave.frag")),
    ] {
        let Ok(shader) = gl.create_shader(kind) else {
            gl.delete_program(program);
            return None;
        };
        gl.shader_source(shader, &format!("{prefix}{source}"));
        gl.compile_shader(shader);
        if !gl.get_shader_compile_status(shader) {
            gl.delete_shader(shader);
            gl.delete_program(program);
            return None;
        }
        gl.attach_shader(program, shader);
        gl.delete_shader(shader);
    }
    gl.link_program(program);
    if !gl.get_program_link_status(program) {
        gl.delete_program(program);
        return None;
    }
    Some(program)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wave_direction_follows_every_pair_of_icons() {
        for (i, (from, _)) in VIEW_OPTIONS.iter().copied().enumerate() {
            for (j, (to, _)) in VIEW_OPTIONS.iter().copied().enumerate() {
                let sweep = Sweep::new(from, to, 0., motion::Policy::default());
                if i == j {
                    assert!(sweep.is_none());
                } else {
                    let sweep = sweep.unwrap();
                    let direction = if i < j { 1. } else { -1. };
                    assert_eq!(sweep.sample(0.), Some((0., direction)));
                    assert_eq!(sweep.sample(0.240), Some((0.5, direction)));
                    assert_eq!(sweep.sample(0.480), None);
                }
            }
        }
    }

    #[test]
    fn reduced_motion_only_fades_and_keyboard_is_immediate() {
        let from = SettingsView::Experimental;
        let to = SettingsView::New;
        let mut policy = motion::Policy {
            reduced: true,
            keyboard: false,
        };
        let sweep = Sweep::new(from, to, 0., policy).unwrap();
        assert_eq!(sweep.sample(0.075), Some((0.5, 0.)));
        assert_eq!(sweep.sample(0.150), None);
        policy.keyboard = true;
        assert!(Sweep::new(from, to, 0., policy).is_none());
        policy.reduced = false;
        assert!(Sweep::new(from, to, 0., policy).is_none());
    }
}
