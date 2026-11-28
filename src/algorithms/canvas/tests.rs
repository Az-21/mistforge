//! Canvas access, fill, parity, and cancellation tests.

use std::sync::atomic::{AtomicU32, Ordering};

use super::{Canvas, RowOutcome};
use crate::algorithms::algorithm::RenderOutcome;
use crate::algorithms::color::{LinearRgba, Rgba8, to_rgba8};
use crate::algorithms::math::f32_from_u32;

#[test]
fn out_of_bounds_access_is_rejected_without_panicking() {
    let mut canvas = Canvas::try_new(2, 2).expect("a small canvas should allocate");
    let color = Rgba8::new(1, 2, 3, 255);

    assert!(
        !canvas.set(2, 0, color),
        "x at the width should be rejected"
    );
    assert!(
        !canvas.set(0, 2, color),
        "y at the height should be rejected"
    );
    assert!(
        !canvas.set(u32::MAX, u32::MAX, color),
        "extreme coordinates should be rejected"
    );
    assert_eq!(canvas.get(2, 0), None);
    assert_eq!(canvas.get(0, 2), None);
}

#[test]
fn fill_covers_every_pixel() {
    let mut canvas = Canvas::try_new(3, 4).expect("a small canvas should allocate");
    let color = Rgba8::new(10, 20, 30, 255);
    canvas.fill(color);

    for y in 0..canvas.height() {
        for x in 0..canvas.width() {
            assert_eq!(canvas.get(x, y), Some(color), "fill should set every pixel");
        }
    }
    assert_eq!(
        canvas.as_rgba().len(),
        3 * 4 * 4,
        "the buffer should hold four bytes per pixel"
    );
}

#[test]
fn set_linear_forces_opaque_alpha() {
    let mut canvas = Canvas::try_new(1, 1).expect("a small canvas should allocate");
    assert!(canvas.set_linear(0, 0, LinearRgba::new(0.2, 0.4, 0.6, 0.0)));

    let pixel = canvas
        .get(0, 0)
        .expect("the written pixel should be readable");
    assert_eq!(pixel.a, 255, "wallpaper pixels must stay opaque");
}

#[test]
fn set_linear_channels_are_monotonic() {
    let mut canvas = Canvas::try_new(1, 1).expect("a small canvas should allocate");
    let mut previous = 0_u8;

    for step in 0..=100_u32 {
        let value = f32_from_u32(step) / 100.0;
        assert!(canvas.set_linear(0, 0, LinearRgba::opaque(value, value, value)));
        let pixel = canvas
            .get(0, 0)
            .expect("the written pixel should be readable");
        assert!(
            pixel.r >= previous,
            "a brighter linear value must never encode darker at one pixel"
        );
        previous = pixel.r;
    }
}

#[test]
fn row_parallel_output_matches_a_single_threaded_loop() {
    let width = 37;
    let height = 23;
    let mut parallel = Canvas::try_new(width, height).expect("the canvas should allocate");
    let mut sequential = Canvas::try_new(width, height).expect("the canvas should allocate");

    for y in 0..height {
        for x in 0..width {
            let dashes = x.wrapping_add(y);
            let color = LinearRgba::opaque(
                f32_from_u32(dashes % 17) / 17.0,
                f32_from_u32(dashes % 23) / 23.0,
                f32_from_u32(dashes % 29) / 29.0,
            );
            assert!(sequential.set_linear(x, y, color));
        }
    }

    let outcome = parallel.map_rows_parallel(|y, row| {
        for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let x = u32::try_from(x).unwrap_or(0);
            let dashes = x.wrapping_add(y);
            let color = LinearRgba::opaque(
                f32_from_u32(dashes % 17) / 17.0,
                f32_from_u32(dashes % 23) / 23.0,
                f32_from_u32(dashes % 29) / 29.0,
            );
            let encoded = to_rgba8(color, x, y);
            for (slot, channel) in pixel.iter_mut().zip(encoded.to_array()) {
                *slot = channel;
            }
        }
        RowOutcome::Continue
    });

    assert_eq!(outcome, RenderOutcome::Completed);
    assert_eq!(
        parallel.as_rgba(),
        sequential.as_rgba(),
        "row order must not change pixel output"
    );
}

#[test]
fn cancellation_stops_row_scheduling() {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .expect("the test pool should build");
    let mut canvas = Canvas::try_new(4, 64).expect("the canvas should allocate");
    let processed = AtomicU32::new(0);

    let outcome = pool.install(|| {
        canvas.map_rows_parallel(|_y, _row| {
            let already_processed = processed.fetch_add(1, Ordering::SeqCst);
            if already_processed == 0 {
                RowOutcome::Cancel
            } else {
                RowOutcome::Continue
            }
        })
    });

    assert_eq!(outcome, RenderOutcome::Cancelled);
    assert!(
        processed.load(Ordering::SeqCst) < 64,
        "cancellation should stop later rows from being scheduled"
    );
}

#[test]
fn rows_mut_reports_each_row_once() {
    let mut canvas = Canvas::try_new(5, 3).expect("the canvas should allocate");
    let rows: Vec<u32> = canvas.rows_mut().map(|(index, _row)| index).collect();

    assert_eq!(rows, vec![0, 1, 2]);
}

#[test]
fn empty_sizes_are_rejected() {
    assert!(Canvas::try_new(0, 5).is_none());
    assert!(Canvas::try_new(5, 0).is_none());
}
