//! The settings window's component set.
//!
//! Every control in the window comes from here or from egui's stock widgets
//! styled by [`theme::apply_style`]. They share one height, one corner radius,
//! one type scale and one way of answering the pointer, which is what makes a
//! button on one page look like a button on every other.
//!
//! - [`Btn`]: buttons, in four kinds (secondary, primary, ghost, danger).
//! - [`check`]: a checkbox, for picking several things from a set.
//! - [`combo`] / [`choice`] / [`pick`]: dropdowns.
//! - [`field`] / [`area`]: single- and multi-line text inputs.
//! - [`Slider`]: a thin rail, a round knob and a value box.
//! - [`tabs`]: text tabs with a gliding underline.
//!
//! On/off settings use the switch in `ToggleExt` (in `gui/mod.rs`).

use std::ops::RangeInclusive;

use eframe::egui::{
    self, emath::Numeric, Align2, Color32, Margin, Rangef, Rect, RichText, Rounding, Sense, Stroke,
    Vec2, WidgetText,
};

use super::theme;

/// Height of every button, field and dropdown.
pub const CONTROL_HEIGHT: f32 = 30.0;
/// Corner radius of every control.
pub const CONTROL_RADIUS: f32 = crate::design::CONTROL;
/// Inner padding of a text input. With the label size this lands the field
/// on [`CONTROL_HEIGHT`].
pub const FIELD_MARGIN: Margin = Margin {
    left: 10.0,
    right: 10.0,
    top: 7.0,
    bottom: 7.0,
};
/// How far a pressed control shrinks. Small enough to read as give, not as
/// movement.
const PRESS_SCALE: f32 = 0.97;

// -- buttons -------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Secondary,
    Primary,
    Ghost,
    Danger,
}

/// A button. Secondary by default; `.primary()` for the one main action in a
/// group, `.ghost()` for quiet inline actions, `.danger()` for destructive ones.
/// Shrinks slightly while pressed. `.busy(true)` shows a spinner before the
/// text and ignores clicks while the work runs.
pub struct Btn {
    text: WidgetText,
    kind: Kind,
    selected: bool,
    small: bool,
    busy: bool,
}

impl Btn {
    pub fn new(text: impl Into<WidgetText>) -> Self {
        Btn {
            text: text.into(),
            kind: Kind::Secondary,
            selected: false,
            small: false,
            busy: false,
        }
    }
    pub fn primary(mut self) -> Self {
        self.kind = Kind::Primary;
        self
    }
    pub fn ghost(mut self) -> Self {
        self.kind = Kind::Ghost;
        self
    }
    pub fn danger(mut self) -> Self {
        self.kind = Kind::Danger;
        self
    }
    /// Drawn as the picked one of a set: the accent wash and an accent edge.
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }
    /// A shorter button for actions inside a row (Copy, Clear, Reset).
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }
    /// Working: a spinner before the text, and clicks do nothing.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }
}

/// Space a busy button's spinner takes before its text.
const SPINNER: f32 = 14.0;
const SPINNER_GAP: f32 = 8.0;

impl egui::Widget for Btn {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let (height, pad, size) = if self.small {
            (26.0, 10.0, theme::SIZE_HELP)
        } else {
            (CONTROL_HEIGHT, 14.0, theme::SIZE_LABEL)
        };
        let galley = self.text.into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            theme::medium(size),
        );
        let lead = if self.busy {
            SPINNER + SPINNER_GAP
        } else {
            0.0
        };
        let desired = Vec2::new(galley.size().x + lead + 2.0 * pad, height);
        let sense = if self.busy {
            Sense::hover()
        } else {
            Sense::click()
        };
        let (rect, response) = ui.allocate_exact_size(desired, sense);
        if response.clicked() {
            super::sound::offer(ui.ctx(), super::sound::Cue::Click);
        }
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), galley.text())
        });
        if ui.is_rect_visible(rect) {
            let ctx = ui.ctx();
            let enabled = ui.is_enabled();
            let hover = ctx.animate_bool_with_time(
                response.id.with("hover"),
                enabled && response.hovered(),
                0.12,
            );
            let press = super::motion::animate(
                ctx,
                response.id.with("press"),
                if enabled && response.is_pointer_button_down_on() {
                    1.0
                } else {
                    0.0
                },
                super::motion::PRESS_SECS,
                super::motion::FEEDBACK,
                true,
            );
            let accent = theme::accent();
            let (rest, lit, stroke, text) = match (self.kind, self.selected) {
                (_, true) => (
                    theme::accent_wash(),
                    theme::accent_wash(),
                    accent.gamma_multiply(0.7),
                    theme::text_primary(),
                ),
                (Kind::Primary, _) => (
                    accent,
                    lerp(accent, Color32::WHITE, 0.12),
                    Color32::TRANSPARENT,
                    theme::on_accent(),
                ),
                (Kind::Secondary, _) => (
                    theme::surface(),
                    theme::surface_hover(),
                    theme::outline(),
                    theme::text_primary(),
                ),
                (Kind::Ghost, _) => (
                    Color32::TRANSPARENT,
                    theme::surface(),
                    Color32::TRANSPARENT,
                    theme::text_secondary(),
                ),
                (Kind::Danger, _) => (
                    theme::surface(),
                    Color32::from_rgba_unmultiplied(239, 68, 68, 40),
                    theme::outline(),
                    DANGER,
                ),
            };
            let shape = Rect::from_center_size(
                rect.center(),
                rect.size() * egui::lerp(1.0..=PRESS_SCALE, press),
            );
            ui.painter().rect(
                shape,
                Rounding::same(CONTROL_RADIUS),
                lerp(rest, lit, hover),
                Stroke::new(1.0, stroke),
            );
            let text = if self.kind == Kind::Ghost {
                lerp(text, theme::text_primary(), hover)
            } else {
                text
            };
            let pos = shape.center() - galley.size() * 0.5 + Vec2::new(lead * 0.5, 0.0);
            if self.busy {
                let spinner = Rect::from_center_size(
                    egui::pos2(pos.x - SPINNER_GAP - SPINNER * 0.5, shape.center().y),
                    Vec2::splat(SPINNER),
                );
                egui::Spinner::new()
                    .size(SPINNER)
                    .color(text)
                    .paint_at(ui, spinner);
            }
            ui.painter().galley(pos, galley, text);
        }
        if self.busy {
            return response;
        }
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}

