//! CPU renderer lookup, cancellation, and parity tests.

use super::CpuRenderer;
use crate::algorithms::algorithm::{Algorithm as _, AlgorithmIdentifier, RenderOutcome};
use crate::algorithms::cancel_token::CancelToken;
use crate::algorithms::canvas::Canvas;
use crate::algorithms::parameters::ParameterSet;
use crate::algorithms::registry;
use crate::algorithms::render_request::{DomainExtent, PixelSize, RenderRequest};
use crate::algorithms::ridged_fractal::RidgedFractal;
use crate::render::renderer::{RenderError, RenderResult, Renderer as _};

fn request(identifier: AlgorithmIdentifier, size: PixelSize) -> RenderRequest {
    let algorithm = registry::find(identifier).expect("the test algorithm should be registered");

    RenderRequest {
        algorithm: identifier,
        seed: 4242,
        size,
        domain: DomainExtent::from_export_size(PixelSize::new(1920, 1080)),
        parameters: ParameterSet::with_defaults(algorithm.parameters()),
    }
}

#[test]
fn unknown_identifiers_return_an_error() {
    let request = request(RidgedFractal.identifier(), PixelSize::new(8, 5));
    let mut unknown = request;
    unknown.algorithm = AlgorithmIdentifier::new("missing");

    let error = CpuRenderer::new()
        .render(&unknown, &CancelToken::new())
        .expect_err("an unknown identifier should fail");

    assert!(matches!(error, RenderError::UnknownAlgorithm { .. }));
}

#[test]
fn empty_sizes_return_an_error() {
    let request = request(RidgedFractal.identifier(), PixelSize::new(0, 5));

    let error = CpuRenderer::new()
        .render(&request, &CancelToken::new())
        .expect_err("an empty size should fail");

    assert!(matches!(error, RenderError::InvalidSize { .. }));
}

#[test]
fn a_cancelled_token_returns_a_cancelled_result() {
    let request = request(RidgedFractal.identifier(), PixelSize::new(32, 18));
    let token = CancelToken::new();
    token.cancel();

    let result = CpuRenderer::new()
        .render(&request, &token)
        .expect("cancellation is not an error");

    assert_eq!(result, RenderResult::Cancelled);
}

#[test]
fn cpu_output_matches_a_direct_algorithm_call() {
    let size = PixelSize::new(32, 18);
    let request = request(RidgedFractal.identifier(), size);
    let result = CpuRenderer::new()
        .render(&request, &CancelToken::new())
        .expect("the render should complete");
    let RenderResult::Completed(image) = result else {
        panic!("the render should not be cancelled");
    };

    let mut canvas =
        Canvas::try_new(size.width, size.height).expect("the reference canvas should allocate");
    let outcome = RidgedFractal.render(&request, &mut canvas, &CancelToken::new());

    assert_eq!(outcome, RenderOutcome::Completed);
    assert_eq!(
        image.rgba,
        canvas.into_rgba(),
        "the renderer must return the same bytes as a direct algorithm call"
    );
    assert_eq!(image.size, size);
}

#[test]
fn every_registered_algorithm_renders_through_the_cpu_renderer() {
    for &algorithm in registry::algorithms() {
        let size = PixelSize::new(8, 5);
        let request = request(algorithm.identifier(), size);
        let result = CpuRenderer::new()
            .render(&request, &CancelToken::new())
            .expect("every registered algorithm should render");

        match result {
            RenderResult::Completed(image) => {
                assert_eq!(image.size, size);
                assert_eq!(image.rgba.len(), 8 * 5 * 4);
            }
            RenderResult::Cancelled => panic!("a fresh token should not cancel"),
        }
    }
}
