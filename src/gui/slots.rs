//! Values one part of the Settings window leaves for another that it does
//! not call: a request for the next frame, or where something was drawn.
//!
//! Each [`Slot`] keeps its key and its type together, so a reader always
//! asks for the type the writer stored. Widget state that only one widget
//! reads stays in egui's memory under that widget's own id.

use std::marker::PhantomData;

use eframe::egui::{self, Rect};

use crate::config::{SettingsView, ShapePreset, SlideKind};

/// One typed value in egui's per-window memory.
pub(super) struct Slot<T> {
    key: &'static str,
    kind: PhantomData<fn() -> T>,
}

impl<T: Clone + Send + Sync + 'static> Slot<T> {
    const fn new(key: &'static str) -> Self {
        Self {
            key,
            kind: PhantomData,
        }
    }

    fn id(&self) -> egui::Id {
        egui::Id::new(self.key)
    }

    pub fn set(&self, ctx: &egui::Context, value: T) {
        ctx.data_mut(|d| d.insert_temp(self.id(), value));
    }

    pub fn get(&self, ctx: &egui::Context) -> Option<T> {
        ctx.data(|d| d.get_temp(self.id()))
    }

    /// Read and clear: for a request that must be acted on once.
    pub fn take(&self, ctx: &egui::Context) -> Option<T> {
        ctx.data_mut(|d| {
            let value = d.get_temp(self.id());
            d.remove::<T>(self.id());
            value
        })
    }
}

/// Switch layout at the start of the next frame, so one frame never mixes
/// two page tables.
pub(super) const SWITCH_VIEW: Slot<SettingsView> = Slot::new("switch_view_request");
/// Open What's new on the next frame.
pub(super) const NEW_SWITCHES: Slot<()> = Slot::new("new_switches");
pub(super) const SWITCHES_IN_VIEW: Slot<bool> = Slot::new("switches_in_view");
pub(super) const NEW_SWIPE: Slot<()> = Slot::new("new_swipe");
pub(super) const SWIPE_IN_VIEW: Slot<bool> = Slot::new("swipe_in_view");
pub(super) const SWIPE_RECORDING: Slot<()> = Slot::new("swipe_recording");
pub(super) const OPEN_NEWS: Slot<()> = Slot::new("whats_new_open");
/// The widget the stage shows, as picked on the Widgets page or the stage.
pub(super) const DECK_PREVIEW: Slot<SlideKind> = Slot::new("deck_preview_kind");
/// The shape tile under the pointer, previewed on the stage. Written each
/// frame the Shape tab is drawn and taken by the stage.
pub(super) const SHAPE_HOVER: Slot<ShapePreset> = Slot::new("shape_hover_preset");
/// The bottom edge of the title bar; the layout-switch wave starts below it.
pub(super) const HEADER_BOTTOM: Slot<f32> = Slot::new("header_bottom");
/// Where the title bar, its parts and the rail's logo were drawn.
pub(super) const TITLE_BAR_RECT: Slot<Rect> = Slot::new("title_bar_rect");
pub(super) const VIEW_SWITCH_RECT: Slot<Rect> = Slot::new("title_view_switch_rect");
pub(super) const BELL_RECT: Slot<Rect> = Slot::new("title_bell_rect");
pub(super) const BRAND_RECT: Slot<Rect> = Slot::new("brand_rect");
/// Where the stage drew the notch preview: its frame and the notch body.
pub(super) const PREVIEW_RECTS: Slot<(Rect, Rect)> = Slot::new("stage_preview_rects");

/// How the page column fit this frame. Only the layout tests read it.
#[derive(Debug, Clone, Copy)]
#[cfg_attr(not(test), allow(dead_code))]
pub(super) struct PageFit {
    /// From the content's right edge to the expanded scroll bar.
    pub bar_gap: f32,
    /// How far the content ran past its column.
    pub overflow: f32,
}
pub(super) const PAGE_FIT: Slot<PageFit> = Slot::new("page_fit");