/// A secondary button: the default for any action.
pub fn button(ui: &mut egui::Ui, text: impl Into<WidgetText>) -> egui::Response {
    ui.add(Btn::new(text))
}

/// A short secondary button, for actions inside a row.
pub fn small_button(ui: &mut egui::Ui, text: impl Into<WidgetText>) -> egui::Response {
    ui.add(Btn::new(text).small())
}

/// The red used for destructive actions and errors.
pub const DANGER: Color32 = Color32::from_rgb(248, 113, 113);

// -- checkbox ------------------------------------------------------------

/// A checkbox: for picking any number of things from a set (edges, styles,
/// items). A single on/off setting uses the switch instead.
pub fn check(ui: &mut egui::Ui, on: &mut bool, label: impl Into<WidgetText>) -> egui::Response {
    let label: WidgetText = label.into();
    let galley = (!label.is_empty()).then(|| {
        label.into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            theme::medium(theme::SIZE_LABEL),
        )
    });
    let box_size = 18.0;
    let text_width = galley.as_ref().map_or(0.0, |g| g.size().x + 8.0);
    let (rect, mut response) =
        ui.allocate_exact_size(Vec2::new(box_size + text_width, 24.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *on, "")
    });
    if ui.is_rect_visible(rect) {
        let ctx = ui.ctx();
        let t = ctx.animate_bool_with_time(response.id, *on, 0.12);
        let hover = ctx.animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.1);
        let press = ctx.animate_bool_with_time(
            response.id.with("press"),
            response.is_pointer_button_down_on(),
            0.08,
        );
        let square = Rect::from_center_size(
            egui::pos2(rect.left() + box_size * 0.5, rect.center().y),
            Vec2::splat(box_size * egui::lerp(1.0..=0.92, press)),
        );
        let off_fill = lerp(theme::field(), theme::surface_hover(), hover);
        let off_edge = lerp(theme::outline_strong(), theme::text_tertiary(), hover);
        ui.painter().rect(
            square,
            Rounding::same(4.0),
            lerp(off_fill, theme::accent(), t),
            Stroke::new(1.0, lerp(off_edge, theme::accent(), t)),
        );
        if t > 0.0 {
            // The tick draws itself in, short stroke first.
            let c = square.center();
            let s = square.width() / 18.0;
            let a = c + Vec2::new(-4.0, 0.2) * s;
            let b = c + Vec2::new(-1.2, 3.0) * s;
            let d = c + Vec2::new(4.2, -2.8) * s;
            let stroke = Stroke::new(1.8, theme::on_accent());
            let first = (t / 0.4).min(1.0);
            ui.painter().line_segment([a, a + (b - a) * first], stroke);
            if t > 0.4 {
                let second = (t - 0.4) / 0.6;
                ui.painter().line_segment([b, b + (d - b) * second], stroke);
            }
        }
        if let Some(galley) = galley {
            let pos = egui::pos2(
                square.right() + 8.0,
                rect.center().y - galley.size().y * 0.5,
            );
            ui.painter().galley(pos, galley, theme::text_primary());
        }
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

// -- text inputs ---------------------------------------------------------

/// A single-line text input at the shared control height.
pub fn field(text: &mut dyn egui::TextBuffer) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(text)
        .margin(FIELD_MARGIN)
        .font(theme::medium(theme::SIZE_LABEL))
}

/// A multi-line text input, padded like [`field`].
pub fn area(text: &mut dyn egui::TextBuffer) -> egui::TextEdit<'_> {
    egui::TextEdit::multiline(text)
        .margin(FIELD_MARGIN)
        .font(theme::medium(theme::SIZE_LABEL))
}

// -- dropdowns -----------------------------------------------------------
//
// One dropdown for every pick-one setting in the window. The menu opens
// below its trigger (above when there is more room there), stays inside
// the window, scrolls inside itself and keeps the highlighted row in view.
// Moving the highlight with the pointer or keys never writes a value; only
// a click, Enter or Space commits. Escape, Tab and a press outside close it
// without committing, and a press outside is swallowed so it cannot reach
// the page behind.

