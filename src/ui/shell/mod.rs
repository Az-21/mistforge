//! The three-column application shell with preview scheduling, export, and a status bar.
//!
//! The shell owns application state, the preview scheduler, render pools, persisted settings, and the child views.
//! Parameter, seed, algorithm, and resolution changes all flow through one scheduling path so cancellation and debounce stay consistent, and every export runs one full-resolution image at a time.

use std::fmt;
use std::mem;
use std::path::Path;
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::label::Label;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, ClickEvent, Context, Entity, Render, Subscription, Task, Window, div, px,
};

use crate::algorithms::algorithm::AlgorithmIdentifier;
use crate::algorithms::cancel_token::CancelToken;
use crate::algorithms::hash;
use crate::algorithms::render_request::RenderRequest;
use crate::app::actions::FocusSearch;
use crate::app::app_state::{AppState, RefreshMode, VARIATION_COUNT};
use crate::app::preview_cache::{PreviewCache, PreviewKey, preview_request};
use crate::app::preview_scheduler::{
    AcceptOutcome, PreviewGeneration, PreviewScheduler, ScheduleDecision, ScheduleTrigger,
};
use crate::app::render_pools::RenderPools;
use crate::configuration::Settings;
use crate::export::export_metadata::ExportMetadata;
use crate::export::export_rules::Resolution;
use crate::export::png_writer::{self, ExportOutcome};
use crate::render::cpu_renderer::CpuRenderer;
use crate::render::renderer::{RenderError, RenderResult, Renderer as _};
use crate::ui::algorithm_browser::{AlgorithmBrowser, AlgorithmBrowserEvent};
use crate::ui::export_panel::{ExportPanel, ExportPanelEvent};
use crate::ui::parameter_editor::{ParameterEditor, ParameterEditorEvent};
use crate::ui::preview_upload::preview_render_image;
use crate::ui::theme::{
    APP_BACKGROUND, BORDER, DANGER, HEADER_HEIGHT, PANEL_BACKGROUND, PREVIEW_BACKGROUND,
    SIDE_COLUMN_MAX_WIDTH, SIDE_COLUMN_MIN_WIDTH, SIDE_COLUMN_WIDTH, SPACING_LG, SPACING_MD,
    SPACING_SM, STATUS_BAR_HEIGHT, TEXT_MUTED, TEXT_PRIMARY,
};
use crate::ui::variation_grid::{VariationGrid, VariationGridEvent};

/// The application shell view.
pub struct Shell {
    state: Entity<AppState>,
    grid: Entity<VariationGrid>,
    browser: Entity<AlgorithmBrowser>,
    editor: Entity<ParameterEditor>,
    export_panel: Entity<ExportPanel>,
    seed_input: Entity<InputState>,
    settings: Settings,
    renderer: CpuRenderer,
    pools: Option<Arc<RenderPools>>,
    scheduler: PreviewScheduler,
    cache: PreviewCache,
    debounce_task: Option<Task<()>>,
    pending_seed_text: Option<String>,
    seed_error: Option<String>,
    export_running: bool,
    export_cancel: Option<CancelToken>,
    preview_error_notified: bool,
    pending_notifications: Vec<Notification>,
    _subscriptions: Vec<Subscription>,
}

impl fmt::Debug for Shell {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Shell")
            .field("generation", &self.scheduler.generation())
            .field("in_flight", &self.scheduler.is_in_flight())
            .field("debounce_scheduled", &self.debounce_task.is_some())
            .field("export_running", &self.export_running)
            .finish_non_exhaustive()
    }
}

