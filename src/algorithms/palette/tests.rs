//! Semantic color pair tests.

use super::ColorPair;
use crate::algorithms::color::LinearRgba;

fn pair() -> ColorPair {
    ColorPair::new(
        LinearRgba::opaque(0.1, 0.2, 0.3),
        LinearRgba::opaque(0.9, 0.8, 0.7),
    )
}

#[test]
fn endpoints_return_the_declared_colors() {
    let pair = pair();

    assert_eq!(pair.mix(0.0), pair.low);
    assert_eq!(pair.mix(1.0), pair.high);
}

#[test]
fn midpoint_blends_both_components() {
    let mixed = pair().mix(0.5);

    assert!((mixed.r - 0.5).abs() < f32::EPSILON);
    assert!((mixed.g - 0.5).abs() < f32::EPSILON);
    assert!((mixed.b - 0.5).abs() < f32::EPSILON);
}

#[test]
fn amounts_clamp_and_output_stays_opaque() {
    let pair = pair();

    assert_eq!(pair.mix(-2.0), pair.low);
    assert_eq!(pair.mix(2.0), pair.high);
    assert!((pair.mix(0.5).a - 1.0).abs() < f32::EPSILON);
}