/// Smallest menu width, for narrow triggers.
pub const MENU_MIN_WIDTH: f32 = 156.0;
/// Inner padding around the rows.
pub const MENU_PADDING: f32 = 5.0;
/// Height of one menu row.
pub const MENU_ROW: f32 = 36.0;
/// Space between trigger and menu.
pub const MENU_GAP: f32 = 6.0;
/// Tallest the menu grows before it scrolls.
pub const MENU_MAX_HEIGHT: f32 = 298.0;
/// The menu keeps this far from every edge of the window.
pub const MENU_INSET: f32 = 12.0;
/// Typed letters within this long of each other build one prefix.
pub const TYPE_PREFIX_SECS: f64 = 0.65;
/// Rounding of the menu, matching fields and cards.
const MENU_RADIUS: f32 = crate::design::CONTROL;

/// Where a menu with `content_height` of rows goes for a trigger at
/// `trigger`, inside `bounds`. Prefers below and flips above only when
/// above has more room; never leaves `bounds`. Returns the menu rectangle
/// and whether it opened above.
pub fn place_menu(trigger: Rect, bounds: Rect, width: f32, content_height: f32) -> (Rect, bool) {
    let want = content_height.min(MENU_MAX_HEIGHT);
    let below = bounds.bottom() - trigger.bottom() - MENU_GAP;
    let above_room = trigger.top() - MENU_GAP - bounds.top();
    let above = want > below && above_room > below;
    let room = if above { above_room } else { below };
    let height = want
        .min(room.max(MENU_ROW + 2.0 * MENU_PADDING))
        .min(bounds.height());
    let width = width.min(bounds.width());
    let x = trigger
        .left()
        .clamp(bounds.left(), (bounds.right() - width).max(bounds.left()));
    let y = if above {
        trigger.top() - MENU_GAP - height
    } else {
        trigger.bottom() + MENU_GAP
    };
    let y = y.clamp(bounds.top(), (bounds.bottom() - height).max(bounds.top()));
    (
        Rect::from_min_size(egui::pos2(x, y), Vec2::new(width, height)),
        above,
    )
}

/// The keyboard half of a menu: which row is highlighted and what has been
/// typed. Kept apart from painting so it can be tested on its own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MenuNav {
    pub highlight: Option<usize>,
    prefix: String,
    prefix_at: f64,
}

impl MenuNav {
    /// Move the highlight for an arrow, Home or End key among `rows` rows.
    /// Returns whether the key was one of those.
    pub fn key(&mut self, key: egui::Key, rows: usize) -> bool {
        if rows == 0 {
            return false;
        }
        let last = rows - 1;
        let next = match (key, self.highlight) {
            (egui::Key::ArrowDown, None) => 0,
            (egui::Key::ArrowDown, Some(i)) => (i + 1).min(last),
            (egui::Key::ArrowUp, None) => last,
            (egui::Key::ArrowUp, Some(i)) => i.saturating_sub(1),
            (egui::Key::Home, _) => 0,
            (egui::Key::End, _) => last,
            _ => return false,
        };
        self.highlight = Some(next);
        true
    }

    /// Add typed text to the prefix (restarting it after a pause) and
    /// highlight the first row whose label starts with it.
    pub fn typed(&mut self, text: &str, now: f64, labels: &[String]) {
        if now - self.prefix_at > TYPE_PREFIX_SECS {
            self.prefix.clear();
        }
        self.prefix_at = now;
        self.prefix.push_str(&text.to_lowercase());
        if let Some(i) = labels
            .iter()
            .position(|l| l.to_lowercase().starts_with(&self.prefix))
        {
            self.highlight = Some(i);
        }
    }

    /// Whether a typed prefix is still live, so Space belongs to it.
    pub fn typing(&self, now: f64) -> bool {
        !self.prefix.is_empty() && now - self.prefix_at <= TYPE_PREFIX_SECS
    }
}

/// The one open (or closing) menu in the window.
#[derive(Clone, Default)]
struct MenuState {
    /// Trigger of the open menu.
    open: Option<egui::Id>,
    /// Trigger of a menu fading out after it closed.
    closing: Option<egui::Id>,
    nav: MenuNav,
    /// Row labels seen last frame, for type-to-find.
    labels: Vec<String>,
    /// Rows registered so far this frame.
    count: usize,
    /// Row to commit this frame (Enter or Space).
    commit: Option<usize>,
    /// Scroll the highlighted row into view this frame.
    reveal: bool,
    /// Height of the rows last frame, for placement.
    content_height: f32,
    /// Whether rows may take input (false while fading out).
    live: bool,
}

fn menu_state_id() -> egui::Id {
    egui::Id::new("venu_dropdown_menu")
}

fn menu_state(ctx: &egui::Context) -> MenuState {
    ctx.data(|d| d.get_temp::<MenuState>(menu_state_id()))
        .unwrap_or_default()
}

fn set_menu_state(ctx: &egui::Context, state: MenuState) {
    ctx.data_mut(|d| d.insert_temp(menu_state_id(), state));
}

