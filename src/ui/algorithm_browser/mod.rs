//! The searchable algorithm list and its description panel.
//!
//! The browser filters by name, identifier, and description, and renders the matches through the component list so the panel scales with the registry.
//! Selecting a row emits one event, and the shell owns the preview work that follows.

use std::fmt;

use gpui_kit::component::IndexPath;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::label::Label;
use gpui_kit::component::list::{List, ListDelegate, ListEvent, ListItem, ListState};
use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Entity, EventEmitter, Focusable as _, Render, Subscription, Window, div,
    px,
};

use crate::algorithms::algorithm::AlgorithmIdentifier;
use crate::algorithms::registry;
use crate::ui::theme::{
    BORDER, PANEL_BACKGROUND, SPACING_LG, SPACING_SM, TEXT_MUTED, TEXT_PRIMARY,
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

/// Reports whether one entry contains the query as a case-insensitive substring.
///
/// The query matches the display name, the stable identifier, or the description, and an empty query matches every entry.
#[must_use]
pub fn matches_query(entry: &AlgorithmEntry, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return true;
    }

    entry.name.to_lowercase().contains(&query)
        || entry.identifier.as_str().to_lowercase().contains(&query)
        || entry.description.to_lowercase().contains(&query)
}

/// Returns the entries that match a query in display order.
#[must_use]
pub fn filtered_entries(query: &str) -> Vec<AlgorithmEntry> {
    entries()
        .into_iter()
        .filter(|entry| matches_query(entry, query))
        .collect()
}

fn row_of(entries: &[AlgorithmEntry], identifier: AlgorithmIdentifier) -> Option<usize> {
    entries
        .iter()
        .position(|entry| entry.identifier == identifier)
}

struct AlgorithmListDelegate {
    entries: Vec<AlgorithmEntry>,
    selected: AlgorithmIdentifier,
}

impl AlgorithmListDelegate {
    fn new(entries: Vec<AlgorithmEntry>, selected: AlgorithmIdentifier) -> Self {
        Self { entries, selected }
    }

    fn entry(&self, row: usize) -> Option<AlgorithmEntry> {
        self.entries.get(row).copied()
    }

    fn row_of(&self, identifier: AlgorithmIdentifier) -> Option<usize> {
        row_of(&self.entries, identifier)
    }

    fn set_entries(&mut self, entries: Vec<AlgorithmEntry>, selected: AlgorithmIdentifier) {
        self.entries = entries;
        self.selected = selected;
    }
}

impl ListDelegate for AlgorithmListDelegate {
    type Item = ListItem;

    fn items_count(&self, _section: usize, _cx: &gpui_kit::App) -> usize {
        self.entries.len()
    }

    fn render_item(
        &mut self,
        index: IndexPath,
        _window: &mut Window,
        cx: &mut Context<'_, ListState<Self>>,
    ) -> Option<ListItem> {
        let entry = self.entry(index.row)?;
        let list = cx.entity();

        Some(
            ListItem::new(("algorithm-row", index.row))
                .accessibility_label(entry.name)
                .on_click(move |_event, window, cx| {
                    let handle = list.read(cx).focus_handle(cx);
                    window.focus(&handle, cx);
                })
                .child(Label::new(entry.name).text_color(TEXT_PRIMARY)),
        )
    }

    fn render_empty(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<'_, ListState<Self>>,
    ) -> impl IntoElement {
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .p(SPACING_SM)
            .child(Label::new("No algorithms match").text_color(TEXT_MUTED))
    }

    fn set_selected_index(
        &mut self,
        _index: Option<IndexPath>,
        _window: &mut Window,
        _cx: &mut Context<'_, ListState<Self>>,
    ) {
    }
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
    search: Entity<InputState>,
    list: Entity<ListState<AlgorithmListDelegate>>,
    _subscriptions: Vec<Subscription>,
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
    pub fn new(
        selected: AlgorithmIdentifier,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let search = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Search algorithms")
                .submit_on_enter(true)
        });
        let delegate = AlgorithmListDelegate::new(entries(), selected);
        let list = cx.new(|cx| ListState::new(delegate, window, cx));
        list.update(cx, |list, cx| {
            let row = list.delegate().row_of(selected);
            list.set_selected_index(row.map(IndexPath::new), window, cx);
        });

        let mut subscriptions = Vec::new();
        subscriptions.push(cx.subscribe_in(
            &search,
            window,
            |browser: &mut Self, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) {
                    browser.apply_filter(window, cx);
                }
            },
        ));
        subscriptions.push(
            cx.subscribe(
                &list,
                |browser: &mut Self, _, event: &ListEvent, cx| match event {
                    ListEvent::Select(index) | ListEvent::Confirm(index) => {
                        browser.activate_row(index.row, cx);
                    }
                    ListEvent::Cancel => {}
                },
            ),
        );

        Self {
            selected,
            search,
            list,
            _subscriptions: subscriptions,
        }
    }

    /// Returns the selected identifier.
    #[must_use]
    pub const fn selected(&self) -> AlgorithmIdentifier {
        self.selected
    }

    /// Focuses the search field so typing narrows the list immediately.
    pub fn focus_search(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let handle = self.search.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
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

    fn activate_row(&mut self, row: usize, cx: &mut Context<'_, Self>) {
        let Some(entry) = self.list.read(cx).delegate().entry(row) else {
            return;
        };
        if entry.identifier != self.selected {
            self.select(entry.identifier, cx);
        }
    }

    fn apply_filter(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let query = self.search.read(cx).value();
        let entries = filtered_entries(query.as_ref());
        let selected = self.selected;

        self.list.update(cx, |list, cx| {
            list.delegate_mut().set_entries(entries, selected);
            let row = list.delegate().row_of(selected);
            list.set_selected_index(row.map(IndexPath::new), window, cx);
            list.scroll_to_selected_item(window, cx);
            cx.notify();
        });
        cx.notify();
    }

    fn sync_list_selection(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.list.read(cx).delegate().selected == self.selected {
            return;
        }

        let selected = self.selected;
        self.list.update(cx, |list, cx| {
            list.delegate_mut().selected = selected;
            let row = list.delegate().row_of(selected);
            list.set_selected_index(row.map(IndexPath::new), window, cx);
            list.scroll_to_selected_item(window, cx);
        });
    }
}

impl Render for AlgorithmBrowser {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        self.sync_list_selection(window, context);
        let description = entry(self.selected)
            .map_or("Select an algorithm to render previews.", |entry| {
                entry.description
            });
        let row: AnyElement = div()
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .child(List::new(&self.list).size_full())
            .into_any_element();

        v_flex()
            .id("algorithm-browser")
            .size_full()
            .gap(SPACING_SM)
            .p(SPACING_LG)
            .child(
                Label::new("Algorithms")
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(TEXT_PRIMARY),
            )
            .child(
                Input::new(&self.search)
                    .cleanable(true)
                    .aria_label("Search algorithms"),
            )
            .child(row)
            .child(
                v_flex()
                    .w_full()
                    .flex_none()
                    .gap(SPACING_SM)
                    .p(SPACING_SM)
                    .rounded(px(4.0))
                    .border_1()
                    .border_color(BORDER)
                    .bg(PANEL_BACKGROUND)
                    .child(Label::new("Description").text_color(TEXT_MUTED))
                    .child(Label::new(description).text_color(TEXT_MUTED)),
            )
    }
}

#[cfg(test)]
mod tests;
