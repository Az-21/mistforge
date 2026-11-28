//! Voronoi determinism, grid-acceleration, bounds, and size tests.

use super::{
    CellSample, DEFAULT_DENSITY, DEFAULT_EDGE_WIDTH, DEFAULT_JITTER, DEFAULT_TINT, MAXIMUM_DENSITY,
    MAXIMUM_EDGE_WIDTH, MINIMUM_DENSITY, VoronoiCells, VoronoiSettings, shade, site_position,
};
use crate::algorithms::algorithm::{Algorithm as _, RenderOutcome};
use crate::algorithms::cancel_token::CancelToken;
use crate::algorithms::canvas::Canvas;
use crate::algorithms::color as color_codec;
use crate::algorithms::math;
use crate::algorithms::parameter_key::keys;
use crate::algorithms::parameters::{ParameterSet, ParameterValue};
use crate::algorithms::render_request::{DomainExtent, PixelSize, RenderRequest};
use crate::algorithms::test_support::{buffers_match, extreme_parameters};

const HALF: f32 = 0.5;
const GRID_PADDING: i64 = 2;

fn request(seed: u64, width: u32, height: u32) -> RenderRequest {
    RenderRequest {
        algorithm: VoronoiCells.identifier(),
        seed,
        size: PixelSize::new(width, height),
        domain: DomainExtent::from_export_size(PixelSize::new(1920, 1080)),
        parameters: ParameterSet::with_defaults(VoronoiCells.parameters()),
    }
}

fn settings_for(request: &RenderRequest) -> VoronoiSettings {
    let density = request
        .parameters
        .u32(keys::CELL_DENSITY)
        .unwrap_or(DEFAULT_DENSITY)
        .clamp(MINIMUM_DENSITY, MAXIMUM_DENSITY);
    let jitter = request
        .parameters
        .f32(keys::JITTER)
        .unwrap_or(DEFAULT_JITTER);
    let edge_width = request
        .parameters
        .f32(keys::EDGE_WIDTH)
        .unwrap_or(DEFAULT_EDGE_WIDTH)
        .clamp(0.0, MAXIMUM_EDGE_WIDTH);

    VoronoiSettings {
        density: math::f32_from_u32(density),
        jitter,
        edge_width,
    }
}

fn render(request: &RenderRequest, cancel: &CancelToken) -> (RenderOutcome, Vec<u8>) {
    let mut canvas = Canvas::try_new(request.size.width, request.size.height)
        .expect("the test canvas should allocate");
    let outcome = VoronoiCells.render(request, &mut canvas, cancel);

    (outcome, canvas.into_rgba())
}

#[expect(
    clippy::suboptimal_flops,
    reason = "the reference search uses the same fixed evaluation order as the accelerated path"
)]
fn brute_cell_distances(
    seed: u64,
    x: f32,
    y: f32,
    settings: &VoronoiSettings,
    domain: DomainExtent,
) -> CellSample {
    let half_width = math::f32_from_f64(domain.width) * HALF;
    let half_height = math::f32_from_f64(domain.height) * HALF;
    let min_x = math::i64_from_f32(libm::floorf(-half_width * settings.density))
        .saturating_sub(GRID_PADDING);
    let max_x =
        math::i64_from_f32(libm::ceilf(half_width * settings.density)).saturating_add(GRID_PADDING);
    let min_y = math::i64_from_f32(libm::floorf(-half_height * settings.density))
        .saturating_sub(GRID_PADDING);
    let max_y = math::i64_from_f32(libm::ceilf(half_height * settings.density))
        .saturating_add(GRID_PADDING);
    let mut nearest = f32::INFINITY;
    let mut second = f32::INFINITY;
    let mut nearest_x = 0;
    let mut nearest_y = 0;
    let mut cell_y = min_y;

    while cell_y <= max_y {
        let mut cell_x = min_x;
        while cell_x <= max_x {
            let (site_x, site_y) =
                site_position(seed, cell_x, cell_y, settings.jitter, settings.density);
            let delta_x = site_x - x;
            let delta_y = site_y - y;
            let distance = (delta_x * delta_x) + (delta_y * delta_y);

            if distance < nearest {
                second = nearest;
                nearest = distance;
                nearest_x = cell_x;
                nearest_y = cell_y;
            } else if distance < second {
                second = distance;
            }

            cell_x = cell_x.wrapping_add(1);
        }

        cell_y = cell_y.wrapping_add(1);
    }

    CellSample {
        nearest: libm::sqrtf(nearest),
        second: libm::sqrtf(second),
        cell_x: nearest_x,
        cell_y: nearest_y,
    }
}

fn brute_render(request: &RenderRequest) -> Vec<u8> {
    let settings = settings_for(request);
    let tint = request
        .parameters
        .linear_rgba(keys::TINT)
        .unwrap_or(DEFAULT_TINT);
    let size = request.size;
    let domain = request.domain;
    let seed = request.seed;
    let mut canvas =
        Canvas::try_new(size.width, size.height).expect("the brute-force canvas should allocate");

    for (y, row) in canvas.rows_mut() {
        let v = math::pixel_center_coordinate(y, size.height, domain.height);
        for (x_index, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let x = u32::try_from(x_index).unwrap_or(0);
            let u = math::pixel_center_coordinate(x, size.width, domain.width);
            let sample = brute_cell_distances(seed, u, v, &settings, domain);
            let encoded = color_codec::to_rgba8(shade(sample, seed, tint, &settings), x, y);

            for (slot, channel) in pixel.iter_mut().zip(encoded.to_array()) {
                *slot = channel;
            }
        }
    }

    canvas.into_rgba()
}