/// Whether any dropdown menu is open, so other surfaces can step aside.
pub fn menu_open(ctx: &egui::Context) -> bool {
    menu_state(ctx).open.is_some()
}

/// The highlighted row of the open menu.
#[cfg(test)]
pub fn menu_highlight(ctx: &egui::Context) -> Option<usize> {
    menu_state(ctx).open.and(menu_state(ctx).nav.highlight)
}

/// Close whatever dropdown is open, without committing.
pub fn close_menu(ctx: &egui::Context) {
    let mut state = menu_state(ctx);
    if let Some(id) = state.open.take() {
        state.closing = Some(id);
        set_menu_state(ctx, state);
    }
}

/// A dropdown trigger and its menu. Built like egui's `ComboBox`, with the
/// builder methods the window uses; rows inside are added with [`pick`].
pub struct Dropdown {
    scene: bool,
    id: egui::Id,
    text: WidgetText,
    width: Option<f32>,
}

/// A dropdown keyed by `id`.
pub fn combo(id: impl std::hash::Hash) -> Dropdown {
    Dropdown {
        scene: false,
        id: egui::Id::new(("venu_dropdown", id)),
        text: WidgetText::default(),
        width: None,
    }
}

impl Dropdown {
    pub(super) fn scene(mut self) -> Self {
        self.scene = true;
        self
    }
    pub fn selected_text(mut self, text: impl Into<WidgetText>) -> Self {
        self.text = text.into();
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Draw the trigger, and the menu when open. Returns the trigger.
    pub fn show_ui(
        self,
        ui: &mut egui::Ui,
        add_contents: impl FnOnce(&mut egui::Ui),
    ) -> egui::Response {
        let ctx = ui.ctx().clone();
        let id = ui.make_persistent_id(self.id);
        let width = self.width.unwrap_or(ui.spacing().combo_width);
        let mut state = menu_state(&ctx);
        let is_open = state.open == Some(id);

        // Keys for the open menu, taken before the trigger can read Enter or
        // Space as a click on itself.
        let now = ctx.input(|i| i.time);
        let mut close_and_focus = false;
        if is_open {
            let rows = state.labels.len();
            let (keys, text) = ctx.input(|i| {
                let keys: Vec<egui::Key> = i
                    .events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::Key {
                            key,
                            pressed: true,
                            modifiers,
                            ..
                        } if !modifiers.ctrl && !modifiers.alt => Some(*key),
                        _ => None,
                    })
                    .collect();
                let text: String = i
                    .events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::Text(t) => Some(t.as_str()),
                        _ => None,
                    })
                    .collect();
                (keys, text)
            });
            for key in keys {
                match key {
                    egui::Key::Escape => close_and_focus = true,
                    egui::Key::Tab => {
                        // Close and let Tab move focus on as usual.
                        state.open = None;
                        state.closing = Some(id);
                    }
                    egui::Key::Enter => {
                        state.commit = state.nav.highlight;
                        close_and_focus = true;
                    }
                    egui::Key::Space if !state.nav.typing(now) => {
                        state.commit = state.nav.highlight;
                        close_and_focus = true;
                    }
                    k => {
                        if state.nav.key(k, rows) {
                            state.reveal = true;
                        }
                    }
                }
            }
            let typed: String = text.chars().filter(|c| !c.is_control()).collect();
            let typed = if state.nav.typing(now) {
                typed
            } else {
                typed.trim_start().to_owned()
            };
            if !typed.is_empty() {
                state.nav.typed(&typed, now, &state.labels);
                state.reveal = true;
            }
            ctx.input_mut(|i| {
                for key in [
                    egui::Key::Escape,
                    egui::Key::Enter,
                    egui::Key::Space,
                    egui::Key::ArrowDown,
                    egui::Key::ArrowUp,
                    egui::Key::Home,
                    egui::Key::End,
                ] {
                    i.consume_key(egui::Modifiers::NONE, key);
                }
                i.events.retain(|e| !matches!(e, egui::Event::Text(_)));
            });
        }

        let (rect, trigger) =
            ui.allocate_exact_size(Vec2::new(width, CONTROL_HEIGHT), Sense::click());

        // Opening: a click, or Enter, Space or Down while the trigger has focus.
        let key_open = trigger.has_focus()
            && !is_open
            && ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
                    || i.consume_key(egui::Modifiers::NONE, egui::Key::Space)
                    || i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)
            });
        if !is_open && (trigger.clicked() || key_open) {
            state = MenuState {
                open: Some(id),
                content_height: MENU_ROW * 6.0,
                ..Default::default()
            };
            trigger.request_focus();
            super::motion::reset(&ctx, id.with("menu"), 0.0);
        }
        let is_open = state.open == Some(id);

        // A menu whose trigger scrolled out of view closes.
        if is_open && !ui.clip_rect().contains_rect(rect.shrink(1.0)) {
            state.open = None;
            state.closing = Some(id);
        }
        let is_open = state.open == Some(id);

        paint_trigger(ui, &ctx, rect, &trigger, &self, is_open);

        if !is_open && state.closing != Some(id) {
            return trigger;
        }

        let bounds = ctx.screen_rect().shrink(MENU_INSET);
        let menu_width = rect.width().max(MENU_MIN_WIDTH);
        let content = state.content_height + 2.0 * MENU_PADDING;
        let (menu_rect, above) = place_menu(rect, bounds, menu_width, content);

        let t = super::motion::animate(
            &ctx,
            id.with("menu"),
            if is_open { 1.0 } else { 0.0 },
            if is_open {
                super::motion::OPEN_SECS
            } else {
                super::motion::CLOSE_SECS
            },
            super::motion::FEEDBACK,
            true,
        );
        if !is_open && t <= 0.001 {
            state.closing = None;
            set_menu_state(&ctx, state);
            return trigger;
        }

        // A press anywhere outside the menu closes it and goes no further.
        if is_open {
            let blocker = egui::Area::new(id.with("menu_blocker"))
                .order(egui::Order::Foreground)
                .fixed_pos(ctx.screen_rect().min)
                .show(&ctx, |ui| {
                    ui.allocate_response(ctx.screen_rect().size(), Sense::click())
                });
            if blocker.inner.clicked() || blocker.inner.secondary_clicked() {
                state.open = None;
                state.closing = Some(id);
            }
        }
        let live = state.open == Some(id);

        // Rows read and write the shared state while they draw.
        state.count = 0;
        state.live = live;
        state.labels.clear();
        set_menu_state(&ctx, state);

        let area = egui::Area::new(id.with("menu_area"))
            .order(egui::Order::Tooltip)
            .fixed_pos(menu_rect.min)
            .interactable(live)
            .show(&ctx, |ui| {
                ui.set_opacity(t);
                egui::Frame::none()
                    .fill(theme::popup())
                    .stroke(Stroke::new(1.0, theme::outline()))
                    .rounding(Rounding::same(MENU_RADIUS))
                    .inner_margin(Margin::same(MENU_PADDING))
                    .show(ui, |ui| {
                        let inner = Vec2::new(
                            menu_rect.width() - 2.0 * MENU_PADDING,
                            menu_rect.height() - 2.0 * MENU_PADDING,
                        );
                        ui.set_width(inner.x);
                        egui::ScrollArea::vertical()
                            .max_height(inner.y)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                add_contents(ui);
                            })
                    })
                    .inner
            });

        // Open from the trigger's edge: 97% and transparent to full size.
        let scale = 0.97 + 0.03 * t;
        let origin = if above {
            egui::pos2(menu_rect.center().x, menu_rect.bottom())
        } else {
            egui::pos2(menu_rect.center().x, menu_rect.top())
        };
        let travel = super::motion::policy(&ctx).secs(1.0, true) > 0.0;
        let transform = if travel {
            egui::emath::TSTransform::new(origin.to_vec2() * (1.0 - scale), scale)
        } else {
            egui::emath::TSTransform::IDENTITY
        };
        ctx.set_transform_layer(area.response.layer_id, transform);

        let mut state = menu_state(&ctx);
        state.content_height = area.inner.content_size.y;
        state.reveal = false;
        if state.commit.take().is_some() || close_and_focus {
            if state.open == Some(id) {
                state.open = None;
                state.closing = Some(id);
            }
            close_and_focus = true;
        }
        set_menu_state(&ctx, state);
        if close_and_focus {
            trigger.request_focus();
        }
        trigger
    }
}

