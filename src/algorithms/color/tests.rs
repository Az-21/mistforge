//! Transfer-function, dither, and quantization tests.

use std::cmp::Ordering;

use super::{Rgba8, bayer_threshold, dither_offset, linear_to_srgb, srgb_to_linear, to_rgba8};
use crate::algorithms::LinearRgba;
use crate::algorithms::math::f32_from_u32;

const ONE_STEP: f32 = 1.0 / 255.0;

#[test]
fn srgb_round_trips_within_one_eight_bit_step() {
    for value in 0..=255_u32 {
        let encoded = f32_from_u32(value) / 255.0;
        let linear = srgb_to_linear(encoded);
        let decoded = linear_to_srgb(linear);

        assert!(
            (decoded - encoded).abs() <= ONE_STEP,
            "channel {value} should round trip within one 8-bit step"
        );
    }
}

#[test]
fn transfer_function_is_monotonic() {
    let mut previous = linear_to_srgb(0.0);
    for step in 1..=100_u32 {
        let value = f32_from_u32(step) / 100.0;
        let encoded = linear_to_srgb(value);
        assert!(
            encoded >= previous,
            "the sRGB transfer function must never decrease as input rises"
        );
        previous = encoded;
    }
}

#[test]
fn color_mixing_interpolates_and_forces_opaque() {
    let low = LinearRgba::opaque(0.1, 0.2, 0.3);
    let high = LinearRgba::opaque(0.9, 0.8, 0.7);

    assert_eq!(low.mix(high, 0.0), low);
    assert_eq!(low.mix(high, 1.0), high);
    let middle = low.mix(high, 0.5);
    assert!((middle.r - 0.5).abs() < f32::EPSILON);
    assert!((middle.g - 0.5).abs() < f32::EPSILON);
    assert!((middle.b - 0.5).abs() < f32::EPSILON);
    assert!((middle.a - 1.0).abs() < f32::EPSILON);
}

#[test]
fn color_scaling_preserves_alpha() {
    let color = LinearRgba::new(0.4, 0.6, 0.8, 1.0);
    let scaled = color.scaled(0.5);

    assert!((scaled.r - 0.2).abs() < f32::EPSILON);
    assert!((scaled.g - 0.3).abs() < f32::EPSILON);
    assert!((scaled.b - 0.4).abs() < f32::EPSILON);
    assert!((scaled.a - 1.0).abs() < f32::EPSILON);
}

#[test]
fn bayer_thresholds_cover_the_matrix_once() {
    let mut seen = Vec::new();
    for y in 0..8_u32 {
        for x in 0..8_u32 {
            seen.push(bayer_threshold(x, y));
        }
    }
    seen.sort_by(|left, right| left.partial_cmp(right).unwrap_or(Ordering::Equal));

    assert_eq!(seen.len(), 64, "the Bayer matrix holds 64 thresholds");
    for pair in seen.windows(2) {
        let [first, second] = pair else {
            continue;
        };
        assert!(
            second > first,
            "Bayer thresholds should be unique across the matrix"
        );
    }
}

#[test]
fn dither_offset_is_scaled_to_one_step() {
    for y in 0..8_u32 {
        for x in 0..8_u32 {
            let offset = dither_offset(x, y);
            assert!(
                offset.abs() < ONE_STEP,
                "the dither should never exceed one 8-bit step"
            );
        }
    }
}

#[test]
fn quantization_is_stable_across_runs() {
    let color = LinearRgba::opaque(0.12, 0.5, 0.77);
    let first = to_rgba8(color, 3, 5);
    let second = to_rgba8(color, 3, 5);

    assert_eq!(first, second, "dithering must not depend on run state");
}

#[test]
fn encoded_alpha_is_always_opaque() {
    let translucent = LinearRgba::new(0.2, 0.4, 0.6, 0.1);
    let pixel = to_rgba8(translucent, 0, 0);

    assert_eq!(pixel.a, 255, "wallpaper pixels must stay fully opaque");
    assert_eq!(pixel, Rgba8::new(pixel.r, pixel.g, pixel.b, 255));
}

#[test]
fn black_and_white_quantize_to_the_endpoints() {
    assert_eq!(
        to_rgba8(LinearRgba::opaque(0.0, 0.0, 0.0), 1, 1).r,
        0,
        "black should quantize to zero"
    );
    assert_eq!(
        to_rgba8(LinearRgba::opaque(1.0, 1.0, 1.0), 1, 1).r,
        255,
        "white should quantize to the maximum byte"
    );
}
