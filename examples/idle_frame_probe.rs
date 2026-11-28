//! Measures GPUI frame pacing in a release build with no background rendering.
//!
//! The probe requests one animation frame at a time and closes itself after three seconds.
//! Run it with `cargo run --release --example idle_frame_probe`.
//! It reports the presented frame rate, which is the compositor cadence the idle application inherits.

use std::io::{Write as _, stderr, stdout};
use std::time::{Duration, Instant};

use gpui_kit::{
    App, AppContext as _, Bounds, Context, Render, Styled as _, TitlebarOptions, Window,
    WindowBounds, WindowOptions, div, px, size,
};

const PROBE_DURATION: Duration = Duration::from_secs(3);

struct FrameProbe {
    started: Instant,
    frames: u32,
}

impl FrameProbe {
    fn new(cx: &mut Context<'_, Self>) -> Self {
        cx.spawn(async move |weak, cx| {
            cx.background_executor().timer(PROBE_DURATION).await;
            let _update = weak.update(cx, |probe, cx| {
                let elapsed = probe.started.elapsed().as_secs_f64();
                let frames = f64::from(probe.frames);
                let fps = if elapsed > 0.0 { frames / elapsed } else { 0.0 };
                let mut output = stdout();
                let _written = writeln!(
                    output,
                    "idle frame pacing: {fps:.1} fps over {elapsed:.2} s ({frames} frames)"
                );
                cx.quit();
            });
        })
        .detach();

        Self {
            started: Instant::now(),
            frames: 0,
        }
    }
}

impl Render for FrameProbe {
    fn render(
        &mut self,
        window: &mut Window,
        _cx: &mut Context<'_, Self>,
    ) -> impl gpui_kit::IntoElement {
        self.frames = self.frames.saturating_add(1);
        window.request_animation_frame();

        div().size_full()
    }
}

fn main() {
    gpui_kit::application().run(|cx: &mut App| {
        gpui_kit::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(640.0), px(360.0)),
                cx,
            ))),
            titlebar: Some(TitlebarOptions {
                title: Some("Mistforge frame probe".into()),
                ..TitlebarOptions::default()
            }),
            ..WindowOptions::default()
        };

        if let Err(error) =
            gpui_kit::open_window(options, cx, |_window, cx| cx.new(FrameProbe::new))
        {
            let mut output = stderr();
            let _written = writeln!(output, "failed to open the frame probe: {error:?}");
        }
    });
}
