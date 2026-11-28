//! Test helpers for same-build determinism and cross-resolution structure.
//!
//! The helpers compare buffers produced by one build.
//! They never load stored reference images and never compare renders across platforms.

use crate::algorithms::color::LinearRgba;
use crate::algorithms::math;
use crate::algorithms::parameters::{
    ParameterKind, ParameterSet, ParameterSpecification, ParameterValue,
};
use crate::algorithms::render_request::PixelSize;

const TARGET_LONG_EDGE: u32 = 32;
const SSIM_C1: f64 = 6.502_5;
const SSIM_C2: f64 = 58.522_5;
const LUMA_RED: f32 = 0.212_6;
const LUMA_GREEN: f32 = 0.715_2;
const LUMA_BLUE: f32 = 0.072_2;

/// Reports whether two buffers hold identical bytes.
#[must_use]
pub fn buffers_match(left: &[u8], right: &[u8]) -> bool {
    left == right
}

/// Compares two same-aspect renders with a downsampled, blurred structural score.
///
/// Returns a value in `[0, 1]` where one means identical structure, or `None` when either buffer does not match its declared size.
/// Thin features clamped to one pixel and high octaves aliased at low resolution reduce the score, so each algorithm supplies its own threshold.
#[must_use]
pub fn structural_similarity(
    left: &[u8],
    left_size: PixelSize,
    right: &[u8],
    right_size: PixelSize,
) -> Option<f32> {
    if left_size.buffer_len() != Some(left.len()) || right_size.buffer_len() != Some(right.len()) {
        return None;
    }

    let target_width = TARGET_LONG_EDGE;
    let target_height = target_height_for(left_size, target_width)?;
    let sample_count = usize::try_from(target_width)
        .ok()?
        .checked_mul(usize::try_from(target_height).ok()?)?;

    let mut left_samples = vec![0.0_f32; sample_count];
    let mut right_samples = vec![0.0_f32; sample_count];
    downsample(
        left,
        left_size,
        target_width,
        target_height,
        &mut left_samples,
    )?;
    downsample(
        right,
        right_size,
        target_width,
        target_height,
        &mut right_samples,
    )?;

    let left_blurred = blur(&left_samples, target_width, target_height)?;
    let right_blurred = blur(&right_samples, target_width, target_height)?;

    Some(ssim(&left_blurred, &right_blurred, sample_count))
}

/// Builds a parameter set pinned to each declared minimum or maximum.
///
/// Boolean parameters toggle away from their default, choices pick the first or last option, and colors switch between the declared default and white.
#[must_use]
pub fn extreme_parameters(
    specifications: &'static [ParameterSpecification],
    high: bool,
) -> ParameterSet {
    let mut parameters = ParameterSet::with_defaults(specifications);

    for specification in specifications {
        let value = match &specification.kind {
            ParameterKind::Float {
                minimum, maximum, ..
            } => ParameterValue::Float(if high { *maximum } else { *minimum }),
            ParameterKind::Integer {
                minimum, maximum, ..
            } => ParameterValue::Integer(if high { *maximum } else { *minimum }),
            ParameterKind::Boolean { default } => {
                ParameterValue::Boolean(if high { !default } else { *default })
            }
            ParameterKind::Choice { options, .. } => ParameterValue::Choice(if high {
                options.len().saturating_sub(1)
            } else {
                0
            }),
            ParameterKind::Color { default } => ParameterValue::Color(if high {
                LinearRgba::opaque(1.0, 1.0, 1.0)
            } else {
                *default
            }),
        };

        let changed = parameters.set_value(specification.key, value);
        debug_assert!(changed, "every extreme value should target a declared key");
    }

    parameters
}

fn target_height_for(size: PixelSize, target_width: u32) -> Option<u32> {
    if size.width == 0 || size.height == 0 {
        return None;
    }

    let numerator = u64::from(target_width).checked_mul(u64::from(size.height))?;
    let rounded = numerator.checked_add(u64::from(size.width).checked_div(2)?)?;
    let scaled = rounded.checked_div(u64::from(size.width))?;
    let height = u32::try_from(scaled).unwrap_or(1);

    Some(height.max(1))
}

fn downsample(
    rgba: &[u8],
    size: PixelSize,
    target_width: u32,
    target_height: u32,
    output: &mut [f32],
) -> Option<()> {
    for target_y in 0..target_height {
        let y0 = scaled_start(target_y, size.height, target_height);
        let y1 = scaled_end(target_y, size.height, target_height);
        for target_x in 0..target_width {
            let x0 = scaled_start(target_x, size.width, target_width);
            let x1 = scaled_end(target_x, size.width, target_width);

            let mut total = 0.0_f64;
            let mut count = 0_u64;
            for y in y0..y1 {
                for x in x0..x1 {
                    total += f64::from(luminance_at(rgba, size, x, y)?);
                    count = count.saturating_add(1);
                }
            }

            let index = usize::try_from(target_y)
                .ok()?
                .checked_mul(usize::try_from(target_width).ok()?)
                .and_then(|row| row.checked_add(usize::try_from(target_x).ok()?))?;
            let divisor = f64::from(u32::try_from(count).ok()?);
            let average = if count == 0 { 0.0 } else { total / divisor };
            *output.get_mut(index)? = math::f32_from_f64(average);
        }
    }

    Some(())
}