#[test]
fn grid_acceleration_matches_brute_force() {
    let request = request(700, 24, 14);
    let (outcome, accelerated) = render(&request, &CancelToken::new());
    let brute = brute_render(&request);

    assert_eq!(outcome, RenderOutcome::Completed);
    assert!(
        buffers_match(&accelerated, &brute),
        "the three-by-three neighborhood must find the same sites as a full search"
    );
}

#[test]
fn repeated_renders_produce_identical_bytes() {
    let request = request(701, 64, 36);
    let first = render(&request, &CancelToken::new());
    let second = render(&request, &CancelToken::new());

    assert_eq!(first.0, RenderOutcome::Completed);
    assert_eq!(second.0, RenderOutcome::Completed);
    assert!(
        buffers_match(&first.1, &second.1),
        "the same request must produce identical bytes within one build"
    );
}

#[test]
fn output_matches_the_requested_size_and_stays_opaque() {
    let request = request(702, 32, 18);
    let (outcome, bytes) = render(&request, &CancelToken::new());

    assert_eq!(outcome, RenderOutcome::Completed);
    assert_eq!(bytes.len(), 32 * 18 * 4);
    for pixel in bytes.as_chunks::<4>().0 {
        assert_eq!(pixel.get(3), Some(&255), "every pixel should stay opaque");
    }
}

#[test]
fn different_seeds_change_the_output() {
    let first = render(&request(703, 48, 27), &CancelToken::new()).1;
    let second = render(&request(704, 48, 27), &CancelToken::new()).1;

    assert!(
        !buffers_match(&first, &second),
        "different seeds should relocate and recolor the cells"
    );
}

#[test]
fn cell_density_changes_the_cell_count() {
    let mut coarse = request(705, 48, 27);
    let mut fine = coarse.clone();
    assert!(
        coarse
            .parameters
            .set_value(keys::CELL_DENSITY, ParameterValue::Integer(2))
    );
    assert!(
        fine.parameters
            .set_value(keys::CELL_DENSITY, ParameterValue::Integer(24))
    );

    assert!(
        !buffers_match(
            &render(&coarse, &CancelToken::new()).1,
            &render(&fine, &CancelToken::new()).1
        ),
        "cell density should change the cell layout"
    );
}

#[test]
fn jitter_changes_the_cell_shape() {
    let mut regular = request(706, 48, 27);
    let mut irregular = regular.clone();
    assert!(
        regular
            .parameters
            .set_value(keys::JITTER, ParameterValue::Float(0.0))
    );
    assert!(
        irregular
            .parameters
            .set_value(keys::JITTER, ParameterValue::Float(0.5))
    );

    assert!(
        !buffers_match(
            &render(&regular, &CancelToken::new()).1,
            &render(&irregular, &CancelToken::new()).1
        ),
        "jitter should move sites inside their cells"
    );
}

#[test]
fn edge_width_changes_the_borders() {
    let mut none = request(707, 48, 27);
    let mut wide = none.clone();
    assert!(
        none.parameters
            .set_value(keys::EDGE_WIDTH, ParameterValue::Float(0.0))
    );
    assert!(
        wide.parameters
            .set_value(keys::EDGE_WIDTH, ParameterValue::Float(0.4))
    );

    assert!(
        !buffers_match(
            &render(&none, &CancelToken::new()).1,
            &render(&wide, &CancelToken::new()).1
        ),
        "edge width should change the rendered borders"
    );
}

#[test]
fn parameter_extremes_render_without_panicking() {
    for high in [false, true] {
        let mut request = request(708, 40, 22);
        request.parameters = extreme_parameters(VoronoiCells.parameters(), high);
        let (outcome, bytes) = render(&request, &CancelToken::new());

        assert_eq!(outcome, RenderOutcome::Completed);
        assert_eq!(bytes.len(), 40 * 22 * 4);
    }
}

#[test]
fn minimum_and_rounded_sizes_render() {
    let tiny = render(&request(709, 1, 1), &CancelToken::new());
    let larger = render(&request(709, 320, 180), &CancelToken::new());

    assert_eq!(tiny.0, RenderOutcome::Completed);
    assert_eq!(tiny.1.len(), 4);
    assert_eq!(larger.0, RenderOutcome::Completed);
    assert_eq!(larger.1.len(), 320 * 180 * 4);
}

#[test]
fn a_pre_cancelled_render_stops_before_writing() {
    let request = request(710, 64, 36);
    let token = CancelToken::new();
    token.cancel();

    assert_eq!(
        render(&request, &token).0,
        RenderOutcome::Cancelled,
        "a cancelled token should stop the render"
    );
}
