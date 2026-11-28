//! Deterministic value noise shared by the fractal generators.
//!
//! The noise samples integer lattice coordinates derived from normalized positions, so a change in pixel resolution changes only how densely the field is sampled, never its structure.
//! All randomness comes from stateless coordinate hashing keyed by the request seed.

use crate::algorithms::hash;
use crate::algorithms::math;

/// Interpolates smoothly between lattice values with a quintic fade.
#[expect(
    clippy::suboptimal_flops,
    reason = "fixed multiply-add order avoids target-dependent fused operations"
)]
fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// Samples coherent value noise at one normalized position.
///
/// The output lies in `[0, 1]` and depends only on the seed and the position, never on pixel indices or call order.
#[must_use]
pub fn value_noise(seed: u64, x: f32, y: f32) -> f32 {
    let x0 = math::i64_from_normalized(x);
    let y0 = math::i64_from_normalized(y);
    let x1 = x0.wrapping_add(1);
    let y1 = y0.wrapping_add(1);

    let tx = fade(x - math::f32_from_i64(x0));
    let ty = fade(y - math::f32_from_i64(y0));

    let top_left = hash::unit_f32(seed, x0, y0);
    let top_right = hash::unit_f32(seed, x1, y0);
    let bottom_left = hash::unit_f32(seed, x0, y1);
    let bottom_right = hash::unit_f32(seed, x1, y1);

    let top = math::lerp(top_left, top_right, tx);
    let bottom = math::lerp(bottom_left, bottom_right, tx);

    math::lerp(top, bottom, ty).clamp(0.0, 1.0)
}

/// Sums octaves of value noise into one normalized fractal field.
///
/// The result lies in `[0, 1]`. The caller bounds the octave count, and this helper allocates nothing per pixel.
#[expect(
    clippy::suboptimal_flops,
    reason = "fixed multiply-add order avoids target-dependent fused operations"
)]
#[must_use]
pub fn fractal(
    seed: u64,
    x: f32,
    y: f32,
    frequency: f32,
    octaves: u32,
    lacunarity: f32,
    gain: f32,
) -> f32 {
    let mut amplitude = 1.0;
    let mut total = 0.0;
    let mut maximum = 0.0;
    let mut current_frequency = frequency;
    let mut octave = 0;

    while octave < octaves {
        let band_seed = seed.wrapping_add(u64::from(octave));
        let sample = value_noise(band_seed, x * current_frequency, y * current_frequency);
        total += amplitude * sample;
        maximum += amplitude;
        amplitude *= gain;
        current_frequency *= lacunarity;
        octave = octave.saturating_add(1);
    }

    if maximum > 0.0 {
        (total / maximum).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests;
