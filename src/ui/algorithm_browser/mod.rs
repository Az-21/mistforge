//! The selectable algorithm list and its description panel.

use std::fmt;

use gpui_kit::component::label::Label;
use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, ClickEvent, Context, EventEmitter, FocusHandle, Render, Window, div, px,
};

use crate::algorithms::algorithm::AlgorithmIdentifier;
use crate::algorithms::registry;
use crate::ui::theme::{
    ACCENT, BORDER, PANEL_BACKGROUND, PREVIEW_BACKGROUND, SPACING_LG, SPACING_MD, SPACING_SM,
    TEXT_MUTED, TEXT_PRIMARY,
};

/// One algorithm entry shown in the browser.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AlgorithmEntry {
    /// Stable identifier.
    pub identifier: AlgorithmIdentifier,
    /// Display name.
    pub name: &'static str,
    /// One-line description.
    pub description: &'static str,
}

/// Returns every registered algorithm in display order.
#[must_use]
pub fn entries() -> Vec<AlgorithmEntry> {
    registry::algorithms()
        .iter()
        .map(|algorithm| AlgorithmEntry {
            identifier: algorithm.identifier(),
            name: algorithm.name(),
            description: algorithm.description(),
        })
        .collect()
}

/// Returns the entry for one identifier.
#[must_use]
pub fn entry(identifier: AlgorithmIdentifier) -> Option<AlgorithmEntry> {
    let algorithm = registry::find(identifier)?;

    Some(AlgorithmEntry {
        identifier: algorithm.identifier(),
        name: algorithm.name(),
        description: algorithm.description(),
    })
}

/// Events emitted by the algorithm browser.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlgorithmBrowserEvent {
    /// The user selected an algorithm.
    Selected(AlgorithmIdentifier),
}

/// The focusable algorithm list with the selected algorithm's description.
pub struct AlgorithmBrowser {
    selected: AlgorithmIdentifier,
    focus_handle: FocusHandle,
}

impl EventEmitter<AlgorithmBrowserEvent> for AlgorithmBrowser {}

impl fmt::Debug for AlgorithmBrowser {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AlgorithmBrowser")
            .field("selected", &self.selected)
            .finish_non_exhaustive()
    }
}

impl AlgorithmBrowser {
    /// Creates a browser with one selected algorithm.
    pub fn new(selected: AlgorithmIdentifier, cx: &mut Context<'_, Self>) -> Self {
        Self {
            selected,
            focus_handle: cx.focus_handle(),
        }
    }

    /// Returns the selected identifier.
    #[must_use]
    pub const fn selected(&self) -> AlgorithmIdentifier {
        self.selected
    }

    /// Replaces the selection without emitting an event.
    pub fn set_selected(&mut self, identifier: AlgorithmIdentifier, cx: &mut Context<'_, Self>) {
        self.selected = identifier;
        cx.notify();
    }

    /// Selects one algorithm and emits a selection event.
    pub fn select(&mut self, identifier: AlgorithmIdentifier, cx: &mut Context<'_, Self>) {
        self.selected = identifier;
        cx.emit(AlgorithmBrowserEvent::Selected(identifier));
        cx.notify();
    }

    fn row(&self, index: usize, entry: AlgorithmEntry, context: &Context<'_, Self>) -> AnyElement {
        let selected = entry.identifier == self.selected;
        let background = if selected {
            PREVIEW_BACKGROUND
        } else {
            PANEL_BACKGROUND
        };
        let click = context.listener(move |browser: &mut Self, _: &ClickEvent, window, cx| {
            browser.focus_handle.focus(window, cx);
            browser.select(entry.identifier, cx);
        });

        div()
            .id(("algorithm-row", index))
            .h(px(28.0))
            .w_full()
            .flex()
            .items_center()
            .px(SPACING_SM)
            .rounded(px(4.0))
            .bg(background)
            .border_1()
            .border_color(if selected { ACCENT } else { BORDER })
            .track_focus(&self.focus_handle)
            .on_click(click)
            .child(Label::new(entry.name).text_color(TEXT_PRIMARY))
            .into_any_element()
    }
}

impl Render for AlgorithmBrowser {
    fn render(
        &mut self,
        _window: &mut Window,
        context: &mut Context<'_, Self>,
    ) -> impl IntoElement {
        let all = entries();
        let description = entry(self.selected)
            .map_or("Select an algorithm to render previews.", |entry| {
                entry.description
            });
        let rows: Vec<AnyElement> = all
            .into_iter()
            .enumerate()
            .map(|(index, entry)| self.row(index, entry, context))
            .collect();

        v_flex()
            .size_full()
            .gap(SPACING_MD)
            .p(SPACING_LG)
            .child(
                Label::new("Algorithms")
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(TEXT_PRIMARY),
            )
            .child(v_flex().w_full().gap(SPACING_SM).children(rows))
            .child(
                v_flex()
                    .w_full()
                    .gap(SPACING_SM)
                    .p(SPACING_SM)
                    .rounded(px(4.0))
                    .border_1()
                    .border_color(BORDER)
                    .child(Label::new("Description").text_color(TEXT_MUTED))
                    .child(Label::new(description).text_color(TEXT_MUTED)),
            )
    }
}

#[cfg(test)]
mod tests;
