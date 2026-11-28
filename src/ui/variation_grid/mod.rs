//! The nine-variation preview grid.
//!
//! The grid owns tile images and selection so a tile result updates the grid entity without rebuilding the shell.
//! Rendered previews scale with contain fit, incomplete tiles show a shimmer placeholder, and a failed tile keeps the rest usable.

use std::array;
use std::fmt;
use std::mem;
use std::sync::Arc;

use gpui_kit::component::button::Button;
use gpui_kit::component::label::Label;
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, ClickEvent, Context, ElementId, EventEmitter, FocusHandle, KeyDownEvent, ObjectFit,
    Render, RenderImage, Window, div, img, px,
};

use crate::algorithms::hash;
use crate::app::app_state::VARIATION_COUNT;
use crate::ui::theme::{
    ACCENT, BORDER, DANGER, PANEL_BACKGROUND, PREVIEW_BACKGROUND, SPACING_LG, SPACING_SM,
    TEXT_MUTED, TEXT_PRIMARY,
};

/// Events emitted by the variation grid.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VariationGridEvent {
    /// The user selected a tile.
    Selected(usize),
    /// The grid received the reroll shortcut.
    RerollRequested,
    /// The grid received the export shortcut.
    ExportRequested,
}

/// The rendered state of one tile.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TileState {
    /// The tile has not rendered yet.
    Placeholder,
    /// A preview generation is rendering this tile.
    Loading,
    /// The tile holds a current preview.
    Ready,
    /// The tile failed with a short message.
    Failed(String),
}

/// The testable grid model without GPUI image handles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GridModel {
    base_seed: u64,
    selected: Option<usize>,
    tiles: [TileState; VARIATION_COUNT],
}

impl GridModel {
    /// Creates a grid with placeholders for every tile.
    #[must_use]
    pub fn new(base_seed: u64) -> Self {
        Self {
            base_seed,
            selected: None,
            tiles: array::from_fn(|_| TileState::Placeholder),
        }
    }

    /// Returns the editable base seed.
    #[must_use]
    pub const fn base_seed(&self) -> u64 {
        self.base_seed
    }

    /// Replaces the base seed and resets every tile to a placeholder.
    pub fn set_base_seed(&mut self, base_seed: u64) {
        self.base_seed = base_seed;
        self.tiles = array::from_fn(|_| TileState::Placeholder);
    }

    /// Marks every tile as loading for a new preview generation.
    pub fn begin_generation(&mut self) {
        self.tiles = array::from_fn(|_| TileState::Loading);
    }

    /// Marks one tile ready.
    ///
    /// Returns `false` for an index outside the grid.
    pub fn complete(&mut self, tile_index: usize) -> bool {
        let Some(tile) = self.tiles.get_mut(tile_index) else {
            return false;
        };
        *tile = TileState::Ready;
        true
    }

    /// Marks one tile failed with a short message.
    ///
    /// Returns `false` for an index outside the grid.
    pub fn fail(&mut self, tile_index: usize, message: impl Into<String>) -> bool {
        let Some(tile) = self.tiles.get_mut(tile_index) else {
            return false;
        };
        *tile = TileState::Failed(message.into());
        true
    }

    /// Selects one tile.
    ///
    /// Returns `false` for an index outside the grid.
    pub fn select(&mut self, tile_index: usize) -> bool {
        if tile_index >= VARIATION_COUNT {
            return false;
        }

        self.selected = Some(tile_index);
        true
    }

    /// Clears the selection.
    pub const fn clear_selection(&mut self) {
        self.selected = None;
    }

    /// Returns the selected tile.
    #[must_use]
    pub const fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// Returns one tile's rendered state.
    #[must_use]
    pub fn tile_state(&self, tile_index: usize) -> Option<&TileState> {
        self.tiles.get(tile_index)
    }

    /// Returns the derived seed for one tile.
    #[must_use]
    pub fn derived_seed(&self, tile_index: usize) -> Option<u64> {
        let index = u32::try_from(tile_index).ok()?;
        if usize::try_from(index).ok()? >= VARIATION_COUNT {
            return None;
        }

        Some(hash::variation_seed(self.base_seed, index))
    }

