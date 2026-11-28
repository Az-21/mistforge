//! Export rules, destination selection, and the single-variation export control.
//!
//! The panel reads application state and emits intent only. The shell owns settings, rendering, and file writing, so the interface never performs I/O on its own.

use std::fmt;
use std::path::{Path, PathBuf};

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::label::Label;
use gpui_kit::component::{Disableable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, ClickEvent, Context, Entity, EventEmitter, PathPromptOptions, Render, Subscription,
    Task, Window, div, px,
};

use crate::app::app_state::{AppState, VARIATION_COUNT};
use crate::export::export_rules::{
    ExportFormat, ExportRequest, ExportRules, Resolution, ResolutionPreset,
};
use crate::export::png_writer;
use crate::ui::theme::{
    BORDER, DANGER, PANEL_BACKGROUND, PREVIEW_BACKGROUND, SPACING_LG, SPACING_MD, SPACING_SM,
    TEXT_MUTED, TEXT_PRIMARY,
};

/// Events emitted by the export panel.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExportPanelEvent {
    /// The user selected another resolution.
    ResolutionChanged(Resolution),
    /// The user chose a destination folder.
    FolderChosen(PathBuf),
    /// The user asked to export the selected variation.
    ExportRequested,
    /// The user asked to cancel the running export.
    CancelRequested,
}

/// Returns the reason the export action is disabled, if any.
#[must_use]
pub fn export_hint_for(
    export_running: bool,
    selected_tile: Option<usize>,
    directory: Option<&Path>,
    folder_available: bool,
) -> Option<&'static str> {
    if export_running {
        Some("An export is already running.")
    } else if selected_tile.is_none() {
        Some("Select a variation to export.")
    } else if directory.is_none() {
        Some("Choose an export folder.")
    } else if !folder_available {
        Some("The export folder is unavailable.")
    } else {
        None
    }
}

fn parse_custom_resolution(width_text: &str, height_text: &str) -> Result<Resolution, String> {
    let width = width_text
        .trim()
        .parse::<u32>()
        .map_err(|_error| "Enter whole numbers from 256 to 8192.".to_owned())?;
    let height = height_text
        .trim()
        .parse::<u32>()
        .map_err(|_error| "Enter whole numbers from 256 to 8192.".to_owned())?;

    Resolution::try_custom(width, height).map_err(|error| error.to_string())
}

/// The export panel view.
pub struct ExportPanel {
    state: Entity<AppState>,
    directory: Option<PathBuf>,
    folder_available: bool,
    custom_width: Entity<InputState>,
    custom_height: Entity<InputState>,
    custom_error: Option<String>,
    folder_error: Option<String>,
    export_running: bool,
    folder_task: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ExportPanelEvent> for ExportPanel {}

impl fmt::Debug for ExportPanel {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ExportPanel")
            .field("directory", &self.directory)
            .field("export_running", &self.export_running)
            .finish_non_exhaustive()
    }
}

