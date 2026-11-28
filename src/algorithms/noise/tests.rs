//! Value noise stability and bound tests.

use super::{fractal, value_noise};
use crate::algorithms::math::f32_from_u32;

#[test]
fn value_noise_is_stable_across_calls() {
    let first = value_noise(7, 3.25, -1.5);
    let second = value_noise(7, 3.25, -1.5);

    assert!(
        (first - second).abs() < f32::EPSILON,
        "value noise must not depend on call order"
    );
}

#[test]
fn value_noise_stays_inside_the_unit_interval() {
    for y in 0..16 {
        for x in 0..16 {
            let sample = value_noise(99, f32_from_u32(x) * 0.37, f32_from_u32(y) * 0.41);
            assert!(
                (0.0..=1.0).contains(&sample),
                "value noise should stay normalized"
            );
        }
    }
}

#[test]
fn seeds_change_the_field() {
    assert!(
        (value_noise(1, 0.5, 0.5) - value_noise(2, 0.5, 0.5)).abs() > f32::EPSILON,
        "a different seed should change the lattice values"
    );
}

#[test]
fn fractal_stays_normalized_for_every_octave_count() {
    for octaves in 1..=8 {
        let sample = fractal(5, 0.3, 0.7, 4.0, octaves, 2.0, 0.5);
        assert!(
            (0.0..=1.0).contains(&sample),
            "fractal sums should stay inside the unit interval"
        );
    }
}