fn paint_trigger(
    ui: &egui::Ui,
    ctx: &egui::Context,
    rect: Rect,
    response: &egui::Response,
    dropdown: &Dropdown,
    open: bool,
) {
    let id = ui.make_persistent_id(dropdown.id);
    let text = &dropdown.text;
    if !ui.is_rect_visible(rect) {
        return;
    }
    let v = &ui.visuals().widgets;
    let (fill, stroke) = if dropdown.scene {
        (
            Color32::from_rgba_unmultiplied(16, 17, 26, 232),
            Stroke::new(
                1.,
                if open {
                    theme::accent()
                } else {
                    Color32::from_rgb(61, 62, 75)
                },
            ),
        )
    } else if open {
        (v.open.weak_bg_fill, Stroke::new(1.0, theme::accent()))
    } else if response.hovered() {
        (v.hovered.weak_bg_fill, v.hovered.bg_stroke)
    } else {
        (v.inactive.weak_bg_fill, v.inactive.bg_stroke)
    };
    let painter = ui.painter();
    painter.rect(rect, Rounding::same(CONTROL_RADIUS), fill, stroke);
    if response.has_focus() && !open {
        painter.rect_stroke(
            rect.expand(2.0),
            Rounding::same(CONTROL_RADIUS + 2.0),
            Stroke::new(1.5, theme::accent().gamma_multiply(0.8)),
        );
    }
    let chevron_x = rect.right() - 16.0;
    let extra = if dropdown.scene {
        super::paint_icon(
            painter,
            super::Icon::Image,
            rect.left_center() + Vec2::new(17., 0.),
            Color32::WHITE,
        );
        22.
    } else {
        0.
    };
    let galley = text.clone().into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        chevron_x - rect.left() - 20.0 - extra,
        egui::TextStyle::Button,
    );
    let pos = egui::pos2(
        rect.left() + 10.0 + extra,
        rect.center().y - galley.size().y / 2.0,
    );
    painter.galley(
        pos,
        galley,
        if dropdown.scene {
            Color32::WHITE
        } else {
            theme::text_primary()
        },
    );

    // The chevron turns over as the menu opens.
    let turn = super::motion::animate(
        ctx,
        id.with("chevron"),
        if open { 1.0 } else { 0.0 },
        super::motion::OPEN_SECS,
        super::motion::FEEDBACK,
        true,
    );
    let c = egui::pos2(chevron_x, rect.center().y);
    let (w, h) = (4.0, 2.2);
    let flip = 1.0 - 2.0 * turn;
    let stroke = Stroke::new(1.5, theme::text_secondary());
    let points = [
        c + Vec2::new(-w, -h * flip),
        c + Vec2::new(0.0, h * flip),
        c + Vec2::new(w, -h * flip),
    ];
    painter.line_segment([points[0], points[1]], stroke);
    painter.line_segment([points[1], points[2]], stroke);
}

