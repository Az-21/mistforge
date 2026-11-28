//! Numeric conversion and normalized-coordinate helpers.
//!
//! Every narrowing conversion in the algorithm and pixel layers goes through this module, because the crate denies `as` casts.
//! Pixel centers map to shorter-edge normalized coordinates in `f64` and narrow to `f32` once, so previews and exports sample one domain at different pixel densities.

use num_traits::cast;

use crate::algorithms::render_request::PixelSize;

/// Converts a `u32` to `f32` without an `as` cast.
#[must_use]
pub fn f32_from_u32(value: u32) -> f32 {
    cast::<u32, f32>(value).unwrap_or(0.0)
}

/// Converts an `i64` to `f32` without an `as` cast.
#[must_use]
pub fn f32_from_i64(value: i64) -> f32 {
    cast::<i64, f32>(value).unwrap_or(0.0)
}

/// Converts an `f64` to `f32`, falling back to zero when the cast is rejected.
#[must_use]
pub fn f32_from_f64(value: f64) -> f32 {
    cast::<f64, f32>(value).unwrap_or(0.0)
}

/// Converts an `f32` to `i64` with a zero fallback for non-numeric input.
#[must_use]
pub fn i64_from_f32(value: f32) -> i64 {
    cast::<f32, i64>(value).unwrap_or(0)
}

/// Converts an `f32` to `usize` with a zero fallback for invalid input.
#[must_use]
pub fn usize_from_f32(value: f32) -> usize {
    cast::<f32, usize>(value).unwrap_or(0)
}

/// Converts a normalized coordinate to the nearest integer lattice coordinate.
#[must_use]
pub fn i64_from_normalized(value: f32) -> i64 {
    i64_from_f32(libm::floorf(value))
}

/// Maps one pixel center to a shorter-edge normalized coordinate.
///
/// `extent` is the full normalized span of the image axis.
/// The pixel center contributes `0.5`, so the mapped coordinate stays inside the domain and a rounded preview covers the same domain edges as the export.
#[must_use]
pub fn pixel_center_coordinate(pixel: u32, size: u32, extent: f64) -> f32 {
    if size == 0 {
        return 0.0;
    }

    let fraction = ((f64::from(pixel) + 0.5) / f64::from(size)) - 0.5;
    f32_from_f64(extent * fraction)
}

/// Precomputes every horizontal pixel-center coordinate for one render.
///
/// Algorithms call this once before row work so the pixel loop avoids repeating the `f64` division for every row.
/// The returned coordinates are identical to [`pixel_center_coordinate`] for the same index.
/// A failed reservation returns an empty vector, and callers fall back to the scalar helper.
#[must_use]
pub fn pixel_center_coordinates(size: u32, extent: f64) -> Vec<f32> {
    let count = usize::try_from(size).unwrap_or(0);
    let mut coordinates = Vec::new();
    if coordinates.try_reserve_exact(count).is_err() {
        return coordinates;
    }

    for pixel in 0..size {
        coordinates.push(pixel_center_coordinate(pixel, size, extent));
    }

    coordinates
}

/// Returns the shorter image edge in pixels.
#[must_use]
pub const fn shorter_edge(size: PixelSize) -> u32 {
    if size.width < size.height {
        size.width
    } else {
        size.height
    }
}

/// Returns the shorter image edge as `f32`.
#[must_use]
pub fn shorter_edge_f32(size: PixelSize) -> f32 {
    f32_from_u32(shorter_edge(size))
}

/// Derives the anti-aliasing width in pixels from a normalized fraction.
///
/// Thin features never become narrower than one pixel, so they survive at preview resolution.
#[must_use]
pub fn anti_aliasing_width(normalized_width: f32, shorter_edge_pixels: u32) -> f32 {
    let width = normalized_width * f32_from_u32(shorter_edge_pixels);
    if width < 1.0 { 1.0 } else { width }
}

/// Linearly interpolates between two values.
#[expect(
    clippy::suboptimal_flops,
    reason = "fixed evaluation order avoids fused multiply-add"
)]
#[must_use]
pub fn lerp(from: f32, to: f32, t: f32) -> f32 {
    from + ((to - from) * t)
}

/// Smooth Hermite interpolation between zero and one.
#[expect(
    clippy::suboptimal_flops,
    reason = "fixed evaluation order avoids fused multiply-add"
)]
#[must_use]
pub fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
    if (edge1 - edge0).abs() < f32::EPSILON {
        return 0.0;
    }

    let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - (2.0 * t))
}

#[cfg(test)]
mod tests;
