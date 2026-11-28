//! Ridged fractal determinism, bounds, and size tests.

use super::RidgedFractal;
use crate::algorithms::algorithm::{Algorithm as _, RenderOutcome};
use crate::algorithms::cancel_token::CancelToken;
use crate::algorithms::canvas::Canvas;
use crate::algorithms::parameter_key::keys;
use crate::algorithms::parameters::{ParameterSet, ParameterValue};
use crate::algorithms::render_request::{DomainExtent, PixelSize, RenderRequest};
use crate::algorithms::test_support::{buffers_match, extreme_parameters};

fn request(seed: u64, width: u32, height: u32) -> RenderRequest {
    RenderRequest {
        algorithm: RidgedFractal.identifier(),
        seed,
        size: PixelSize::new(width, height),
        domain: DomainExtent::from_export_size(PixelSize::new(3840, 2160)),
        parameters: ParameterSet::with_defaults(RidgedFractal.parameters()),
    }
}

fn render(request: &RenderRequest, cancel: &CancelToken) -> (RenderOutcome, Vec<u8>) {
    let mut canvas = Canvas::try_new(request.size.width, request.size.height)
        .expect("the test canvas should allocate");
    let outcome = RidgedFractal.render(request, &mut canvas, cancel);

    (outcome, canvas.into_rgba())
}

#[test]
fn repeated_renders_produce_identical_bytes() {
    let request = request(77, 64, 36);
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
    let request = request(8, 32, 18);
    let (outcome, bytes) = render(&request, &CancelToken::new());

    assert_eq!(outcome, RenderOutcome::Completed);
    assert_eq!(bytes.len(), 32 * 18 * 4);
    for pixel in bytes.as_chunks::<4>().0 {
        assert_eq!(pixel.get(3), Some(&255), "every pixel should stay opaque");
    }
}

#[test]
fn different_seeds_change_the_output() {
    let first = render(&request(10, 48, 27), &CancelToken::new()).1;
    let second = render(&request(11, 48, 27), &CancelToken::new()).1;

    assert!(
        !buffers_match(&first, &second),
        "different seeds should change the ridge pattern"
    );
}

#[test]
fn octave_count_changes_the_detail() {
    let mut few = request(12, 48, 27);
    let mut many = few.clone();
    assert!(
        few.parameters
            .set_value(keys::OCTAVES, ParameterValue::Integer(1))
    );
    assert!(
        many.parameters
            .set_value(keys::OCTAVES, ParameterValue::Integer(8))
    );

    let few_bytes = render(&few, &CancelToken::new()).1;
    let many_bytes = render(&many, &CancelToken::new()).1;

    assert!(
        !buffers_match(&few_bytes, &many_bytes),
        "adding octaves should change the rendered detail"
    );
}

#[test]
fn parameter_extremes_render_without_panicking() {
    for high in [false, true] {
        let mut request = request(13, 40, 22);
        request.parameters = extreme_parameters(RidgedFractal.parameters(), high);
        let (outcome, bytes) = render(&request, &CancelToken::new());

        assert_eq!(outcome, RenderOutcome::Completed);
        assert_eq!(bytes.len(), 40 * 22 * 4);
    }
}

#[test]
fn minimum_and_rounded_sizes_render() {
    let tiny = render(&request(14, 1, 1), &CancelToken::new());
    let larger = render(&request(14, 320, 180), &CancelToken::new());

    assert_eq!(tiny.0, RenderOutcome::Completed);
    assert_eq!(tiny.1.len(), 4);
    assert_eq!(larger.0, RenderOutcome::Completed);
    assert_eq!(larger.1.len(), 320 * 180 * 4);
}

#[test]
fn a_pre_cancelled_render_stops_before_writing() {
    let request = request(15, 64, 36);
    let token = CancelToken::new();
    token.cancel();

    assert_eq!(
        render(&request, &token).0,
        RenderOutcome::Cancelled,
        "a cancelled token should stop the render"
    );
}
