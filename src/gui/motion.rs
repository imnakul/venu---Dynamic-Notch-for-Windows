//! Motion for the Settings window: the two easing curves, interruptible
//! transitions keyed by a stable control identity, and the reduced-motion
//! rule.
//!
//! Every transition here starts from what is on screen. Reversing halfway
//! continues from the displayed value instead of jumping to an end, and each
//! control has one clock at a time.

use eframe::egui;

/// Fast feedback: presses, menus, fades. `cubic-bezier(0.23, 1, 0.32, 1)`.
pub const FEEDBACK: Bezier = Bezier::new(0.23, 1.0, 0.32, 1.0);
/// On-screen movement: highlights sliding, the preview notch growing.
/// `cubic-bezier(0.77, 0, 0.175, 1)`.
pub const GLIDE: Bezier = Bezier::new(0.77, 0.0, 0.175, 1.0);

/// Button compress and release.
pub const PRESS_SECS: f64 = 0.13;
/// Switch track colour fade; the thumb uses the same clock.
pub const SWITCH_SECS: f64 = 0.15;
/// Rail selection slide.
pub const RAIL_SECS: f64 = 0.16;
/// Tabs and segmented highlights.
pub const TABS_SECS: f64 = 0.2;
/// Menus and the updates panel opening from their trigger.
pub const OPEN_SECS: f64 = 0.18;
/// Menus and the updates panel closing.
pub const CLOSE_SECS: f64 = 0.15;
/// The longest fade allowed while motion is reduced.
pub const REDUCED_FADE_SECS: f64 = 0.15;

/// A CSS-style cubic Bézier timing curve through (0,0) and (1,1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bezier {
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
}

impl Bezier {
    pub const fn new(x1: f64, y1: f64, x2: f64, y2: f64) -> Self {
        Self { x1, y1, x2, y2 }
    }

    fn sample(a1: f64, a2: f64, t: f64) -> f64 {
        // B(t) for control values 0, a1, a2, 1.
        let u = 1.0 - t;
        3.0 * u * u * t * a1 + 3.0 * u * t * t * a2 + t * t * t
    }

    fn slope(a1: f64, a2: f64, t: f64) -> f64 {
        let u = 1.0 - t;
        3.0 * u * u * a1 + 6.0 * u * t * (a2 - a1) + 3.0 * t * t * (1.0 - a2)
    }

    /// Progress for an elapsed fraction `x`, by solving the curve's x for
    /// `x` and reading its y.
    pub fn ease(&self, x: f64) -> f64 {
        if x <= 0.0 {
            return 0.0;
        }
        if x >= 1.0 {
            return 1.0;
        }
        // Newton first; bisection when the slope is too flat to trust.
        let mut t = x;
        for _ in 0..8 {
            let err = Self::sample(self.x1, self.x2, t) - x;
            if err.abs() < 1e-7 {
                return Self::sample(self.y1, self.y2, t);
            }
            let d = Self::slope(self.x1, self.x2, t);
            if d.abs() < 1e-6 {
                break;
            }
            t -= err / d;
        }
        let (mut lo, mut hi) = (0.0, 1.0);
        t = x;
        for _ in 0..60 {
            let v = Self::sample(self.x1, self.x2, t);
            if (v - x).abs() < 1e-7 {
                break;
            }
            if v < x {
                lo = t;
            } else {
                hi = t;
            }
            t = 0.5 * (lo + hi);
        }
        Self::sample(self.y1, self.y2, t)
    }
}

/// One running transition of a single number.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tween {
    from: f32,
    to: f32,
    start: f64,
    secs: f64,
    curve: Bezier,
}

impl Tween {
    /// Settled at `value`.
    pub fn settled(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            start: 0.0,
            secs: 0.0,
            curve: FEEDBACK,
        }
    }

    /// The value displayed at `now`.
    pub fn value(&self, now: f64) -> f32 {
        if self.secs <= 0.0 {
            return self.to;
        }
        let x = ((now - self.start) / self.secs).clamp(0.0, 1.0);
        let p = self.curve.ease(x) as f32;
        self.from + (self.to - self.from) * p
    }

    pub fn done(&self, now: f64) -> bool {
        self.secs <= 0.0 || now - self.start >= self.secs
    }

    /// Head for `to` from whatever is displayed at `now`. `secs` of zero
    /// settles at once.
    pub fn retarget(&mut self, to: f32, now: f64, secs: f64, curve: Bezier) {
        if (to - self.to).abs() <= f32::EPSILON {
            return;
        }
        let shown = self.value(now);
        *self = Self {
            from: shown,
            to,
            start: now,
            secs,
            curve,
        };
    }
}

/// How motion is allowed to behave this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Policy {
    /// Travel and scale are dropped; fades are capped.
    pub reduced: bool,
    /// The last input was the keyboard: settle immediately.
    pub keyboard: bool,
}

impl Policy {
    /// The duration a transition gets under this policy. Travel and scale
    /// (`travel`) settle at once when reduced or keyboard-driven; fades keep
    /// at most [`REDUCED_FADE_SECS`] when reduced, nothing when keyboard.
    pub fn secs(&self, secs: f64, travel: bool) -> f64 {
        if self.keyboard {
            0.0
        } else if self.reduced {
            if travel {
                0.0
            } else {
                secs.min(REDUCED_FADE_SECS)
            }
        } else {
            secs
        }
    }
}

fn policy_id() -> egui::Id {
    egui::Id::new("motion_policy")
}