/// A pick-one setting as a dropdown. Each option is a value and its name; a
/// current value missing from the list shows as "Custom". Returns the value
/// picked this frame, if it is a different one.
pub fn choice<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash,
    current: T,
    options: &[(T, &str)],
) -> Option<T> {
    let shown = options
        .iter()
        .find(|(value, _)| *value == current)
        .map_or("Custom", |(_, label)| *label);
    let mut picked = None;
    combo(id)
        .selected_text(RichText::new(shown).font(theme::medium(theme::SIZE_LABEL)))
        .width(DROPDOWN_WIDTH)
        .show_ui(ui, |ui| {
            let mut value = current;
            for (option, label) in options {
                if pick(ui, &mut value, *option, *label).changed() {
                    picked = Some(*option);
                }
            }
        });
    picked
}

/// Wide enough for the longest option name in the window.
pub const DROPDOWN_WIDTH: f32 = 220.0;

/// One row inside a dropdown, drawn the same way in every dropdown: the
/// picked one in accent text with a tick at its right, the highlighted one
/// on the accent wash. Sets `value` to `option` when clicked or committed
/// with Enter or Space, like egui's `selectable_value`; highlighting alone
/// never writes.
pub fn pick<T: PartialEq>(
    ui: &mut egui::Ui,
    value: &mut T,
    option: T,
    label: impl Into<String>,
) -> egui::Response {
    let label = label.into();
    let ctx = ui.ctx().clone();
    let mut state = menu_state(&ctx);
    let index = state.count;
    state.count += 1;
    state.labels.push(label.clone());

    let on = *value == option;
    if on && state.nav.highlight.is_none() && state.live {
        state.nav.highlight = Some(index);
        state.reveal = true;
    }
    let width = ui.available_width();
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(width, MENU_ROW), Sense::click());
    let pointer_moved = ctx.input(|i| i.pointer.delta() != Vec2::ZERO);
    if state.live && response.hovered() && pointer_moved {
        state.nav.highlight = Some(index);
    }
    let lit = state.nav.highlight == Some(index);
    if lit && state.reveal {
        response.scroll_to_me(None);
    }
    let committed = state.live && state.commit == Some(index);
    let clicked = state.live && response.clicked();
    if clicked {
        if let Some(id) = state.open.take() {
            state.closing = Some(id);
        }
    }
    set_menu_state(&ctx, state);

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if lit {
            painter.rect_filled(rect, Rounding::same(6.0), theme::accent_wash());
        }
        let color = if on {
            theme::accent()
        } else {
            theme::text_primary()
        };
        let galley = WidgetText::from(
            RichText::new(label)
                .font(theme::medium(theme::SIZE_LABEL))
                .color(color),
        )
        .into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            rect.width() - 40.0,
            egui::TextStyle::Button,
        );
        painter.galley(
            egui::pos2(rect.left() + 10.0, rect.center().y - galley.size().y / 2.0),
            galley,
            color,
        );
        if on {
            let c = egui::pos2(rect.right() - 14.0, rect.center().y);
            let stroke = Stroke::new(1.6, theme::accent());
            painter.line_segment([c + Vec2::new(-4.0, 0.0), c + Vec2::new(-1.3, 2.8)], stroke);
            painter.line_segment([c + Vec2::new(-1.3, 2.8), c + Vec2::new(4.0, -3.0)], stroke);
        }
    }

    if committed && !clicked {
        response.fake_primary_click = true;
    }
    if (clicked || committed) && !on {
        *value = option;
        response.mark_changed();
    }
    if !clicked && !committed {
        // A click on a fading menu, or a keyboard-free frame, is not a pick.
        response.fake_primary_click = false;
        if response.clicked() {
            response.clicked = false;
        }
    }
    response
}

// -- slider --------------------------------------------------------------

type Formatter<'a> = Box<dyn 'a + Fn(f64, RangeInclusive<usize>) -> String>;
type Parser<'a> = Box<dyn 'a + Fn(&str) -> Option<f64>>;

