//! Domain warp determinism, bounds, and size tests.

use super::DomainWarp;
use crate::algorithms::algorithm::{Algorithm as _, RenderOutcome};
use crate::algorithms::cancel_token::CancelToken;
use crate::algorithms::canvas::Canvas;
use crate::algorithms::parameter_key::keys;
use crate::algorithms::parameters::{ParameterSet, ParameterValue};
use crate::algorithms::render_request::{DomainExtent, PixelSize, RenderRequest};
use crate::algorithms::test_support::{buffers_match, extreme_parameters};

fn request(seed: u64, width: u32, height: u32) -> RenderRequest {
    RenderRequest {
        algorithm: DomainWarp.identifier(),
        seed,
        size: PixelSize::new(width, height),
        domain: DomainExtent::from_export_size(PixelSize::new(3440, 1440)),
        parameters: ParameterSet::with_defaults(DomainWarp.parameters()),
    }
}

fn render(request: &RenderRequest, cancel: &CancelToken) -> (RenderOutcome, Vec<u8>) {
    let mut canvas = Canvas::try_new(request.size.width, request.size.height)
        .expect("the test canvas should allocate");
    let outcome = DomainWarp.render(request, &mut canvas, cancel);

    (outcome, canvas.into_rgba())
}

#[test]
fn repeated_renders_produce_identical_bytes() {
    let request = request(2024, 64, 27);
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
    let request = request(6, 32, 14);
    let (outcome, bytes) = render(&request, &CancelToken::new());

    assert_eq!(outcome, RenderOutcome::Completed);
    assert_eq!(bytes.len(), 32 * 14 * 4);
    for pixel in bytes.as_chunks::<4>().0 {
        assert_eq!(pixel.get(3), Some(&255), "every pixel should stay opaque");
    }
}

#[test]
fn different_seeds_change_the_output() {
    let first = render(&request(20, 48, 21), &CancelToken::new()).1;
    let second = render(&request(21, 48, 21), &CancelToken::new()).1;

    assert!(
        !buffers_match(&first, &second),
        "different seeds should change the warped field"
    );
}

#[test]
fn warp_strength_changes_the_flow() {
    let mut gentle = request(22, 48, 21);
    let mut strong = gentle.clone();
    assert!(
        gentle
            .parameters
            .set_value(keys::WARP_STRENGTH, ParameterValue::Float(0.0))
    );
    assert!(
        strong
            .parameters
            .set_value(keys::WARP_STRENGTH, ParameterValue::Float(1.0))
    );

    let gentle_bytes = render(&gentle, &CancelToken::new()).1;
    let strong_bytes = render(&strong, &CancelToken::new()).1;

    assert!(
        !buffers_match(&gentle_bytes, &strong_bytes),
        "a warp strength change should displace the field"
    );
}

#[test]
fn warp_passes_change_the_flow() {
    let mut single = request(23, 48, 21);
    let mut triple = single.clone();
    assert!(
        single
            .parameters
            .set_value(keys::WARP_PASSES, ParameterValue::Integer(1))
    );
    assert!(
        triple
            .parameters
            .set_value(keys::WARP_PASSES, ParameterValue::Integer(3))
    );

    let single_bytes = render(&single, &CancelToken::new()).1;
    let triple_bytes = render(&triple, &CancelToken::new()).1;

    assert!(
        !buffers_match(&single_bytes, &triple_bytes),
        "additional warp passes should change the field"
    );
}

#[test]
fn parameter_extremes_render_without_panicking() {
    for high in [false, true] {
        let mut request = request(24, 40, 17);
        request.parameters = extreme_parameters(DomainWarp.parameters(), high);
        let (outcome, bytes) = render(&request, &CancelToken::new());

        assert_eq!(outcome, RenderOutcome::Completed);
        assert_eq!(bytes.len(), 40 * 17 * 4);
    }
}

#[test]
fn minimum_and_rounded_sizes_render() {
    let tiny = render(&request(25, 1, 1), &CancelToken::new());
    let larger = render(&request(25, 320, 134), &CancelToken::new());

    assert_eq!(tiny.0, RenderOutcome::Completed);
    assert_eq!(tiny.1.len(), 4);
    assert_eq!(larger.0, RenderOutcome::Completed);
    assert_eq!(larger.1.len(), 320 * 134 * 4);
}

#[test]
fn a_pre_cancelled_render_stops_before_writing() {
    let request = request(26, 64, 27);
    let token = CancelToken::new();
    token.cancel();

    assert_eq!(
        render(&request, &token).0,
        RenderOutcome::Cancelled,
        "a cancelled token should stop the render"
    );
}
