//! The three-column application shell with a header and a status bar.
//!
//! The shell reserves the fixed-width side columns for the algorithm browser
//! and export panel, keeps the preview column flexible, and owns the status
//! message region that later milestones fill with preview and export progress.

use gpui_kit::component::label::Label;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{FontWeight, Window, div, px};

use crate::ui::theme::{
    ACCENT, APP_BACKGROUND, BORDER, HEADER_HEIGHT, PANEL_BACKGROUND, PREVIEW_BACKGROUND,
    SIDE_COLUMN_MAX_WIDTH, SIDE_COLUMN_MIN_WIDTH, SIDE_COLUMN_WIDTH, SPACING_LG, SPACING_MD,
    SPACING_SM, STATUS_BAR_HEIGHT, TEXT_MUTED, TEXT_PRIMARY,
};

/// The application shell view.
#[derive(Debug, Default)]
pub struct Shell {
    status: String,
}

impl Shell {
    /// Creates a shell with an empty status message.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the current status message.
    #[must_use]
    pub fn status(&self) -> &str {
        &self.status
    }

    /// Replaces the status message shown in the bottom bar.
    pub fn set_status(&mut self, status: impl Into<String>) {
        self.status = status.into();
    }

    fn header() -> impl IntoElement {
        h_flex()
            .h(HEADER_HEIGHT)
            .w_full()
            .flex_none()
            .items_center()
            .gap(SPACING_MD)
            .px(SPACING_LG)
            .bg(PANEL_BACKGROUND)
            .border_b_1()
            .border_color(BORDER)
            .child(
                Label::new("Mistforge")
                    .font_weight(FontWeight::BOLD)
                    .text_color(TEXT_PRIMARY),
            )
            .child(div().flex_1())
            .child(
                h_flex()
                    .items_center()
                    .gap(SPACING_SM)
                    .child(Label::new("Seed").text_color(TEXT_MUTED))
                    .child(control_placeholder("seed-placeholder", "Pending"))
                    .child(control_placeholder("auto-placeholder", "Auto"))
                    .child(control_placeholder("reroll-placeholder", "Reroll")),
            )
    }

    fn algorithm_column() -> impl IntoElement {
        v_flex()
            .w(SIDE_COLUMN_WIDTH)
            .min_w(SIDE_COLUMN_MIN_WIDTH)
            .max_w(SIDE_COLUMN_MAX_WIDTH)
            .h_full()
            .flex_none()
            .bg(PANEL_BACKGROUND)
            .border_r_1()
            .border_color(BORDER)
            .child(section_heading("Algorithms"))
            .child(div().flex_1())
    }

    fn preview_column() -> impl IntoElement {
        v_flex()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .items_center()
            .justify_center()
            .bg(PREVIEW_BACKGROUND)
            .child(Label::new("Variation grid").text_color(TEXT_MUTED))
    }

    fn export_column() -> impl IntoElement {
        v_flex()
            .w(SIDE_COLUMN_WIDTH)
            .min_w(SIDE_COLUMN_MIN_WIDTH)
            .max_w(SIDE_COLUMN_MAX_WIDTH)
            .h_full()
            .flex_none()
            .bg(PANEL_BACKGROUND)
            .border_l_1()
            .border_color(BORDER)
            .child(section_heading("Export"))
            .child(div().flex_1())
    }

    fn status_bar(&self) -> impl IntoElement {
        h_flex()
            .h(STATUS_BAR_HEIGHT)
            .w_full()
            .flex_none()
            .items_center()
            .px(SPACING_MD)
            .bg(PANEL_BACKGROUND)
            .border_t_1()
            .border_color(BORDER)
            .child(Label::new(self.status.clone()).text_color(TEXT_MUTED))
    }
}

impl Render for Shell {
    fn render(
        &mut self,
        _window: &mut Window,
        _context: &mut Context<'_, Self>,
    ) -> impl IntoElement {
        v_flex()
            .size_full()
            .bg(APP_BACKGROUND)
            .text_color(TEXT_PRIMARY)
            .child(Self::header())
            .child(
                h_flex()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .child(Self::algorithm_column())
                    .child(Self::preview_column())
                    .child(Self::export_column()),
            )
            .child(self.status_bar())
    }
}

fn section_heading(title: &'static str) -> impl IntoElement {
    div()
        .px(SPACING_LG)
        .py(SPACING_MD)
        .border_b_1()
        .border_color(BORDER)
        .child(
            Label::new(title)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(TEXT_PRIMARY),
        )
}

fn control_placeholder(id: &'static str, label: &'static str) -> impl IntoElement {
    div()
        .id(id)
        .h(px(28.0))
        .px(SPACING_SM)
        .flex()
        .items_center()
        .rounded(px(6.0))
        .border_1()
        .border_color(BORDER)
        .bg(PREVIEW_BACKGROUND)
        .text_color(ACCENT)
        .child(Label::new(label).text_color(TEXT_MUTED))
}

#[cfg(test)]
mod tests;