/// A slider: a thin rail that fills with the accent up to a round white knob,
/// and an editable value box after it. Built like egui's `Slider`, with the
/// builder methods the window uses.
pub struct Slider<'a, Num: Numeric> {
    value: &'a mut Num,
    range: RangeInclusive<Num>,
    suffix: String,
    step: f64,
    decimals: Option<usize>,
    logarithmic: bool,
    formatter: Option<Formatter<'a>>,
    parser: Option<Parser<'a>>,
}

impl<'a, Num: Numeric> Slider<'a, Num> {
    pub fn new(value: &'a mut Num, range: RangeInclusive<Num>) -> Self {
        Slider {
            value,
            range,
            suffix: String::new(),
            step: 0.0,
            decimals: None,
            logarithmic: false,
            formatter: None,
            parser: None,
        }
    }
    pub fn suffix(mut self, suffix: impl ToString) -> Self {
        self.suffix = suffix.to_string();
        self
    }
    pub fn step_by(mut self, step: f64) -> Self {
        self.step = step;
        self
    }
    pub fn fixed_decimals(mut self, decimals: usize) -> Self {
        self.decimals = Some(decimals);
        self
    }
    pub fn logarithmic(mut self, logarithmic: bool) -> Self {
        self.logarithmic = logarithmic;
        self
    }
    pub fn custom_formatter(
        mut self,
        formatter: impl 'a + Fn(f64, RangeInclusive<usize>) -> String,
    ) -> Self {
        self.formatter = Some(Box::new(formatter));
        self
    }
    pub fn custom_parser(mut self, parser: impl 'a + Fn(&str) -> Option<f64>) -> Self {
        self.parser = Some(Box::new(parser));
        self
    }

    fn log_scale(&self, min: f64) -> bool {
        self.logarithmic && min > 0.0
    }

    fn normalize(&self, v: f64, min: f64, max: f64) -> f32 {
        if max <= min {
            return 0.0;
        }
        let t = if self.log_scale(min) {
            (v.max(min).ln() - min.ln()) / (max.ln() - min.ln())
        } else {
            (v - min) / (max - min)
        };
        t.clamp(0.0, 1.0) as f32
    }

    fn denormalize(&self, t: f32, min: f64, max: f64) -> f64 {
        let t = t.clamp(0.0, 1.0) as f64;
        if self.log_scale(min) {
            (min.ln() + t * (max.ln() - min.ln())).exp()
        } else {
            min + t * (max - min)
        }
    }

    fn settle(&self, v: f64, min: f64, max: f64) -> f64 {
        let mut v = v;
        if self.step > 0.0 {
            v = (v / self.step).round() * self.step;
        }
        if Num::INTEGRAL {
            v = v.round();
        }
        v.clamp(min, max)
    }
}

impl<Num: Numeric> egui::Widget for Slider<'_, Num> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let min = self.range.start().to_f64();
        let max = self.range.end().to_f64();
        let before = self.value.to_f64();
        let mut v = before;

        let inner = ui.horizontal(|ui| {
            let width = ui.spacing().slider_width.max(60.0);
            let (rect, track) =
                ui.allocate_exact_size(Vec2::new(width, 22.0), Sense::click_and_drag());
            let knob = crate::design::slider::KNOB;
            let span = rect.x_range().shrink(knob);

            if let Some(p) = track.interact_pointer_pos() {
                let t = (p.x - span.min) / span.span().max(1.0);
                v = self.settle(self.denormalize(t, min, max), min, max);
            }
            if track.has_focus() {
                let nudge = if self.step > 0.0 {
                    self.step
                } else if Num::INTEGRAL {
                    1.0
                } else {
                    (max - min) / 100.0
                };
                let (left, right) = ui.input(|i| {
                    (
                        i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::ArrowDown),
                        i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::ArrowUp),
                    )
                });
                if left {
                    v = self.settle(v - nudge, min, max);
                }
                if right {
                    v = self.settle(v + nudge, min, max);
                }
            }

            if ui.is_rect_visible(rect) {
                let ctx = ui.ctx();
                let enabled = ui.is_enabled();
                let hot = ctx.animate_bool_with_time(
                    track.id.with("hot"),
                    enabled && (track.hovered() || track.dragged()),
                    0.12,
                );
                let x = egui::lerp(span, self.normalize(v, min, max));
                let y = rect.center().y;
                let rail = Rect::from_min_max(
                    egui::pos2(rect.left(), y - 2.0),
                    egui::pos2(rect.right(), y + 2.0),
                );
                let painter = ui.painter();
                painter.rect_filled(rail, Rounding::same(2.0), theme::rail());
                painter.rect_filled(
                    Rect::from_min_max(rail.min, egui::pos2(x, rail.max.y)),
                    Rounding::same(2.0),
                    theme::accent(),
                );
                let center = egui::pos2(x, y);
                // A soft shadow lifts the knob off the rail.
                painter.circle_filled(
                    center + Vec2::new(0.0, 1.0),
                    knob + 1.5,
                    Color32::from_black_alpha(70),
                );
                painter.circle_filled(center, knob + hot * 1.0, Color32::WHITE);
                if track.has_focus() {
                    painter.circle_stroke(
                        center,
                        knob + 4.0,
                        Stroke::new(2.0, theme::accent().gamma_multiply(0.5)),
                    );
                }
            }
            let track = track.on_hover_cursor(egui::CursorIcon::PointingHand);

            // The value box: type a value, or drag it.
            let speed = if self.log_scale(min) {
                (v.abs() * 0.01).max(0.01)
            } else {
                (max - min) / width as f64
            };
            let mut drag = egui::DragValue::new(&mut v)
                .range(min..=max)
                .speed(speed)
                .suffix(self.suffix.as_str());
            if let Some(d) = self.decimals {
                drag = drag.fixed_decimals(d);
            } else if Num::INTEGRAL {
                drag = drag.max_decimals(0);
            }
            if let Some(f) = &self.formatter {
                drag = drag.custom_formatter(f);
            }
            if let Some(p) = &self.parser {
                drag = drag.custom_parser(|s| p(s));
            }
            // Kept to the control height, so it stays centred on the track.
            let size = Vec2::new(ui.spacing().interact_size.x, CONTROL_HEIGHT);
            let boxed = ui
                .scope(|ui| {
                    ui.spacing_mut().button_padding.y = 4.0;
                    ui.add_sized(size, drag)
                })
                .inner;
            track | boxed
        });

        let mut response = inner.inner;
        if v != before {
            let v = self.settle(v, min, max);
            *self.value = Num::from_f64(v);
            response.mark_changed();
            let t = self.normalize(v, min, max);
            super::sound::offer(ui.ctx(), super::sound::Cue::Slider(t));
        } else {
            response.changed = false;
        }
        response
    }
}