    /// Returns the one-based tile caption with its derived seed.
    #[must_use]
    pub fn caption(&self, tile_index: usize) -> Option<String> {
        let number = tile_index.checked_add(1)?;
        let seed = self.derived_seed(tile_index)?;

        Some(format!("Tile {number} - seed {seed}"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MoveDirection {
    /// Toward the next tile.
    Forward,
    /// Toward the previous tile.
    Backward,
}

/// The focusable nine-tile variation grid.
pub struct VariationGrid {
    model: GridModel,
    images: [Option<Arc<RenderImage>>; VARIATION_COUNT],
    focus_handle: FocusHandle,
}

impl EventEmitter<VariationGridEvent> for VariationGrid {}

impl fmt::Debug for VariationGrid {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("VariationGrid")
            .field("base_seed", &self.model.base_seed())
            .field("selected", &self.model.selected())
            .finish_non_exhaustive()
    }
}

impl VariationGrid {
    /// Creates a grid for the given base seed.
    pub fn new(base_seed: u64, cx: &mut Context<'_, Self>) -> Self {
        Self {
            model: GridModel::new(base_seed),
            images: array::from_fn(|_| None),
            focus_handle: cx.focus_handle(),
        }
    }

    /// Returns the grid model.
    #[must_use]
    pub const fn model(&self) -> &GridModel {
        &self.model
    }

    /// Returns the current base seed.
    #[must_use]
    pub const fn base_seed(&self) -> u64 {
        self.model.base_seed()
    }

    /// Returns the selected tile.
    #[must_use]
    pub const fn selected(&self) -> Option<usize> {
        self.model.selected()
    }

    /// Replaces the base seed and clears every image.
    pub fn set_base_seed(&mut self, base_seed: u64, cx: &mut Context<'_, Self>) {
        self.model.set_base_seed(base_seed);
        self.images = array::from_fn(|_| None);
        cx.notify();
    }

    /// Starts a new generation and shows shimmer placeholders instead of stale images.
    pub fn begin_generation(&mut self, cx: &mut Context<'_, Self>) {
        self.model.begin_generation();
        self.images = array::from_fn(|_| None);
        cx.notify();
    }

    /// Shows one completed tile image.
    ///
    /// Returns `false` for an index outside the grid.
    pub fn set_tile_image(
        &mut self,
        tile_index: usize,
        image: Arc<RenderImage>,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        if !self.model.complete(tile_index) {
            return false;
        }

        let Some(slot) = self.images.get_mut(tile_index) else {
            return false;
        };
        *slot = Some(image);
        cx.notify();
        true
    }

    /// Marks one tile failed and drops any stale image.
    ///
    /// Returns `false` for an index outside the grid.
    pub fn set_tile_error(
        &mut self,
        tile_index: usize,
        message: impl Into<String>,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        if !self.model.fail(tile_index, message) {
            return false;
        }

        if let Some(slot) = self.images.get_mut(tile_index) {
            *slot = None;
        }
        cx.notify();
        true
    }

    /// Selects one tile and emits a selection event.
    pub fn select(&mut self, tile_index: usize, cx: &mut Context<'_, Self>) -> bool {
        if !self.model.select(tile_index) {
            return false;
        }

        cx.emit(VariationGridEvent::Selected(tile_index));
        cx.notify();
        true
    }

    /// Selects one tile and requests the single-variation export for it.
    ///
    /// The hover export control uses this path so every export action targets the selected tile.
    pub fn select_and_export(&mut self, tile_index: usize, cx: &mut Context<'_, Self>) -> bool {
        if !self.model.select(tile_index) {
            return false;
        }

        cx.emit(VariationGridEvent::Selected(tile_index));
        cx.emit(VariationGridEvent::ExportRequested);
        cx.notify();
        true
    }

    /// Clears the selection.
    pub fn clear_selection(&mut self, cx: &mut Context<'_, Self>) {
        self.model.clear_selection();
        cx.notify();
    }

    fn move_selection(&mut self, direction: MoveDirection, cx: &mut Context<'_, Self>) -> bool {
        let next = match (self.model.selected(), direction) {
            (None, _) => 0,
            (Some(index), MoveDirection::Forward) => index
                .saturating_add(1)
                .min(VARIATION_COUNT.saturating_sub(1)),
            (Some(index), MoveDirection::Backward) => index.saturating_sub(1),
        };

        self.select(next, cx)
    }

    /// Keeps the grid selection in step with application state without another event.
    pub fn sync_selection(&mut self, selected: Option<usize>, cx: &mut Context<'_, Self>) {
        match selected {
            Some(index) => {
                if self.model.select(index) {
                    cx.notify();
                }
            }
            None => self.clear_selection(cx),
        }
    }

    fn tile(&self, tile_index: usize, context: &Context<'_, Self>) -> AnyElement {
        let selected = self.model.selected() == Some(tile_index);
        let caption = self
            .model
            .caption(tile_index)
            .unwrap_or_else(|| "Tile unavailable".to_owned());
        let image = self.images.get(tile_index).and_then(Option::clone);
        let state = self
            .model
            .tile_state(tile_index)
            .cloned()
            .unwrap_or(TileState::Placeholder);
        let border = if selected { ACCENT } else { BORDER };
        let click = context.listener(move |grid: &mut Self, _: &ClickEvent, window, cx| {
            grid.focus_handle.focus(window, cx);
            grid.select(tile_index, cx);
        });
        let export = context.listener(move |grid: &mut Self, _: &ClickEvent, window, cx| {
            grid.focus_handle.focus(window, cx);
            grid.select_and_export(tile_index, cx);
        });
        let group_name = format!("variation-tile-{tile_index}");
        let hover_group = group_name.clone();
        let tile_number = tile_index.saturating_add(1);

        v_flex()
            .id(("variation-tile", tile_index))
            .aria_label(caption.clone())
            .flex_1()
            .min_w(px(0.0))
            .gap(SPACING_SM)
            .p(SPACING_SM)
            .rounded(px(6.0))
            .bg(PANEL_BACKGROUND)
            .border_2()
            .border_color(border)
            .track_focus(&self.focus_handle)
            .on_click(click)
            .group(group_name)
            .child(
                div()
                    .relative()
                    .h(px(150.0))
                    .w_full()
                    .rounded(px(4.0))
                    .overflow_hidden()
                    .bg(PREVIEW_BACKGROUND)
                    .child(tile_content(image, &state))
                    .child(
                        div()
                            .absolute()
                            .top(px(6.0))
                            .right(px(6.0))
                            .opacity(0.0)
                            .group_hover(hover_group, |style| style.opacity(1.0))
                            .child(
                                Button::new(ElementId::named_usize("tile-export", tile_index))
                                    .label("Export")
                                    .accessibility_label(format!("Export tile {tile_number}"))
                                    .on_click(export),
                            ),
                    ),
            )
            .child(Label::new(caption).text_color(TEXT_MUTED))
            .into_any_element()
    }

    fn header(&self) -> AnyElement {
        let selection = if self.model.selected().is_some() {
            "Enter exports the selected tile"
        } else {
            "Select a tile to export"
        };

        h_flex()
            .w_full()
            .items_center()
            .gap(SPACING_SM)
            .px(SPACING_SM)
            .child(
                Label::new("Variations")
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(TEXT_PRIMARY),
            )
            .child(Label::new("Previews are approximate").text_color(TEXT_MUTED))
            .child(Label::new(selection).text_color(TEXT_MUTED))
            .into_any_element()
    }

    fn columns(&self, context: &Context<'_, Self>) -> AnyElement {
        let mut rows: Vec<AnyElement> = Vec::new();
        let mut row: Vec<AnyElement> = Vec::new();

        for index in 0..VARIATION_COUNT {
            row.push(self.tile(index, context));
            if row.len() == 3 {
                rows.push(
                    h_flex()
                        .w_full()
                        .items_start()
                        .gap(SPACING_SM)
                        .children(mem::take(&mut row))
                        .into_any_element(),
                );
            }
        }
        if !row.is_empty() {
            rows.push(
                h_flex()
                    .w_full()
                    .items_start()
                    .gap(SPACING_SM)
                    .children(row)
                    .into_any_element(),
            );
        }

        v_flex()
            .w_full()
            .gap(SPACING_SM)
            .children(rows)
            .into_any_element()
    }
}

impl Render for VariationGrid {
    fn render(
        &mut self,
        _window: &mut Window,
        context: &mut Context<'_, Self>,
    ) -> impl IntoElement {
        let key_listener = context.listener(|grid: &mut Self, event: &KeyDownEvent, _, cx| {
            match event.keystroke.key.as_str() {
                "left" | "up" => {
                    grid.move_selection(MoveDirection::Backward, cx);
                }
                "right" | "down" => {
                    grid.move_selection(MoveDirection::Forward, cx);
                }
                "r" => cx.emit(VariationGridEvent::RerollRequested),
                "enter" => cx.emit(VariationGridEvent::ExportRequested),
                _ => {}
            }
        });

        v_flex()
            .id("variation-grid")
            .size_full()
            .gap(SPACING_SM)
            .p(SPACING_LG)
            .overflow_y_scroll()
            .track_focus(&self.focus_handle)
            .on_key_down(key_listener)
            .child(self.header())
            .child(self.columns(context))
    }
}

fn tile_content(image: Option<Arc<RenderImage>>, state: &TileState) -> AnyElement {
    match state {
        TileState::Ready => match image {
            Some(image) => img(image)
                .object_fit(ObjectFit::Contain)
                .size_full()
                .into_any_element(),
            None => shimmer(),
        },
        TileState::Placeholder | TileState::Loading => shimmer(),
        TileState::Failed(message) => v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .p(SPACING_SM)
            .child(Label::new(message.clone()).text_color(DANGER))
            .into_any_element(),
    }
}

fn shimmer() -> AnyElement {
    Skeleton::new()
        .size_full()
        .rounded(px(4.0))
        .into_any_element()
}

#[cfg(test)]
mod tests;
