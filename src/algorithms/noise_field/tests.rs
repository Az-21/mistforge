//! Noise field determinism, bounds, and size tests.

use super::NoiseField;
use crate::algorithms::algorithm::{Algorithm as _, RenderOutcome};
use crate::algorithms::cancel_token::CancelToken;
use crate::algorithms::canvas::Canvas;
use crate::algorithms::parameter_key::keys;
use crate::algorithms::parameters::{ParameterSet, ParameterValue};
use crate::algorithms::render_request::{DomainExtent, PixelSize, RenderRequest};
use crate::algorithms::test_support::{buffers_match, extreme_parameters};

fn request(seed: u64, width: u32, height: u32) -> RenderRequest {
    RenderRequest {
        algorithm: NoiseField.identifier(),
        seed,
        size: PixelSize::new(width, height),
        domain: DomainExtent::from_export_size(PixelSize::new(1920, 1080)),
        parameters: ParameterSet::with_defaults(NoiseField.parameters()),
    }
}

fn render(request: &RenderRequest, cancel: &CancelToken) -> (RenderOutcome, Vec<u8>) {
    let mut canvas = Canvas::try_new(request.size.width, request.size.height)
        .expect("the test canvas should allocate");
    let outcome = NoiseField.render(request, &mut canvas, cancel);

    (outcome, canvas.into_rgba())
}

#[test]
fn repeated_renders_produce_identical_bytes() {
    let request = request(123, 64, 36);
    let (first_outcome, first) = render(&request, &CancelToken::new());
    let (second_outcome, second) = render(&request, &CancelToken::new());

    assert_eq!(first_outcome, RenderOutcome::Completed);
    assert_eq!(second_outcome, RenderOutcome::Completed);
    assert!(
        buffers_match(&first, &second),
        "the same request must produce identical bytes within one build"
    );
}

#[test]
fn output_matches_the_requested_size_and_stays_opaque() {
    let request = request(9, 32, 18);
    let (outcome, bytes) = render(&request, &CancelToken::new());

    assert_eq!(outcome, RenderOutcome::Completed);
    assert_eq!(bytes.len(), 32 * 18 * 4);
    for pixel in bytes.as_chunks::<4>().0 {
        assert_eq!(pixel.get(3), Some(&255), "every pixel should stay opaque");
    }
}

#[test]
fn different_seeds_change_the_output() {
    let first = render(&request(1, 48, 27), &CancelToken::new()).1;
    let second = render(&request(2, 48, 27), &CancelToken::new()).1;

    assert!(
        !buffers_match(&first, &second),
        "different seeds should change the field"
    );
}

#[test]
fn frequency_changes_the_field() {
    let mut low = request(5, 48, 27);
    let mut high = low.clone();
    assert!(
        low.parameters
            .set_value(keys::FREQUENCY, ParameterValue::Float(1.0))
    );
    assert!(
        high.parameters
            .set_value(keys::FREQUENCY, ParameterValue::Float(20.0))
    );

    let low_bytes = render(&low, &CancelToken::new()).1;
    let high_bytes = render(&high, &CancelToken::new()).1;

    assert!(
        !buffers_match(&low_bytes, &high_bytes),
        "a frequency change should change the sampled field"
    );
}

#[test]
fn parameter_extremes_render_without_panicking() {
    for high in [false, true] {
        let mut request = request(31, 40, 22);
        request.parameters = extreme_parameters(NoiseField.parameters(), high);
        let (outcome, bytes) = render(&request, &CancelToken::new());

        assert_eq!(outcome, RenderOutcome::Completed);
        assert_eq!(bytes.len(), 40 * 22 * 4);
    }
}

#[test]
fn minimum_and_rounded_sizes_render() {
    let tiny = render(&request(3, 1, 1), &CancelToken::new());
    let larger = render(&request(3, 320, 180), &CancelToken::new());

    assert_eq!(tiny.0, RenderOutcome::Completed);
    assert_eq!(tiny.1.len(), 4);
    assert_eq!(larger.0, RenderOutcome::Completed);
    assert_eq!(larger.1.len(), 320 * 180 * 4);
}

#[test]
fn a_pre_cancelled_render_stops_before_writing() {
    let request = request(4, 64, 36);
    let token = CancelToken::new();
    token.cancel();
    let (outcome, _bytes) = render(&request, &token);

    assert_eq!(
        outcome,
        RenderOutcome::Cancelled,
        "a cancelled token should stop the render"
    );
}