/// Records this frame's policy. Called once per frame by the shell.
///
/// Typing switches to keyboard mode; moving or pressing the pointer
/// restores eligible motion.
pub fn begin_frame(ctx: &egui::Context, reduce_setting: bool, system_reduced: bool) -> Policy {
    let previous = ctx.data(|d| d.get_temp::<Policy>(policy_id()).unwrap_or_default());
    let (typed, pointed) = ctx.input(|i| {
        let typed = i
            .events
            .iter()
            .any(|e| matches!(e, egui::Event::Key { pressed: true, .. }));
        let pointed = i.events.iter().any(|e| {
            matches!(
                e,
                egui::Event::PointerMoved(_) | egui::Event::PointerButton { .. }
            )
        });
        (typed, pointed)
    });
    let keyboard = if pointed {
        false
    } else if typed {
        true
    } else {
        previous.keyboard
    };
    let policy = Policy {
        reduced: reduce_setting || system_reduced,
        keyboard,
    };
    ctx.data_mut(|d| d.insert_temp(policy_id(), policy));
    policy
}

/// The policy recorded for this frame.
pub fn policy(ctx: &egui::Context) -> Policy {
    ctx.data(|d| d.get_temp::<Policy>(policy_id()).unwrap_or_default())
}

/// Animate a number toward `target`, keyed by a stable `id`. Starts from the
/// displayed value when the target changes mid-flight. Requests a repaint
/// only while moving.
pub fn animate(
    ctx: &egui::Context,
    id: egui::Id,
    target: f32,
    secs: f64,
    curve: Bezier,
    travel: bool,
) -> f32 {
    let now = ctx.input(|i| i.time);
    let secs = policy(ctx).secs(secs, travel);
    let key = id.with("motion");
    let mut tween = ctx
        .data(|d| d.get_temp::<Tween>(key))
        .unwrap_or_else(|| Tween::settled(target));
    tween.retarget(target, now, secs, curve);
    let value = tween.value(now);
    if !tween.done(now) {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(key, tween));
    value
}

/// Jump the clock for `id` to `value` with no transition, so the next
/// `animate` call travels from there (a menu opening from nothing).
pub fn reset(ctx: &egui::Context, id: egui::Id, value: f32) {
    ctx.data_mut(|d| d.insert_temp(id.with("motion"), Tween::settled(value)));
}

/// Whether Windows has animations turned off (Settings › Accessibility ›
/// Visual effects › Animation effects).
pub fn system_reduced() -> bool {
    use windows::Win32::Foundation::BOOL;
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    let mut on = BOOL(1);
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut on as *mut BOOL as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    ok.is_ok() && !on.as_bool()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interrupted_feedback_curves_hit_their_ends_and_known_midpoints() {
        for curve in [FEEDBACK, GLIDE] {
            assert_eq!(curve.ease(0.0), 0.0);
            assert_eq!(curve.ease(1.0), 1.0);
            let mut last = 0.0;
            for i in 1..100 {
                let v = curve.ease(i as f64 / 100.0);
                assert!(v >= last - 1e-9, "monotonic");
                last = v;
            }
        }
        // Solving x then reading y matches the curve at its own parameter.
        for curve in [FEEDBACK, GLIDE] {
            for i in 1..20 {
                let t = i as f64 / 20.0;
                let x = Bezier::sample(curve.x1, curve.x2, t);
                let y = Bezier::sample(curve.y1, curve.y2, t);
                assert!((curve.ease(x) - y).abs() < 1e-4, "t={t}");
            }
        }
        // Strong ease-out: most of the distance in the first third.
        assert!(FEEDBACK.ease(1.0 / 3.0) > 0.8);
    }

    #[test]
    fn interrupted_feedback_reversal_starts_from_the_displayed_value() {
        let mut t = Tween::settled(0.0);
        t.retarget(1.0, 0.0, 0.2, GLIDE);
        let shown = t.value(0.1);
        t.retarget(0.0, 0.1, 0.2, GLIDE);
        assert!((t.value(0.1) - shown).abs() < 1e-4, "no jump on reversal");
        assert!(t.value(0.2) < shown);
        assert_eq!(t.value(0.31), 0.0, "ends at its deadline");
        assert!(t.done(0.31));
        assert!(!t.done(0.29));
    }

    #[test]
    fn interrupted_feedback_keyboard_and_reduced_motion_drop_travel() {
        let keys = Policy {
            keyboard: true,
            reduced: false,
        };
        assert_eq!(keys.secs(0.2, true), 0.0);
        assert_eq!(keys.secs(0.2, false), 0.0);
        let reduced = Policy {
            keyboard: false,
            reduced: true,
        };
        assert_eq!(reduced.secs(0.25, true), 0.0);
        assert_eq!(reduced.secs(0.25, false), REDUCED_FADE_SECS);
        assert_eq!(Policy::default().secs(0.25, true), 0.25);
    }

    #[test]
    fn interrupted_feedback_pointer_after_typing_restores_motion() {
        let ctx = egui::Context::default();
        let frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut policy = Policy::default();
            let _ = ctx.run(input, |ctx| policy = begin_frame(ctx, false, false));
            policy
        };
        let key = egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        assert!(frame(vec![key]).keyboard);
        assert!(
            frame(vec![]).keyboard,
            "stays keyboard until the pointer moves"
        );
        let moved = frame(vec![egui::Event::PointerMoved(egui::pos2(10.0, 10.0))]);
        assert!(!moved.keyboard);
    }
}
