//! Halftone determinism, bounds, and parameter tests.

use super::HalftoneScreen;
use crate::algorithms::algorithm::{Algorithm as _, RenderOutcome};
use crate::algorithms::cancel_token::CancelToken;
use crate::algorithms::canvas::Canvas;
use crate::algorithms::parameter_key::keys;
use crate::algorithms::parameters::{ParameterSet, ParameterValue};
use crate::algorithms::render_request::{DomainExtent, PixelSize, RenderRequest};
use crate::algorithms::test_support::{buffers_match, extreme_parameters};

fn request(seed: u64, width: u32, height: u32) -> RenderRequest {
    RenderRequest {
        algorithm: HalftoneScreen.identifier(),
        seed,
        size: PixelSize::new(width, height),
        domain: DomainExtent::from_export_size(PixelSize::new(1920, 1080)),
        parameters: ParameterSet::with_defaults(HalftoneScreen.parameters()),
    }
}

fn render(request: &RenderRequest, cancel: &CancelToken) -> (RenderOutcome, Vec<u8>) {
    let mut canvas = Canvas::try_new(request.size.width, request.size.height)
        .expect("the test canvas should allocate");
    let outcome = HalftoneScreen.render(request, &mut canvas, cancel);

    (outcome, canvas.into_rgba())
}

#[test]
fn repeated_renders_produce_identical_bytes() {
    let request = request(830, 64, 36);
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
    let request = request(831, 32, 18);
    let (outcome, bytes) = render(&request, &CancelToken::new());

    assert_eq!(outcome, RenderOutcome::Completed);
    assert_eq!(bytes.len(), 32 * 18 * 4);
    for pixel in bytes.as_chunks::<4>().0 {
        assert_eq!(pixel.get(3), Some(&255), "every pixel should stay opaque");
    }
}

#[test]
fn different_seeds_change_the_dots() {
    let first = render(&request(832, 48, 27), &CancelToken::new()).1;
    let second = render(&request(833, 48, 27), &CancelToken::new()).1;

    assert!(
        !buffers_match(&first, &second),
        "different seeds should change the noise-driven dot sizes"
    );
}

#[test]
fn screen_density_changes_the_screen() {
    let mut coarse = request(834, 48, 27);
    let mut fine = coarse.clone();
    assert!(
        coarse
            .parameters
            .set_value(keys::CELL_DENSITY, ParameterValue::Integer(8))
    );
    assert!(
        fine.parameters
            .set_value(keys::CELL_DENSITY, ParameterValue::Integer(80))
    );

    assert!(
        !buffers_match(
            &render(&coarse, &CancelToken::new()).1,
            &render(&fine, &CancelToken::new()).1
        ),
        "screen density should change the dot pitch"
    );
}

#[test]
fn screen_angle_changes_the_screen() {
    let mut flat = request(835, 48, 27);
    let mut tilted = flat.clone();
    assert!(
        flat.parameters
            .set_value(keys::SCREEN_ANGLE, ParameterValue::Float(0.0))
    );
    assert!(
        tilted
            .parameters
            .set_value(keys::SCREEN_ANGLE, ParameterValue::Float(45.0))
    );

    assert!(
        !buffers_match(
            &render(&flat, &CancelToken::new()).1,
            &render(&tilted, &CancelToken::new()).1
        ),
        "screen angle should rotate the dot lattice"
    );
}

#[test]
fn invert_swaps_the_tones() {
    let mut normal = request(836, 48, 27);
    let mut inverted = normal.clone();
    assert!(
        normal
            .parameters
            .set_value(keys::INVERT, ParameterValue::Boolean(false))
    );
    assert!(
        inverted
            .parameters
            .set_value(keys::INVERT, ParameterValue::Boolean(true))
    );

    assert!(
        !buffers_match(
            &render(&normal, &CancelToken::new()).1,
            &render(&inverted, &CancelToken::new()).1
        ),
        "inversion should swap the ink and paper tones"
    );
}

#[test]
fn parameter_extremes_render_without_panicking() {
    for high in [false, true] {
        let mut request = request(837, 40, 22);
        request.parameters = extreme_parameters(HalftoneScreen.parameters(), high);
        let (outcome, bytes) = render(&request, &CancelToken::new());

        assert_eq!(outcome, RenderOutcome::Completed);
        assert_eq!(bytes.len(), 40 * 22 * 4);
    }
}

#[test]
fn minimum_and_rounded_sizes_render() {
    let tiny = render(&request(838, 1, 1), &CancelToken::new());
    let larger = render(&request(838, 320, 180), &CancelToken::new());

    assert_eq!(tiny.0, RenderOutcome::Completed);
    assert_eq!(tiny.1.len(), 4);
    assert_eq!(larger.0, RenderOutcome::Completed);
    assert_eq!(larger.1.len(), 320 * 180 * 4);
}

#[test]
fn a_pre_cancelled_render_stops_before_writing() {
    let request = request(839, 64, 36);
    let token = CancelToken::new();
    token.cancel();

    assert_eq!(
        render(&request, &token).0,
        RenderOutcome::Cancelled,
        "a cancelled token should stop the render"
    );
}