impl ExportPanel {
    /// Creates the panel for the selected resolution and destination folder.
    pub fn new(
        state: Entity<AppState>,
        directory: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let size = state.read(cx).export_size();
        let custom_width = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(size.width.to_string())
                .submit_on_enter(true)
        });
        let custom_height = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(size.height.to_string())
                .submit_on_enter(true)
        });

        let mut subscriptions = Vec::new();
        subscriptions.push(cx.observe(&state, |_panel, _state, cx| cx.notify()));
        subscriptions.push(cx.subscribe(
            &custom_width,
            |panel: &mut Self, _, event: &InputEvent, cx| match event {
                InputEvent::PressEnter { .. } | InputEvent::Blur => panel.commit_custom(cx),
                _ => {}
            },
        ));
        subscriptions.push(cx.subscribe(
            &custom_height,
            |panel: &mut Self, _, event: &InputEvent, cx| match event {
                InputEvent::PressEnter { .. } | InputEvent::Blur => panel.commit_custom(cx),
                _ => {}
            },
        ));

        let folder_available = directory.as_deref().is_some_and(Path::is_dir);

        Self {
            state,
            directory,
            folder_available,
            custom_width,
            custom_height,
            custom_error: None,
            folder_error: None,
            export_running: false,
            folder_task: None,
            _subscriptions: subscriptions,
        }
    }

    /// Returns the destination folder in effect for this session.
    #[must_use]
    pub fn directory(&self) -> Option<&Path> {
        self.directory.as_deref()
    }

    /// Replaces the destination folder and refreshes its availability.
    pub fn set_directory(&mut self, directory: Option<PathBuf>, cx: &mut Context<'_, Self>) {
        self.folder_available = directory.as_deref().is_some_and(Path::is_dir);
        self.directory = directory;
        self.folder_error = None;
        cx.notify();
    }

    /// Reports whether an export is currently running.
    #[must_use]
    pub const fn is_export_running(&self) -> bool {
        self.export_running
    }

    /// Reports whether a folder prompt is still retained.
    #[must_use]
    pub fn is_folder_prompt_pending(&self) -> bool {
        self.folder_task.is_some()
    }

    /// Records that an export started or finished.
    pub fn set_export_running(&mut self, running: bool, cx: &mut Context<'_, Self>) {
        self.export_running = running;
        cx.notify();
    }

    /// Returns the current export rules.
    #[must_use]
    pub fn rules(&self, state: &AppState) -> ExportRules {
        ExportRules::new(state.resolution(), self.directory.clone())
    }

    /// Builds the single-variation request for the selected tile.
    #[must_use]
    pub fn export_request(&self, state: &AppState) -> Option<ExportRequest> {
        let tile_index = state.selected_tile()?;
        self.rules(state).request(
            state.selected_algorithm(),
            state.base_seed(),
            tile_index,
            state.parameters(),
        )
    }

    /// Returns the reason the export action is disabled, if any.
    #[must_use]
    pub fn export_hint(&self, state: &AppState) -> Option<&'static str> {
        export_hint_for(
            self.export_running,
            state.selected_tile(),
            self.directory.as_deref(),
            self.folder_available,
        )
    }

    fn request_resolution(&mut self, resolution: Resolution, cx: &mut Context<'_, Self>) {
        self.custom_error = None;
        cx.emit(ExportPanelEvent::ResolutionChanged(resolution));
        cx.notify();
    }

    fn commit_custom(&mut self, cx: &mut Context<'_, Self>) {
        let width_text = self.custom_width.read(cx).value();
        let height_text = self.custom_height.read(cx).value();

        match parse_custom_resolution(width_text.as_ref(), height_text.as_ref()) {
            Ok(resolution) => {
                self.custom_error = None;
                cx.emit(ExportPanelEvent::ResolutionChanged(resolution));
            }
            Err(error) => {
                self.custom_error = Some(error);
            }
        }
        cx.notify();
    }

    fn choose_folder(&mut self, cx: &Context<'_, Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose an export folder".into()),
        });
        let task = cx.spawn(async move |weak, cx| match receiver.await {
            Ok(Ok(Some(paths))) => {
                let selected = paths.into_iter().next();
                if let Some(path) = selected {
                    let result = weak.update(cx, |panel, cx| panel.select_folder(path, cx));
                    if result.is_err() {
                        tracing::debug!("the export panel closed before a folder was chosen");
                    }
                }
            }
            Ok(Ok(None)) => {}
            Ok(Err(error)) => {
                let message = error.to_string();
                let result = weak.update(cx, |panel, cx| panel.show_folder_error(message, cx));
                if result.is_err() {
                    tracing::debug!("the export panel closed before a folder error arrived");
                }
            }
            Err(_canceled) => {}
        });
        self.folder_task = Some(task);
    }

    fn select_folder(&mut self, path: PathBuf, cx: &mut Context<'_, Self>) {
        self.folder_available = path.is_dir();
        self.directory = Some(path.clone());
        self.folder_error = None;
        cx.emit(ExportPanelEvent::FolderChosen(path));
        cx.notify();
    }

    fn show_folder_error(&mut self, message: String, cx: &mut Context<'_, Self>) {
        self.folder_error = Some(message);
        cx.notify();
    }

    fn section(title: &'static str) -> AnyElement {
        Label::new(title)
            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
            .text_color(TEXT_PRIMARY)
            .into_any_element()
    }

    fn resolution_controls(&self, state: &AppState, context: &Context<'_, Self>) -> AnyElement {
        let current = state.resolution();
        let mut presets: Vec<AnyElement> = Vec::new();

        for preset in ResolutionPreset::ALL {
            let resolution = Resolution::preset(preset);
            let listener = context.listener(move |panel, _: &ClickEvent, _, cx| {
                panel.request_resolution(resolution, cx);
            });
            let button = Button::new(preset.label())
                .label(preset.label())
                .on_click(listener);
            let button = if current == resolution {
                button.primary()
            } else {
                button
            };
            presets.push(button.into_any_element());
        }

        let apply = context.listener(|panel, _: &ClickEvent, _, cx| panel.commit_custom(cx));
        let custom_error = self.custom_error.as_ref().map_or_else(
            || div().into_any_element(),
            |error| {
                Label::new(error.clone())
                    .text_color(DANGER)
                    .into_any_element()
            },
        );

        v_flex()
            .w_full()
            .gap(SPACING_SM)
            .child(Self::section("Resolution"))
            .child(v_flex().w_full().gap(SPACING_SM).children(presets))
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .gap(SPACING_SM)
                    .child(Label::new("Custom").text_color(TEXT_MUTED))
                    .child(
                        div()
                            .w(px(76.0))
                            .child(Input::new(&self.custom_width).aria_label("Custom width")),
                    )
                    .child(Label::new("x").text_color(TEXT_MUTED))
                    .child(
                        div()
                            .w(px(76.0))
                            .child(Input::new(&self.custom_height).aria_label("Custom height")),
                    )
                    .child(Button::new("apply-custom").label("Apply").on_click(apply)),
            )
            .child(custom_error)
            .into_any_element()
    }

    fn folder_controls(&self, context: &Context<'_, Self>) -> AnyElement {
        let choose = context.listener(|panel, _: &ClickEvent, _, cx| panel.choose_folder(cx));
        let path = self.directory.as_ref().map_or_else(
            || "No folder chosen".to_owned(),
            |directory| directory.display().to_string(),
        );
        let folder_error = self.folder_error.as_ref().map_or_else(
            || div().into_any_element(),
            |error| {
                Label::new(error.clone())
                    .text_color(DANGER)
                    .into_any_element()
            },
        );
        let unavailable = (self.directory.is_some() && !self.folder_available).then(|| {
            Label::new("Export folder is unavailable")
                .text_color(DANGER)
                .into_any_element()
        });

        v_flex()
            .w_full()
            .gap(SPACING_SM)
            .child(Self::section("Folder"))
            .child(
                div()
                    .w_full()
                    .min_h(px(26.0))
                    .p(px(6.0))
                    .rounded(px(4.0))
                    .bg(PREVIEW_BACKGROUND)
                    .border_1()
                    .border_color(BORDER)
                    .child(Label::new(path).text_color(TEXT_PRIMARY)),
            )
            .child(
                Button::new("choose-folder")
                    .label("Choose...")
                    .on_click(choose),
            )
            .child(folder_error)
            .children(unavailable)
            .into_any_element()
    }

    fn selection_summary(&self, state: &AppState) -> AnyElement {
        let base_seed = state.base_seed();
        let tile = state.selected_tile().map_or_else(
            || "No variation selected".to_owned(),
            |index| {
                format!(
                    "Tile index {index} (tile {} of {VARIATION_COUNT})",
                    index.saturating_add(1)
                )
            },
        );
        let filename = self.export_request(state).map_or_else(
            || "Filename appears after a selection".to_owned(),
            |request| png_writer::file_name(&request),
        );

        v_flex()
            .w_full()
            .gap(SPACING_SM)
            .child(Self::section("Selection"))
            .child(Label::new(format!("Base seed: {base_seed}")).text_color(TEXT_PRIMARY))
            .child(Label::new(tile).text_color(TEXT_MUTED))
            .child(Label::new(filename).text_color(TEXT_MUTED))
            .into_any_element()
    }

    fn action_controls(&self, state: &AppState, context: &Context<'_, Self>) -> AnyElement {
        let (button, hint) = if self.export_running {
            let cancel = context.listener(|_panel, _: &ClickEvent, _, cx| {
                cx.emit(ExportPanelEvent::CancelRequested);
            });
            (
                Button::new("export-cancel")
                    .label("Cancel")
                    .danger()
                    .on_click(cancel),
                None,
            )
        } else {
            let export = context.listener(|_panel, _: &ClickEvent, _, cx| {
                cx.emit(ExportPanelEvent::ExportRequested);
            });
            let mut button = Button::new("export-start")
                .label(format!("Export {}", ExportFormat::Png.label()))
                .primary()
                .on_click(export);
            let hint = self.export_hint(state);
            if let Some(reason) = hint {
                button = button.disabled(true).tooltip(reason);
            }
            (button, hint)
        };
        let hint = hint.map_or_else(
            || div().into_any_element(),
            |hint| Label::new(hint).text_color(TEXT_MUTED).into_any_element(),
        );

        v_flex()
            .w_full()
            .gap(SPACING_SM)
            .child(button)
            .child(hint)
            .into_any_element()
    }
}