fn scaled_start(index: u32, source: u32, target: u32) -> u32 {
    let scaled = u64::from(index)
        .saturating_mul(u64::from(source))
        .checked_div(u64::from(target))
        .unwrap_or(0);

    u32::try_from(scaled).unwrap_or(0)
}

fn scaled_end(index: u32, source: u32, target: u32) -> u32 {
    let next = scaled_start(index.saturating_add(1), source, target);
    let start = scaled_start(index, source, target);
    let end = next.max(start.saturating_add(1));

    end.min(source)
}

#[expect(
    clippy::suboptimal_flops,
    reason = "fixed multiply-add order keeps luminance comparison deterministic"
)]
fn luminance_at(rgba: &[u8], size: PixelSize, x: u32, y: u32) -> Option<f32> {
    let offset = byte_offset(size, x, y)?;
    let end = offset.checked_add(4)?;
    let pixel = rgba.get(offset..end)?;
    let mut channels = pixel.iter().copied();

    let red = math::f32_from_u32(u32::from(channels.next()?));
    let green = math::f32_from_u32(u32::from(channels.next()?));
    let blue = math::f32_from_u32(u32::from(channels.next()?));

    Some((LUMA_RED * red) + (LUMA_GREEN * green) + (LUMA_BLUE * blue))
}

fn byte_offset(size: PixelSize, x: u32, y: u32) -> Option<usize> {
    if x >= size.width || y >= size.height {
        return None;
    }

    let row = usize::try_from(y)
        .ok()?
        .checked_mul(usize::try_from(size.width).ok()?)?;
    let pixel = row.checked_add(usize::try_from(x).ok()?)?;
    pixel.checked_mul(4)
}

fn blur(samples: &[f32], width: u32, height: u32) -> Option<Vec<f32>> {
    let count = usize::try_from(width)
        .ok()?
        .checked_mul(usize::try_from(height).ok()?)?;
    let mut output = vec![0.0_f32; count];

    for y in 0..height {
        for x in 0..width {
            let mut total = 0.0_f32;
            let mut samples_seen = 0_u32;

            for offset_y in -1_i32..=1 {
                let neighbour_y = i64::from(y).saturating_add(i64::from(offset_y));
                let neighbour_y = u32::try_from(neighbour_y).ok();
                for offset_x in -1_i32..=1 {
                    let neighbour_x = i64::from(x).saturating_add(i64::from(offset_x));
                    let neighbour_x = u32::try_from(neighbour_x).ok();
                    let (Some(neighbour_x), Some(neighbour_y)) = (neighbour_x, neighbour_y) else {
                        continue;
                    };
                    if neighbour_x >= width || neighbour_y >= height {
                        continue;
                    }

                    let index = usize::try_from(neighbour_y)
                        .ok()?
                        .checked_mul(usize::try_from(width).ok()?)
                        .and_then(|row| row.checked_add(usize::try_from(neighbour_x).ok()?))?;
                    total += samples.get(index)?;
                    samples_seen = samples_seen.saturating_add(1);
                }
            }

            let index = usize::try_from(y)
                .ok()?
                .checked_mul(usize::try_from(width).ok()?)
                .and_then(|row| row.checked_add(usize::try_from(x).ok()?))?;
            let divisor = math::f32_from_u32(samples_seen.max(1));
            *output.get_mut(index)? = total / divisor;
        }
    }

    Some(output)
}

#[expect(
    clippy::suboptimal_flops,
    clippy::suspicious_operation_groupings,
    reason = "the variance and covariance terms use the standard SSIM formula"
)]
fn ssim(left: &[f32], right: &[f32], count: usize) -> f32 {
    if count == 0 {
        return 0.0;
    }

    let divisor = f64::from(u32::try_from(count).unwrap_or(1));
    let mut left_sum = 0.0_f64;
    let mut right_sum = 0.0_f64;
    let mut left_square_sum = 0.0_f64;
    let mut right_square_sum = 0.0_f64;
    let mut cross_sum = 0.0_f64;

    for (left_value, right_value) in left.iter().zip(right) {
        let left_value = f64::from(*left_value);
        let right_value = f64::from(*right_value);
        left_sum += left_value;
        right_sum += right_value;
        left_square_sum += left_value * left_value;
        right_square_sum += right_value * right_value;
        cross_sum += left_value * right_value;
    }

    let left_mean = left_sum / divisor;
    let right_mean = right_sum / divisor;
    let left_variance = (left_square_sum / divisor) - (left_mean * left_mean);
    let right_variance = (right_square_sum / divisor) - (right_mean * right_mean);
    let covariance = (cross_sum / divisor) - (left_mean * right_mean);

    let numerator = ((2.0 * left_mean * right_mean) + SSIM_C1) * ((2.0 * covariance) + SSIM_C2);
    let denominator = ((left_mean * left_mean) + (right_mean * right_mean) + SSIM_C1)
        * (left_variance + right_variance + SSIM_C2);

    if denominator <= 0.0 {
        return 0.0;
    }

    math::f32_from_f64((numerator / denominator).clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests;