impl Shell {
    /// Creates the shell, its child views, and its render pools.
    pub fn new(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let resolution = Resolution::default();
        let base_seed = default_seed();
        let state = cx.new(|_| AppState::new(base_seed, resolution));
        let grid = cx.new(|cx| VariationGrid::new(base_seed, cx));
        let selected = state.read(cx).selected_algorithm();
        let browser = cx.new(|cx| AlgorithmBrowser::new(selected, window, cx));
        let editor = cx.new(|cx| ParameterEditor::new(state.clone(), window, cx));
        let seed_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(base_seed.to_string())
                .submit_on_enter(true)
        });

        let loaded = Settings::load();
        if let Some(error) = loaded.error() {
            tracing::warn!(%error, "export settings fell back to a default folder");
        }
        let export_directory = loaded.settings().export_directory().map(Path::to_path_buf);
        let settings = loaded.into_settings();
        let export_panel =
            cx.new(|cx| ExportPanel::new(state.clone(), export_directory, window, cx));

        let pools = match RenderPools::new() {
            Ok(pools) => Some(Arc::new(pools)),
            Err(error) => {
                tracing::warn!(%error, "preview renders will use rayon's global pool");
                None
            }
        };

        let mut subscriptions = Vec::new();
        subscriptions.push(cx.subscribe(
            &browser,
            |shell, _, event: &AlgorithmBrowserEvent, cx| match event {
                AlgorithmBrowserEvent::Selected(identifier) => {
                    shell.on_algorithm_selected(*identifier, cx);
                }
            },
        ));
        subscriptions.push(
            cx.subscribe(
                &grid,
                |shell, _, event: &VariationGridEvent, cx| match event {
                    VariationGridEvent::Selected(index) => shell.on_tile_selected(*index, cx),
                    VariationGridEvent::RerollRequested => shell.reroll(cx),
                    VariationGridEvent::ExportRequested => shell.start_export(cx),
                },
            ),
        );
        subscriptions.push(
            cx.subscribe(
                &editor,
                |shell, _, event: &ParameterEditorEvent, cx| match event {
                    ParameterEditorEvent::Changed => {
                        shell.schedule(ScheduleTrigger::ParameterEdit, cx);
                    }
                },
            ),
        );
        subscriptions.push(cx.subscribe(
            &export_panel,
            |shell, _, event: &ExportPanelEvent, cx| match event {
                ExportPanelEvent::ResolutionChanged(resolution) => {
                    shell.set_resolution(*resolution, cx);
                }
                ExportPanelEvent::FolderChosen(path) => shell.on_folder_chosen(path, cx),
                ExportPanelEvent::ExportRequested => shell.start_export(cx),
                ExportPanelEvent::CancelRequested => shell.cancel_export(cx),
            },
        ));
        subscriptions.push(cx.subscribe(
            &seed_input,
            |shell, _, event: &InputEvent, cx| match event {
                InputEvent::PressEnter { .. } | InputEvent::Blur => shell.commit_seed(cx),
                _ => {}
            },
        ));

        let mut shell = Self {
            state,
            grid,
            browser,
            editor,
            export_panel,
            seed_input,
            settings,
            renderer: CpuRenderer::new(),
            pools,
            scheduler: PreviewScheduler::new(),
            cache: PreviewCache::new(VARIATION_COUNT.saturating_mul(2)),
            debounce_task: None,
            pending_seed_text: None,
            seed_error: None,
            export_running: false,
            export_cancel: None,
            preview_error_notified: false,
            pending_notifications: Vec::new(),
            _subscriptions: subscriptions,
        };
        shell.schedule(ScheduleTrigger::RefreshRequested, cx);
        shell
    }

    /// Returns the status text currently shown in the bottom bar.
    #[must_use]
    pub fn status(&self, cx: &gpui_kit::App) -> String {
        self.state.read(cx).status().to_owned()
    }

    fn on_algorithm_selected(
        &mut self,
        identifier: AlgorithmIdentifier,
        cx: &mut Context<'_, Self>,
    ) {
        let changed = self.state.update(cx, |state, cx| {
            let changed = state.select_algorithm(identifier);
            if changed {
                cx.notify();
            }
            changed
        });
        if !changed {
            return;
        }

        let seed = self.state.read(cx).base_seed();
        self.grid
            .update(cx, |grid, cx| grid.set_base_seed(seed, cx));
        self.editor.update(cx, |_editor, cx| cx.notify());
        self.schedule(ScheduleTrigger::AlgorithmSelection, cx);
    }

    fn focus_algorithm_search(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.browser
            .update(cx, |browser, cx| browser.focus_search(window, cx));
        cx.notify();
    }

    fn on_tile_selected(&self, index: usize, cx: &mut Context<'_, Self>) {
        self.state.update(cx, |state, cx| {
            if state.select_tile(Some(index)) {
                cx.notify();
            }
        });
        cx.notify();
    }

    fn commit_seed(&mut self, cx: &mut Context<'_, Self>) {
        let text = self.seed_input.read(cx).value();
        let Ok(seed) = parse_seed(text.as_ref()) else {
            self.seed_error = Some(seed_error_message().to_owned());
            cx.notify();
            return;
        };

        self.seed_error = None;
        let previous = self.state.read(cx).base_seed();
        if previous == seed {
            return;
        }

        self.state.update(cx, |state, cx| {
            state.commit_base_seed(seed);
            cx.notify();
        });
        self.grid
            .update(cx, |grid, cx| grid.set_base_seed(seed, cx));
        self.schedule(ScheduleTrigger::SeedCommit, cx);
    }

    fn reroll(&mut self, cx: &mut Context<'_, Self>) {
        let seed = seed_from_clock();
        self.seed_error = None;
        self.state.update(cx, |state, cx| {
            state.reroll(seed);
            cx.notify();
        });
        self.grid
            .update(cx, |grid, cx| grid.set_base_seed(seed, cx));
        self.pending_seed_text = Some(seed.to_string());
        self.schedule(ScheduleTrigger::Reroll, cx);
    }

    fn set_refresh_mode(&mut self, mode: RefreshMode, cx: &mut Context<'_, Self>) {
        if self.state.read(cx).refresh_mode() == mode {
            return;
        }

        self.state.update(cx, |state, cx| {
            state.set_refresh_mode(mode);
            cx.notify();
        });
        self.schedule(ScheduleTrigger::RefreshModeChange, cx);
    }

    fn set_resolution(&mut self, resolution: Resolution, cx: &mut Context<'_, Self>) {
        if self.state.read(cx).resolution() == resolution {
            return;
        }

        self.state.update(cx, |state, cx| {
            state.set_resolution(resolution);
            cx.notify();
        });
        self.schedule(ScheduleTrigger::ResolutionChange, cx);
    }

    fn schedule(&mut self, trigger: ScheduleTrigger, cx: &mut Context<'_, Self>) {
        let mode = self.state.read(cx).refresh_mode();
        let now = Instant::now();

        match self.scheduler.handle_trigger(trigger, mode, now) {
            ScheduleDecision::Start(generation) => {
                self.debounce_task = None;
                self.start_generation(&generation, cx);
            }
            ScheduleDecision::Debounce { deadline } => {
                self.schedule_debounce(deadline, cx);
            }
            ScheduleDecision::Suppressed => {
                self.set_status("Manual refresh is on.", cx);
            }
        }
    }

    fn schedule_debounce(&mut self, deadline: Instant, cx: &Context<'_, Self>) {
        let delay = deadline.saturating_duration_since(Instant::now());
        let task = cx.spawn(async move |weak, cx| {
            cx.background_executor().timer(delay).await;
            let _update_result = weak.update(cx, |shell, cx| {
                if let Some(generation) = shell.scheduler.poll(Instant::now()) {
                    shell.start_generation(&generation, cx);
                }
            });
        });
        self.debounce_task = Some(task);
    }

    fn start_generation(&mut self, generation: &PreviewGeneration, cx: &mut Context<'_, Self>) {
        self.preview_error_notified = false;
        let state = self.state.read(cx).clone();
        let algorithm = state.selected_algorithm();
        let base_seed = state.base_seed();
        let resolution = state.resolution();
        let parameters = state.parameters().clone();

        let mut keys = Vec::with_capacity(VARIATION_COUNT);
        let mut requests: Vec<Option<RenderRequest>> = Vec::with_capacity(VARIATION_COUNT);
        for index in 0..VARIATION_COUNT {
            let index_u32 = u32::try_from(index).unwrap_or(0);
            let seed = hash::variation_seed(base_seed, index_u32);
            keys.push(PreviewKey::new(algorithm, seed, &parameters, resolution));
            requests.push(preview_request(
                algorithm,
                base_seed,
                index,
                &parameters,
                resolution,
            ));
        }
        self.cache.retain(&keys);

        self.grid.update(cx, |grid, cx| {
            grid.set_base_seed(base_seed, cx);
            grid.begin_generation(cx);
        });

        let mut completed = 0;
        for (index, (key, request)) in keys.iter().zip(requests).enumerate() {
            if let Some(image) = self.cache.get(*key) {
                let upload = preview_render_image(image.size.width, image.size.height, &image.rgba);
                if let Some(render_image) = upload {
                    self.grid.update(cx, |grid, cx| {
                        grid.set_tile_image(index, Arc::new(render_image), cx);
                    });
                } else {
                    self.grid.update(cx, |grid, cx| {
                        grid.set_tile_error(index, "Preview buffer mismatch", cx);
                    });
                    self.note_preview_failure(index, "the preview buffer did not match", cx);
                }
                if let AcceptOutcome::Accepted {
                    completed: count, ..
                } = self.scheduler.accept(generation.generation, index)
                {
                    completed = count;
                }
                continue;
            }

            let Some(request) = request else {
                self.grid.update(cx, |grid, cx| {
                    grid.set_tile_error(index, "Preview size unavailable", cx);
                });
                self.note_preview_failure(index, "the preview size was unavailable", cx);
                if let AcceptOutcome::Accepted {
                    completed: count, ..
                } = self.scheduler.accept(generation.generation, index)
                {
                    completed = count;
                }
                continue;
            };

            self.spawn_preview(
                generation.generation,
                generation.cancel.clone(),
                index,
                *key,
                request,
                cx,
            );
        }

        if !self.export_running {
            self.set_status(
                format!("{completed} of {VARIATION_COUNT} previews ready"),
                cx,
            );
        }
    }

    fn spawn_preview(
        &self,
        generation: u64,
        cancel: CancelToken,
        index: usize,
        key: PreviewKey,
        request: RenderRequest,
        cx: &Context<'_, Self>,
    ) {
        let renderer = self.renderer;
        let pools = self.pools.clone();
        let task = cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    match pools {
                        Some(pools) => pools
                            .preview()
                            .install(|| renderer.render(&request, &cancel)),
                        None => renderer.render(&request, &cancel),
                    }
                })
                .await;

            let _update_result = weak.update(cx, |shell, cx| {
                shell.finish_tile(generation, index, key, result, cx);
            });
        });
        task.detach();
    }

    fn finish_tile(
        &mut self,
        generation: u64,
        index: usize,
        key: PreviewKey,
        result: Result<RenderResult, RenderError>,
        cx: &mut Context<'_, Self>,
    ) {
        let AcceptOutcome::Accepted { completed, total } = self.scheduler.accept(generation, index)
        else {
            return;
        };

        match result {
            Ok(RenderResult::Completed(image)) => {
                let upload = preview_render_image(image.size.width, image.size.height, &image.rgba);
                self.cache.insert(key, Arc::new(image));
                match upload {
                    Some(render_image) => {
                        self.grid.update(cx, |grid, cx| {
                            grid.set_tile_image(index, Arc::new(render_image), cx);
                        });
                    }
                    None => {
                        self.grid.update(cx, |grid, cx| {
                            grid.set_tile_error(index, "Preview buffer mismatch", cx);
                        });
                    }
                }
            }
            Ok(RenderResult::Cancelled) => {
                self.grid.update(cx, |grid, cx| {
                    grid.set_tile_error(index, "Preview cancelled", cx);
                });
                self.note_preview_failure(index, "the render was cancelled", cx);
            }
            Err(error) => {
                let message = error.to_string();
                self.grid.update(cx, |grid, cx| {
                    grid.set_tile_error(index, message.clone(), cx);
                });
                self.note_preview_failure(index, &message, cx);
            }
        }

        if !self.export_running {
            let failure = if self.preview_error_notified {
                "; a preview failed"
            } else {
                ""
            };
            self.set_status(
                format!("{completed} of {total} previews ready{failure}"),
                cx,
            );
        }
    }

    fn note_preview_failure(&mut self, index: usize, message: &str, cx: &mut Context<'_, Self>) {
        if self.preview_error_notified {
            return;
        }

        self.preview_error_notified = true;
        let tile = index.saturating_add(1);
        self.pending_notifications.push(Notification::error(format!(
            "Preview {tile} failed: {message}"
        )));
        cx.notify();
    }

    fn set_status(&self, status: impl Into<String>, cx: &mut Context<'_, Self>) {
        let status = status.into();
        self.state.update(cx, |state, cx| {
            state.set_status(status);
            cx.notify();
        });
        cx.notify();
    }

    fn on_folder_chosen(&mut self, path: &Path, cx: &mut Context<'_, Self>) {
        self.settings.set_export_directory(Some(path.to_path_buf()));
        match self.settings.save() {
            Ok(()) => self.set_status(format!("Export folder set to {}", path.display()), cx),
            Err(error) => {
                let message = format!("Export folder kept for this session: {error}");
                self.set_status(message.clone(), cx);
                self.pending_notifications
                    .push(Notification::warning(message));
            }
        }
    }

    fn start_export(&mut self, cx: &mut Context<'_, Self>) {
        if self.export_running {
            self.set_status("An export is already running.", cx);
            return;
        }

        let state = self.state.read(cx).clone();
        let Some(request) = self.export_panel.read(cx).export_request(&state) else {
            self.set_status("Select a variation before exporting.", cx);
            return;
        };
        let Some(directory) = self
            .export_panel
            .read(cx)
            .directory()
            .map(Path::to_path_buf)
        else {
            self.set_status("Choose an export folder before exporting.", cx);
            return;
        };

        let metadata = ExportMetadata::new(&request);
        let cancel = CancelToken::new();
        self.export_running = true;
        self.export_cancel = Some(cancel.clone());
        self.export_panel
            .update(cx, |panel, cx| panel.set_export_running(true, cx));
        self.set_status(
            format!(
                "Rendering export: {} x {} (1 of 1 image)",
                request.render.size.width, request.render.size.height
            ),
            cx,
        );

        let renderer = self.renderer;
        let pools = self.pools.clone();
        let task = cx.spawn(async move |weak, cx| {
            let render_request = request.render.clone();
            let render_cancel = cancel.clone();
            let render_result = cx
                .background_executor()
                .spawn(async move {
                    match pools {
                        Some(pools) => pools
                            .export()
                            .install(|| renderer.render(&render_request, &render_cancel)),
                        None => renderer.render(&render_request, &render_cancel),
                    }
                })
                .await;

            let image = match render_result {
                Ok(RenderResult::Completed(image)) => image,
                Ok(RenderResult::Cancelled) => {
                    let _update = weak.update(cx, Self::finish_export_cancelled);
                    return;
                }
                Err(error) => {
                    let message = error.to_string();
                    let _update =
                        weak.update(cx, |shell, cx| shell.finish_export_error(&message, cx));
                    return;
                }
            };

            let _update = weak.update(cx, |shell, cx| {
                shell.set_status("Encoding PNG (1 of 1 image)...", cx);
            });

            let encode_cancel = cancel.clone();
            let encode_result = cx
                .background_executor()
                .spawn(async move {
                    png_writer::write_png(&request, &image, &metadata, &directory, &encode_cancel)
                })
                .await;

            let _update = weak.update(cx, |shell, cx| match encode_result {
                Ok(ExportOutcome::Written { path }) => shell.finish_export_success(&path, cx),
                Ok(ExportOutcome::Cancelled) => shell.finish_export_cancelled(cx),
                Err(error) => shell.finish_export_error(&error.to_string(), cx),
            });
        });
        task.detach();
    }

    fn cancel_export(&self, cx: &mut Context<'_, Self>) {
        if let Some(cancel) = &self.export_cancel {
            cancel.cancel();
            self.set_status("Cancelling export...", cx);
        }
    }

    fn finish_export_success(&mut self, path: &Path, cx: &mut Context<'_, Self>) {
        self.finish_export(cx);
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .map_or_else(|| path.display().to_string(), String::from);
        self.set_status(format!("Exported {name}"), cx);
        self.pending_notifications
            .push(Notification::success(format!("Exported {name}")));
    }

    fn finish_export_cancelled(&mut self, cx: &mut Context<'_, Self>) {
        self.finish_export(cx);
        self.set_status("Export cancelled.", cx);
        self.pending_notifications
            .push(Notification::warning("Export cancelled."));
    }

    fn finish_export_error(&mut self, message: &str, cx: &mut Context<'_, Self>) {
        self.finish_export(cx);
        self.set_status(format!("Export failed: {message}"), cx);
        self.pending_notifications
            .push(Notification::error(format!("Export failed: {message}")));
    }

    fn finish_export(&mut self, cx: &mut Context<'_, Self>) {
        self.export_running = false;
        self.export_cancel = None;
        self.export_panel
            .update(cx, |panel, cx| panel.set_export_running(false, cx));
    }

    fn header(&self, context: &Context<'_, Self>) -> AnyElement {
        let mode = self.state.read(context).refresh_mode();
        let reroll = context.listener(|shell, _: &ClickEvent, _, cx| shell.reroll(cx));
        let refresh = context.listener(|shell, _: &ClickEvent, _, cx| {
            shell.schedule(ScheduleTrigger::RefreshRequested, cx);
        });
        let auto = context.listener(|shell, _: &ClickEvent, _, cx| {
            shell.set_refresh_mode(RefreshMode::Auto, cx);
        });
        let manual = context.listener(|shell, _: &ClickEvent, _, cx| {
            shell.set_refresh_mode(RefreshMode::Manual, cx);
        });

        let auto_button = Button::new("refresh-auto").label("Auto").on_click(auto);
        let manual_button = Button::new("refresh-manual")
            .label("Manual")
            .on_click(manual);
        let auto_button = if mode == RefreshMode::Auto {
            auto_button.primary()
        } else {
            auto_button
        };
        let manual_button = if mode == RefreshMode::Manual {
            manual_button.primary()
        } else {
            manual_button
        };
        let seed_error = self.seed_error.as_ref().map_or_else(
            || div().into_any_element(),
            |error| {
                Label::new(error.clone())
                    .text_color(DANGER)
                    .into_any_element()
            },
        );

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
                    .font_weight(gpui_kit::FontWeight::BOLD)
                    .text_color(TEXT_PRIMARY),
            )
            .child(div().flex_1())
            .child(
                h_flex()
                    .items_center()
                    .gap(SPACING_SM)
                    .child(Label::new("Seed").text_color(TEXT_MUTED))
                    .child(
                        div()
                            .w(px(168.0))
                            .child(Input::new(&self.seed_input).aria_label("Base seed")),
                    )
                    .child(Button::new("reroll").label("Reroll").on_click(reroll))
                    .child(auto_button)
                    .child(manual_button)
                    .child(Button::new("refresh").label("Refresh").on_click(refresh)),
            )
            .child(seed_error)
            .into_any_element()
    }

    fn algorithm_column(&self) -> AnyElement {
        v_flex()
            .w(SIDE_COLUMN_WIDTH)
            .min_w(SIDE_COLUMN_MIN_WIDTH)
            .max_w(SIDE_COLUMN_MAX_WIDTH)
            .h_full()
            .flex_none()
            .bg(PANEL_BACKGROUND)
            .border_r_1()
            .border_color(BORDER)
            .child(div().h(px(360.0)).flex_none().child(self.browser.clone()))
            .child(div().flex_1().min_h(px(0.0)).child(self.editor.clone()))
            .into_any_element()
    }

    fn preview_column(&self) -> AnyElement {
        v_flex()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .bg(PREVIEW_BACKGROUND)
            .child(self.grid.clone())
            .into_any_element()
    }

    fn export_column(&self) -> AnyElement {
        v_flex()
            .w(SIDE_COLUMN_WIDTH)
            .min_w(SIDE_COLUMN_MIN_WIDTH)
            .max_w(SIDE_COLUMN_MAX_WIDTH)
            .h_full()
            .flex_none()
            .bg(PANEL_BACKGROUND)
            .border_l_1()
            .border_color(BORDER)
            .child(self.export_panel.clone())
            .into_any_element()
    }

    fn status_bar(&self, context: &Context<'_, Self>) -> AnyElement {
        h_flex()
            .h(STATUS_BAR_HEIGHT)
            .w_full()
            .flex_none()
            .items_center()
            .px(SPACING_MD)
            .bg(PANEL_BACKGROUND)
            .border_t_1()
            .border_color(BORDER)
            .child(Label::new(self.state.read(context).status().to_owned()).text_color(TEXT_MUTED))
            .into_any_element()
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        if let Some(text) = self.pending_seed_text.take() {
            self.seed_input
                .update(context, |input, cx| input.set_value(text, window, cx));
        }
        for notification in mem::take(&mut self.pending_notifications) {
            window.push_notification(notification, context);
        }

        v_flex()
            .size_full()
            .bg(APP_BACKGROUND)
            .text_color(TEXT_PRIMARY)
            .on_action(context.listener(|shell, _: &FocusSearch, window, cx| {
                shell.focus_algorithm_search(window, cx);
            }))
            .child(self.header(context))
            .child(
                h_flex()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .child(self.algorithm_column())
                    .child(self.preview_column())
                    .child(self.export_column()),
            )
            .child(self.status_bar(context))
    }
}

fn parse_seed(text: &str) -> Result<u64, &'static str> {
    text.trim()
        .parse::<u64>()
        .map_err(|_error| seed_error_message())
}

fn seed_error_message() -> &'static str {
    "Enter a whole number from 0 to 18446744073709551615."
}

fn default_seed() -> u64 {
    seed_from_clock()
}

fn seed_from_clock() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());

    u64::try_from(nanos & u128::from(u64::MAX)).unwrap_or(0)
}

#[cfg(test)]
mod tests;