impl Render for ExportPanel {
    fn render(
        &mut self,
        _window: &mut Window,
        context: &mut Context<'_, Self>,
    ) -> impl IntoElement {
        let state = self.state.read(context).clone();
        let format = ExportFormat::Png;

        v_flex()
            .id("export-panel")
            .size_full()
            .gap(SPACING_MD)
            .p(SPACING_LG)
            .overflow_y_scroll()
            .bg(PANEL_BACKGROUND)
            .child(
                Label::new("Export")
                    .font_weight(gpui_kit::FontWeight::BOLD)
                    .text_color(TEXT_PRIMARY),
            )
            .child(self.resolution_controls(&state, context))
            .child(self.folder_controls(context))
            .child(
                v_flex()
                    .w_full()
                    .gap(SPACING_SM)
                    .child(Self::section("Format"))
                    .child(
                        Button::new("export-format")
                            .label(format.label())
                            .disabled(true)
                            .tooltip("PNG is the only format in this release."),
                    ),
            )
            .child(self.selection_summary(&state))
            .child(self.action_controls(&state, context))
            .child(
                Label::new(format!(
                    "Export size: {} x {}",
                    state.export_size().width,
                    state.export_size().height
                ))
                .text_color(TEXT_MUTED),
            )
    }
}

#[cfg(test)]
mod tests;
