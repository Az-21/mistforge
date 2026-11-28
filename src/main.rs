//! Mistforge desktop entrypoint.
//!
//! The binary initializes global logging, logs the resolved settings path, and
//! opens the shell window through `gpui-kit`. All reusable behavior lives in
//! the `mistforge` library.

use gpui_kit::component::theme::{Theme, ThemeMode};
use gpui_kit::{
    App, AppContext as _, Bounds, KeyBinding, TitlebarOptions, WindowBounds, WindowOptions, px,
    size,
};
use mistforge::app::actions::FocusSearch;
use mistforge::configuration::Settings;
use mistforge::ui::Shell;
use tracing_subscriber::EnvFilter;

fn main() {
    init_tracing();
    report_settings();
    open_application();
}

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let initialized = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .try_init()
        .is_ok();

    if !initialized {
        tracing::debug!("a global tracing subscriber was already installed");
    }
}

fn report_settings() {
    let loaded = Settings::load();

    if let Some(path) = loaded.settings().config_path() {
        tracing::info!(path = %path.display(), "resolved settings path");
    } else {
        tracing::warn!("no platform configuration directory resolved for settings");
    }

    if let Some(error) = loaded.error() {
        tracing::warn!(%error, "settings fell back to a default export directory");
    }
}

fn open_application() {
    gpui_kit::application().run(|cx| {
        gpui_kit::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        cx.bind_keys([
            KeyBinding::new("ctrl-f", FocusSearch, None),
            KeyBinding::new("cmd-f", FocusSearch, None),
        ]);

        if let Err(error) = gpui_kit::open_window(window_options(cx), cx, |window, cx| {
            cx.new(|cx| Shell::new(window, cx))
        }) {
            tracing::error!(error = ?error, "failed to open the Mistforge window");
        }
    });
}

fn window_options(cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(1280.0), px(800.0)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some("Mistforge".into()),
            ..TitlebarOptions::default()
        }),
        window_min_size: Some(size(px(960.0), px(640.0))),
        ..WindowOptions::default()
    }
}
