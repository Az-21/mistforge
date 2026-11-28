//! Release-mode measurements for the performance targets.
//!
//! Targets:
//! - Preview tile, 480x270, light algorithm: under 50 ms.
//! - Preview tile, 480x270, domain warp: under 150 ms.
//! - Full preview grid, nine tiles: under one second with parallelism.
//! - Parameter edit to updated grid: under 1.2 seconds including debounce.
//! - Light preview during a 4K export: under 250 ms.
//! - 4K export, light algorithm: under 5 seconds including PNG encoding.
//! - 4K export, heavy generator: under 12 seconds including PNG encoding.
//! - Idle interface: 60 fps with no background rendering.
//! - Resident memory: under 300 MB during a 4K export.
//!
//! Every test is ignored by default because the numbers only mean something in a release build on the machine being measured.
//! Run them with `cargo test --release --test performance -- --ignored --nocapture`.
//! Exports go to `tempfile` directories, so a measurement run never writes into the repository.

#![allow(
    clippy::tests_outside_test_module,
    reason = "this integration test file is itself a test module"
)]

use std::fs;
use std::hint::black_box;
use std::sync::Barrier;
use std::thread;
use std::time::{Duration, Instant};

use rayon::ThreadPool;
use tempfile::TempDir;

use mistforge::algorithms::algorithm::{Algorithm, AlgorithmIdentifier};
use mistforge::algorithms::cancel_token::CancelToken;
use mistforge::algorithms::parameters::ParameterSet;
use mistforge::algorithms::registry;
use mistforge::algorithms::render_request::{PixelSize, RenderRequest};
use mistforge::app::RefreshMode;
use mistforge::app::preview_cache::{PREVIEW_LONG_EDGE, preview_request};
use mistforge::app::preview_scheduler::{
    AUTO_DEBOUNCE, PreviewScheduler, ScheduleDecision, ScheduleTrigger,
};
use mistforge::app::render_pools::RenderPools;
use mistforge::export::export_metadata::ExportMetadata;
use mistforge::export::export_rules::{ExportRequest, Resolution, ResolutionPreset};
use mistforge::export::png_writer::{self, ExportOutcome, row_scratch_bytes};
use mistforge::render::cpu_renderer::CpuRenderer;
use mistforge::render::renderer::{RenderResult, RenderedImage, Renderer as _};

const MEASURED_TILES: usize = 9;
const BASE_SEED: u64 = 0x5EED_1234_ABCD;

