//! Truchet determinism, bounds, and parameter tests.

use super::TruchetTiles;
use crate::algorithms::algorithm::{Algorithm as _, RenderOutcome};
use crate::algorithms::cancel_token::CancelToken;
use crate::algorithms::canvas::Canvas;
use crate::algorithms::parameter_key::keys;
use crate::algorithms::parameters::{ParameterSet, ParameterValue};
use crate::algorithms::render_request::{DomainExtent, PixelSize, RenderRequest};
use crate::algorithms::test_support::{buffers_match, extreme_parameters};

fn request(seed: u64, width: u32, height: u32) -> RenderRequest {
    RenderRequest {
        algorithm: TruchetTiles.identifier(),
        seed,
        size: PixelSize::new(width, height),
        domain: DomainExtent::from_export_size(PixelSize::new(1920, 1080)),
        parameters: ParameterSet::with_defaults(TruchetTiles.parameters()),
    }
}

fn render(request: &RenderRequest, cancel: &CancelToken) -> (RenderOutcome, Vec<u8>) {
    let mut canvas = Canvas::try_new(request.size.width, request.size.height)
        .expect("the test canvas should allocate");
    let outcome = TruchetTiles.render(request, &mut canvas, cancel);

    (outcome, canvas.into_rgba())
}

#[test]
fn repeated_renders_produce_identical_bytes() {
    let request = request(810, 64, 36);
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
    let request = request(811, 32, 18);
    let (outcome, bytes) = render(&request, &CancelToken::new());

    assert_eq!(outcome, RenderOutcome::Completed);
    assert_eq!(bytes.len(), 32 * 18 * 4);
    for pixel in bytes.as_chunks::<4>().0 {
        assert_eq!(pixel.get(3), Some(&255), "every pixel should stay opaque");
    }
}

#[test]
fn different_seeds_change_the_arcs() {
    let first = render(&request(812, 48, 27), &CancelToken::new()).1;
    let second = render(&request(813, 48, 27), &CancelToken::new()).1;

    assert!(
        !buffers_match(&first, &second),
        "different seeds should rotate the tile arcs"
    );
}

#[test]
fn tile_density_changes_the_grid() {
    let mut coarse = request(814, 48, 27);
    let mut fine = coarse.clone();
    assert!(
        coarse
            .parameters
            .set_value(keys::TILE_DENSITY, ParameterValue::Integer(2))
    );
    assert!(
        fine.parameters
            .set_value(keys::TILE_DENSITY, ParameterValue::Integer(32))
    );

    assert!(
        !buffers_match(
            &render(&coarse, &CancelToken::new()).1,
            &render(&fine, &CancelToken::new()).1
        ),
        "tile density should change the arc layout"
    );
}

#[test]
fn line_width_changes_the_arcs() {
    let mut thin = request(815, 48, 27);
    let mut thick = thin.clone();
    assert!(
        thin.parameters
            .set_value(keys::LINE_WIDTH, ParameterValue::Float(0.005))
    );
    assert!(
        thick
            .parameters
            .set_value(keys::LINE_WIDTH, ParameterValue::Float(0.15))
    );

    assert!(
        !buffers_match(
            &render(&thin, &CancelToken::new()).1,
            &render(&thick, &CancelToken::new()).1
        ),
        "line width should change the arc thickness"
    );
}

#[test]
fn parameter_extremes_render_without_panicking() {
    for high in [false, true] {
        let mut request = request(816, 40, 22);
        request.parameters = extreme_parameters(TruchetTiles.parameters(), high);
        let (outcome, bytes) = render(&request, &CancelToken::new());

        assert_eq!(outcome, RenderOutcome::Completed);
        assert_eq!(bytes.len(), 40 * 22 * 4);
    }
}

#[test]
fn minimum_and_rounded_sizes_render() {
    let tiny = render(&request(817, 1, 1), &CancelToken::new());
    let larger = render(&request(817, 320, 180), &CancelToken::new());

    assert_eq!(tiny.0, RenderOutcome::Completed);
    assert_eq!(tiny.1.len(), 4);
    assert_eq!(larger.0, RenderOutcome::Completed);
    assert_eq!(larger.1.len(), 320 * 180 * 4);
}

#[test]
fn a_pre_cancelled_render_stops_before_writing() {
    let request = request(818, 64, 36);
    let token = CancelToken::new();
    token.cancel();

    assert_eq!(
        render(&request, &token).0,
        RenderOutcome::Cancelled,
        "a cancelled token should stop the render"
    );
}
