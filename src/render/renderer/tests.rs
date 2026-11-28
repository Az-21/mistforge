//! Renderer error and result type tests.

use super::{RenderError, RenderResult, RenderedImage};
use crate::algorithms::algorithm::AlgorithmIdentifier;
use crate::algorithms::render_request::PixelSize;

#[test]
fn unknown_algorithm_errors_name_the_identifier() {
    let error = RenderError::UnknownAlgorithm {
        identifier: AlgorithmIdentifier::new("missing"),
    };

    assert!(
        error.to_string().contains("missing"),
        "the error should name the unresolved identifier"
    );
}

#[test]
fn buffer_mismatch_errors_report_both_lengths() {
    let error = RenderError::BufferMismatch {
        expected: 16,
        actual: 4,
    };

    assert!(error.to_string().contains("16"));
    assert!(error.to_string().contains('4'));
}

#[test]
fn completed_results_carry_the_rendered_image() {
    let image = RenderedImage {
        size: PixelSize::new(1, 1),
        rgba: vec![0, 0, 0, 255],
    };
    let result = RenderResult::Completed(image.clone());

    assert_eq!(result, RenderResult::Completed(image));
    assert_ne!(result, RenderResult::Cancelled);
}
