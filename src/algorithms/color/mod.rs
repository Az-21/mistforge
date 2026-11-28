//! Linear-light color, the sRGB transfer function, and ordered dithering.
//!
//! Algorithms compute final colors as [`LinearRgba`] values in linear light.
//! [`to_rgba8`] encodes each channel with the sRGB transfer function, adds a deterministic 8x8 Bayer offset scaled to one 8-bit step, and quantizes once.
//! Wallpapers are always opaque, so the encoded alpha is 255.

use num_traits::cast;

use crate::algorithms::math;

const SRGB_THRESHOLD: f32 = 0.003_130_8;
const SRGB_SLOPE: f32 = 12.92;
const SRGB_SCALE: f32 = 1.055;
const SRGB_OFFSET: f32 = 0.055;
const SRGB_INVERSE_EXPONENT: f32 = 1.0 / 2.4;
const SRGB_EXPONENT: f32 = 2.4;
const BYTE_MAX: f32 = 255.0;

/// The standard 8x8 Bayer matrix ordered by threshold.
const BAYER_8X8: [u8; 64] = [
    0, 32, 8, 40, 2, 34, 10, 42, 48, 16, 56, 24, 50, 18, 58, 26, 12, 44, 4, 36, 14, 46, 6, 38, 60,
    28, 52, 20, 62, 30, 54, 22, 3, 35, 11, 43, 1, 33, 9, 41, 51, 19, 59, 27, 49, 17, 57, 25, 15,
    47, 7, 39, 13, 45, 5, 37, 63, 31, 55, 23, 61, 29, 53, 21,
];

/// A linear-light RGBA color with components in the zero-to-one range.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinearRgba {
    /// Red component in linear light.
    pub r: f32,
    /// Green component in linear light.
    pub g: f32,
    /// Blue component in linear light.
    pub b: f32,
    /// Alpha component. Wallpaper output always forces this to one.
    pub a: f32,
}

impl LinearRgba {
    /// Creates a color from four linear-light components.
    #[must_use]
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// Creates an opaque color from three linear-light components.
    #[must_use]
    pub const fn opaque(r: f32, g: f32, b: f32) -> Self {
        Self::new(r, g, b, 1.0)
    }

    /// Blends toward another color in linear light.
    ///
    /// `amount` clamps to `[0, 1]`, and the result is opaque.
    #[must_use]
    pub fn mix(self, other: Self, amount: f32) -> Self {
        let t = amount.clamp(0.0, 1.0);

        Self::opaque(
            math::lerp(self.r, other.r, t),
            math::lerp(self.g, other.g, t),
            math::lerp(self.b, other.b, t),
        )
    }

    /// Multiplies every RGB component by a factor and preserves alpha.
    #[must_use]
    pub fn scaled(self, factor: f32) -> Self {
        Self::new(self.r * factor, self.g * factor, self.b * factor, self.a)
    }
}

/// An 8-bit sRGB pixel with forced opaque alpha.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba8 {
    /// Encoded red channel.
    pub r: u8,
    /// Encoded green channel.
    pub g: u8,
    /// Encoded blue channel.
    pub b: u8,
    /// Forced opaque alpha channel.
    pub a: u8,
}

impl Rgba8 {
    /// Creates an 8-bit pixel from four channel values.
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Returns the channels as an array in RGBA order.
    #[must_use]
    pub const fn to_array(self) -> [u8; 4] {
        [self.r, self.g, self.b, self.a]
    }

    /// Writes this pixel into the first four bytes of a slice.
    ///
    /// Returns `false` when the slice holds fewer than four bytes.
    #[must_use]
    pub fn write_to(self, pixel: &mut [u8]) -> bool {
        if pixel.len() < 4 {
            return false;
        }

        for (slot, value) in pixel.iter_mut().zip(self.to_array()) {
            *slot = value;
        }
        true
    }
}

/// Encodes one linear-light component with the sRGB transfer function.
#[expect(
    clippy::suboptimal_flops,
    reason = "fixed multiply order avoids target-dependent fused operations"
)]
#[must_use]
pub fn linear_to_srgb(value: f32) -> f32 {
    let clamped = value.clamp(0.0, 1.0);
    if clamped.is_nan() {
        return 0.0;
    }

    if clamped <= SRGB_THRESHOLD {
        SRGB_SLOPE * clamped
    } else {
        (SRGB_SCALE * libm::powf(clamped, SRGB_INVERSE_EXPONENT)) - SRGB_OFFSET
    }
}

/// Decodes one sRGB-encoded component back to linear light.
#[must_use]
pub fn srgb_to_linear(value: f32) -> f32 {
    let clamped = value.clamp(0.0, 1.0);
    if clamped.is_nan() {
        return 0.0;
    }

    if clamped <= SRGB_SLOPE * SRGB_THRESHOLD {
        clamped / SRGB_SLOPE
    } else {
        libm::powf((clamped + SRGB_OFFSET) / SRGB_SCALE, SRGB_EXPONENT)
    }
}

/// Returns the normalized Bayer threshold at one pixel coordinate.
#[must_use]
pub fn bayer_threshold(x: u32, y: u32) -> f32 {
    let index = (y & 7).wrapping_mul(8).wrapping_add(x & 7);
    let index = usize::try_from(index).unwrap_or(0);
    let level = BAYER_8X8.get(index).copied().unwrap_or(0);

    (f32_from_u8(level) + 0.5) / 64.0
}

/// Returns the deterministic dither offset for one pixel in one channel.
#[must_use]
pub fn dither_offset(x: u32, y: u32) -> f32 {
    (bayer_threshold(x, y) - 0.5) / BYTE_MAX
}

/// Encodes and quantizes one channel with the ordered dither applied once.
#[must_use]
pub fn quantize_channel(value: f32, x: u32, y: u32) -> u8 {
    quantize_channel_with_offset(value, dither_offset(x, y))
}

fn quantize_channel_with_offset(value: f32, offset: f32) -> u8 {
    let encoded = linear_to_srgb(value);
    let dithered = encoded + offset;
    let scaled = (dithered.clamp(0.0, 1.0) * BYTE_MAX).round();

    cast::<f32, u8>(scaled).unwrap_or(0)
}

/// Encodes a linear color into one opaque 8-bit pixel.
#[must_use]
pub fn to_rgba8(color: LinearRgba, x: u32, y: u32) -> Rgba8 {
    let offset = dither_offset(x, y);

    Rgba8::new(
        quantize_channel_with_offset(color.r, offset),
        quantize_channel_with_offset(color.g, offset),
        quantize_channel_with_offset(color.b, offset),
        255,
    )
}

fn f32_from_u8(value: u8) -> f32 {
    math::f32_from_u32(u32::from(value))
}

#[cfg(test)]
mod tests;
