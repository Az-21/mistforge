//! Structural similarity and extreme-parameter helper tests.

use super::{buffers_match, extreme_parameters, structural_similarity};
use crate::algorithms::ParameterKind;
use crate::algorithms::parameter_key::keys;
use crate::algorithms::parameters::{ParameterSet, ParameterSpecification};
use crate::algorithms::render_request::PixelSize;

static SPECIFICATIONS: &[ParameterSpecification] = &[
    ParameterSpecification {
        key: keys::FREQUENCY,
        label: "Frequency",
        description: "Cycles across the shorter edge.",
        group: None,
        unit: None,
        kind: ParameterKind::Float {
            minimum: 1.0,
            maximum: 8.0,
            step: 0.5,
            default: 4.0,
        },
    },
    ParameterSpecification {
        key: keys::OCTAVES,
        label: "Octaves",
        description: "Number of frequency bands.",
        group: None,
        unit: None,
        kind: ParameterKind::Integer {
            minimum: 1,
            maximum: 8,
            default: 5,
        },
    },
];

fn uniform_buffer(value: u8, size: PixelSize) -> Vec<u8> {
    let length = size.buffer_len().unwrap_or(0);
    let mut buffer = Vec::with_capacity(length);
    for _ in 0..length / 4 {
        buffer.extend_from_slice(&[value, value, value, 255]);
    }
    buffer
}

#[test]
fn identical_buffers_match() {
    assert!(buffers_match(&[1, 2, 3], &[1, 2, 3]));
    assert!(!buffers_match(&[1, 2, 3], &[1, 2, 4]));
}

#[test]
fn identical_images_score_one() {
    let size = PixelSize::new(64, 36);
    let first = uniform_buffer(120, size);
    let second = uniform_buffer(120, size);
    let score = structural_similarity(&first, size, &second, size)
        .expect("identical buffers should compare");

    assert!(
        (score - 1.0).abs() < 0.001,
        "identical images should reach a score of one"
    );
}

#[test]
fn a_changed_image_scores_lower() {
    let size = PixelSize::new(64, 36);
    let dark = uniform_buffer(20, size);
    let light = uniform_buffer(220, size);
    let score =
        structural_similarity(&dark, size, &light, size).expect("uniform buffers should compare");

    assert!(
        score < 0.5,
        "a large luminance change should reduce the structural score"
    );
}

#[test]
fn mismatched_buffers_are_reported() {
    let size = PixelSize::new(8, 8);

    assert!(
        structural_similarity(&[0, 0, 0, 255], size, &[0; 256], size).is_none(),
        "a buffer shorter than its size should be rejected"
    );
}

#[test]
fn extreme_parameters_reach_each_bound() {
    let low = extreme_parameters(SPECIFICATIONS, false);
    let high = extreme_parameters(SPECIFICATIONS, true);

    assert_eq!(low.f32(keys::FREQUENCY), Some(1.0));
    assert_eq!(high.f32(keys::FREQUENCY), Some(8.0));
    assert_eq!(low.u32(keys::OCTAVES), Some(1));
    assert_eq!(high.u32(keys::OCTAVES), Some(8));
    assert_eq!(
        low.sanitized(SPECIFICATIONS),
        low,
        "extreme values should already be sanitized"
    );
    assert_eq!(
        high.sanitized(SPECIFICATIONS),
        high,
        "extreme values should already be sanitized"
    );
    assert_eq!(
        ParameterSet::with_defaults(SPECIFICATIONS).len(),
        SPECIFICATIONS.len()
    );
}