// -- tabs ----------------------------------------------------------------

/// Room either side of a tab's label inside its hover pill.
const TAB_PILL_PAD_X: f32 = 10.0;

/// A row of text tabs over a hairline, with an accent underline that glides
/// to the picked tab. Returns the index clicked this frame, if it is a
/// different one.
pub fn tabs(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash,
    labels: &[&str],
    picked: usize,
) -> Option<usize> {
    tabs_with_badge(ui, id, labels, picked, None)
}

pub(super) fn tabs_with_badge(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash,
    labels: &[&str],
    picked: usize,
    badge: Option<usize>,
) -> Option<usize> {
    let id = egui::Id::new(id);
    let font = theme::medium(theme::SIZE_LABEL);
    let mut clicked = None;
    let mut cells: Vec<Rect> = Vec::with_capacity(labels.len());

    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 28.0;
        for (index, label) in labels.iter().enumerate() {
            let width = ui
                .painter()
                .layout_no_wrap((*label).to_owned(), font.clone(), theme::text_primary())
                .size()
                .x;
            let extra = if badge == Some(index) { 40. } else { 0. };
            let width = width + extra;
            let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 46.0), Sense::click());
            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
            let ctx = ui.ctx();
            let lit = ctx.animate_bool_with_time(id.with(("lit", index)), index == picked, 0.14);
            let hover =
                ctx.animate_bool_with_time(id.with(("hover", index)), response.hovered(), 0.1);
            // A faint pill under the pointer, with room either side of the
            // label. It reaches into the gap between tabs but leaves 8 px
            // of it, so neighbouring pills never touch.
            if hover > 0.0 {
                ui.painter().rect_filled(
                    Rect::from_center_size(
                        rect.center() - Vec2::new(0.0, 2.0),
                        Vec2::new(width + 2.0 * TAB_PILL_PAD_X, 28.0),
                    ),
                    Rounding::same(6.0),
                    theme::surface().gamma_multiply(hover * (1.0 - lit)),
                );
            }
            let tone = lerp(
                theme::text_tertiary(),
                theme::text_primary(),
                lit.max(hover * 0.7),
            );
            ui.painter().text(
                rect.center() - Vec2::new(extra * 0.5, 2.0),
                Align2::CENTER_CENTER,
                *label,
                font.clone(),
                tone,
            );
            if response.clicked() && index != picked {
                clicked = Some(index);
            }
            if badge == Some(index) {
                super::SettingsApp::new_badge(
                    ui.painter(),
                    rect.right_center() - Vec2::new(9., 4.),
                );
            }
            cells.push(rect);
        }
    });

    let base = row.response.rect.bottom();
    ui.painter().hline(
        Rangef::new(row.response.rect.left(), ui.max_rect().right()),
        base - 0.5,
        Stroke::new(1.0, theme::divider()),
    );
    if let Some(target) = cells.get(clicked.unwrap_or(picked)) {
        let ctx = ui.ctx();
        let inset = 0.0;
        use super::motion;
        let glide = |key: &str, to: f32| {
            motion::animate(
                ctx,
                id.with(key),
                to,
                motion::TABS_SECS,
                motion::GLIDE,
                true,
            )
        };
        let left = glide("bar_left", target.left() + inset);
        let width = glide("bar_width", target.width() - 2.0 * inset);
        ui.painter().rect_filled(
            Rect::from_min_max(egui::pos2(left, base - 2.0), egui::pos2(left + width, base)),
            Rounding::same(1.0),
            theme::accent(),
        );
    }
    ui.add_space(4.0);
    clicked
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    super::lerp_color(a, b, t)
}