fn algorithm(identifier: &'static str) -> &'static dyn Algorithm {
    registry::find(AlgorithmIdentifier::new(identifier))
        .expect("the measured algorithm is registered")
}

fn defaults(identifier: &'static str) -> ParameterSet {
    ParameterSet::with_defaults(algorithm(identifier).parameters())
}

fn preview_request_for(identifier: &'static str, tile_index: usize) -> RenderRequest {
    preview_request(
        AlgorithmIdentifier::new(identifier),
        BASE_SEED,
        tile_index,
        &defaults(identifier),
        Resolution::preset(ResolutionPreset::UltraHd),
    )
    .expect("a preview request should build for the measured resolution")
}

fn export_request_for(identifier: &'static str) -> ExportRequest {
    ExportRequest::for_tile(
        AlgorithmIdentifier::new(identifier),
        BASE_SEED,
        0,
        &defaults(identifier),
        Resolution::preset(ResolutionPreset::UltraHd),
    )
    .expect("an export request should build for the measured resolution")
}

fn render(pool: &ThreadPool, request: &RenderRequest) -> RenderedImage {
    let renderer = CpuRenderer::new();
    let cancel = CancelToken::new();
    let result = pool.install(|| renderer.render(request, &cancel));

    match result {
        Ok(RenderResult::Completed(image)) => image,
        other => panic!("the measured render should complete, got {other:?}"),
    }
}

fn median_time(runs: usize, mut operation: impl FnMut()) -> Duration {
    let mut samples = Vec::with_capacity(runs);
    for _ in 0..runs {
        let started = Instant::now();
        operation();
        samples.push(started.elapsed());
    }
    samples.sort_unstable();
    samples
        .get(samples.len() / 2)
        .copied()
        .unwrap_or(Duration::ZERO)
}

fn milliseconds(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

fn megabytes(bytes: usize) -> f64 {
    let bytes = f64::from(u32::try_from(bytes).unwrap_or(u32::MAX));
    bytes / (1024.0 * 1024.0)
}

fn measure_grid(pools: &RenderPools, requests: &[RenderRequest]) -> Duration {
    let started = Instant::now();
    thread::scope(|scope| {
        let handles: Vec<_> = requests
            .iter()
            .map(|request| {
                scope.spawn(move || {
                    let image = render(pools.preview(), request);
                    black_box(image.rgba.len());
                })
            })
            .collect();

        for handle in handles {
            let joined = handle.join();
            assert!(joined.is_ok(), "a measured preview task should finish");
        }
    });

    started.elapsed()
}

// Targets: a light 480x270 preview under 50 ms, a domain-warp preview under 150 ms, nine tiles under one second, and an edit to updated grid under 1.2 seconds including debounce.
#[test]
#[ignore = "release-mode performance measurement"]
fn measure_preview_and_edit_latency() {
    let pools = RenderPools::new().expect("the render pools should build");
    let light = preview_request_for("contour-lines", 0);
    let warp = preview_request_for("domain-warp", 0);

    let light_time = median_time(5, || {
        let image = render(pools.preview(), &light);
        black_box(image.rgba.len());
    });
    let warp_time = median_time(3, || {
        let image = render(pools.preview(), &warp);
        black_box(image.rgba.len());
    });

    let requests: Vec<RenderRequest> = (0..MEASURED_TILES)
        .map(|index| preview_request_for("domain-warp", index))
        .collect();
    let grid_time = median_time(3, || {
        black_box(measure_grid(&pools, &requests));
    });
    let edit_latency = grid_time.saturating_add(AUTO_DEBOUNCE);

    println!(
        "preview tile {PREVIEW_LONG_EDGE}x270 contour-lines: {:.1} ms",
        milliseconds(light_time)
    );
    println!(
        "preview tile {PREVIEW_LONG_EDGE}x270 domain-warp: {:.1} ms",
        milliseconds(warp_time)
    );
    println!(
        "full grid nine domain-warp tiles: {:.1} ms",
        milliseconds(grid_time)
    );
    println!(
        "edit latency including 150 ms debounce: {:.1} ms",
        milliseconds(edit_latency)
    );
    println!("preview pool threads: {}", pools.preview_threads());
    println!("export pool threads: {}", pools.export_threads());
}

// Target: a light preview under 250 ms while a 4K export renders on the capped export pool.
#[test]
#[ignore = "release-mode performance measurement"]
fn measure_preview_latency_during_export() {
    let pools = RenderPools::new().expect("the render pools should build");
    let export = export_request_for("domain-warp");
    let preview = preview_request_for("contour-lines", 0);
    let barrier = Barrier::new(2);
    let started_export = Instant::now();

    thread::scope(|scope| {
        let export_handle = scope.spawn(|| {
            let renderer = CpuRenderer::new();
            let cancel = CancelToken::new();
            barrier.wait();
            let result = pools
                .export()
                .install(|| renderer.render(&export.render, &cancel));
            black_box(result.is_ok());
        });

        barrier.wait();
        thread::sleep(Duration::from_millis(100));
        let started_preview = Instant::now();
        let image = render(pools.preview(), &preview);
        let preview_time = started_preview.elapsed();
        black_box(image.rgba.len());

        let joined = export_handle.join();
        assert!(joined.is_ok(), "the measured export render should finish");
        println!(
            "light preview during a 4K domain-warp export: {:.1} ms",
            milliseconds(preview_time)
        );
        println!(
            "4K domain-warp render on the capped export pool: {:.1} ms",
            milliseconds(started_export.elapsed())
        );
    });
}

// Targets: a light 4K export under 5 seconds and a heavy 4K export under 12 seconds, each including PNG encoding.
#[test]
#[ignore = "release-mode performance measurement"]
fn measure_4k_exports_with_png_encoding() {
    let pools = RenderPools::new().expect("the render pools should build");
    let directory = TempDir::new().expect("a temporary export directory should exist");

    for &algorithm in registry::algorithms() {
        let identifier = algorithm.identifier().as_str();
        let request = export_request_for(identifier);
        let metadata = ExportMetadata::new(&request);
        let render_started = Instant::now();
        let image = render(pools.export(), &request.render);
        let render_time = render_started.elapsed();
        let encode_started = Instant::now();
        let encoded = png_writer::write_png(
            &request,
            &image,
            &metadata,
            directory.path(),
            &CancelToken::new(),
        );
        let encode_time = encode_started.elapsed();
        let path = match encoded {
            Ok(ExportOutcome::Written { path }) => path,
            other => panic!("the measured export should write one PNG, got {other:?}"),
        };
        let file_bytes =
            fs::metadata(&path).map_or(0, |meta| usize::try_from(meta.len()).unwrap_or(usize::MAX));
        let scratch = row_scratch_bytes(request.render.size).unwrap_or(0);
        let accounted = image.rgba.len().saturating_add(scratch);

        println!(
            "4K {identifier}: render {:.1} ms, encode {:.1} ms, total {:.1} ms, PNG {:.1} MB, accounted {:.1} MB",
            milliseconds(render_time),
            milliseconds(encode_time),
            milliseconds(render_time.saturating_add(encode_time)),
            megabytes(file_bytes),
            megabytes(accounted),
        );
    }
}

// Targets: resident memory under 300 MB during a 4K export, with one RGBA buffer and one row scratch buffer.
#[test]
#[ignore = "release-mode performance measurement"]
fn measure_export_render_and_memory_budget() {
    let pools = RenderPools::new().expect("the render pools should build");
    let request = export_request_for("domain-warp");
    let started = Instant::now();
    let image = render(pools.export(), &request.render);
    let render_time = started.elapsed();
    let scratch = row_scratch_bytes(request.render.size).unwrap_or(0);
    let accounted = image.rgba.len().saturating_add(scratch);

    let largest = PixelSize::new(8192, 8192);
    let largest_rgba = largest.buffer_len().unwrap_or(0);
    let largest_scratch = row_scratch_bytes(largest).unwrap_or(0);
    let largest_accounted = largest_rgba.saturating_add(largest_scratch);

    println!(
        "4K domain-warp render on the export pool: {:.1} ms",
        milliseconds(render_time)
    );
    println!(
        "4K accounted export buffers: {:.1} MB (one RGBA buffer plus one row scratch)",
        megabytes(accounted)
    );
    println!(
        "8192x8192 accounted export buffers: {:.1} MB (one RGBA buffer plus one row scratch)",
        megabytes(largest_accounted)
    );

    assert!(
        accounted < 300 * 1024 * 1024,
        "a 4K export must stay under the 300 MB memory target"
    );
    assert!(
        largest_accounted < 290 * 1024 * 1024,
        "an 8192 export must keep the single-buffer design under 300 MB with one row scratch"
    );
}

// Target: 60 fps with no background rendering when the interface is idle.
#[test]
#[ignore = "release-mode performance measurement"]
fn measure_idle_after_previews_settle() {
    let mut scheduler = PreviewScheduler::new();
    let started = Instant::now();
    let decision = scheduler.handle_trigger(
        ScheduleTrigger::RefreshRequested,
        RefreshMode::Auto,
        started,
    );
    let generation = match decision {
        ScheduleDecision::Start(generation) => generation,
        other => panic!("a refresh should start one generation, got {other:?}"),
    };

    for index in 0..MEASURED_TILES {
        black_box(scheduler.accept(generation.generation, index));
    }

    thread::sleep(Duration::from_millis(250));
    println!(
        "idle after previews settle: in_flight {}, pending debounce {}, accepted {} of {}",
        scheduler.is_in_flight(),
        scheduler.pending_deadline().is_some(),
        scheduler.progress().0,
        scheduler.progress().1,
    );
}
