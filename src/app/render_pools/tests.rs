//! Pool sizing and preview-progress tests.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use super::{MAX_EXPORT_THREADS, RenderPools, export_thread_count, preview_thread_count};
use crate::algorithms::algorithm::Algorithm as _;
use crate::algorithms::cancel_token::CancelToken;
use crate::algorithms::parameters::ParameterSet;
use crate::algorithms::render_request::{DomainExtent, PixelSize, RenderRequest};
use crate::algorithms::ridged_fractal::RidgedFractal;
use crate::render::cpu_renderer::CpuRenderer;
use crate::render::renderer::{RenderResult, Renderer as _};

fn request() -> RenderRequest {
    RenderRequest::new(
        RidgedFractal.identifier(),
        5,
        PixelSize::new(32, 18),
        DomainExtent::from_export_size(PixelSize::new(1920, 1080)),
        ParameterSet::with_defaults(RidgedFractal.parameters()),
    )
}

#[test]
fn export_pool_stays_small_and_previews_keep_the_remaining_cores() {
    for available in 1..=32 {
        let export = export_thread_count(available);
        let preview = preview_thread_count(available);

        assert!(export >= 1, "the export pool should always have a worker");
        assert!(
            export <= MAX_EXPORT_THREADS,
            "the export pool should stay capped at two threads"
        );
        assert!(preview >= 1, "the preview pool should always have a worker");
        assert!(
            preview.saturating_add(export) >= available.min(2),
            "the pools should cover the available cores when at least two exist"
        );
    }

    assert_eq!(preview_thread_count(8), 6);
    assert_eq!(export_thread_count(8), 2);
    assert_eq!(preview_thread_count(1), 1);
    assert_eq!(export_thread_count(1), 1);
}

#[test]
fn zero_thread_counts_are_rejected() {
    assert!(RenderPools::with_thread_counts(0, 1).is_err());
    assert!(RenderPools::with_thread_counts(1, 0).is_err());
}

#[test]
fn preview_work_progresses_while_a_capped_export_pool_is_busy() {
    let pools = RenderPools::with_thread_counts(2, 1).expect("the test pools should build");
    let (started_tx, started_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let export_finished = Arc::new(AtomicBool::new(false));
    let finished = Arc::clone(&export_finished);

    pools.export().spawn(move || {
        if started_tx.send(()).is_err() {
            return;
        }
        let _released = release_rx.recv();
        finished.store(true, Ordering::Release);
    });
    started_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("the export worker should start");

    let result = pools
        .preview()
        .install(|| CpuRenderer::new().render(&request(), &CancelToken::new()));

    assert!(
        matches!(result, Ok(RenderResult::Completed(_))),
        "preview rendering should finish while the export pool is occupied"
    );
    assert!(
        !export_finished.load(Ordering::Acquire),
        "the preview should complete before the capped export work is released"
    );
    assert_eq!(pools.export_threads(), 1);
    assert_eq!(pools.preview_threads(), 2);
    assert!(release_tx.send(()).is_ok());
}
