//! Shared two-stop semantic palettes.
//!
//! Generators map one normalized scalar between two linear colors and mix a separate accent over structural layers such as borders or lines.
//! The pair clamps its input and always returns an opaque color.

use crate::algorithms::color::LinearRgba;

/// A two-stop linear-light palette.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorPair {
    /// Color at the low end of the scalar range.
    pub low: LinearRgba,
    /// Color at the high end of the scalar range.
    pub high: LinearRgba,
}

impl ColorPair {
    /// Creates a pair from its low and high colors.
    #[must_use]
    pub const fn new(low: LinearRgba, high: LinearRgba) -> Self {
        Self { low, high }
    }

    /// Interpolates between the low and high colors in linear light.
    ///
    /// Amounts outside `[0, 1]` clamp, and the result is opaque.
    #[must_use]
    pub fn mix(self, amount: f32) -> LinearRgba {
        self.low.mix(self.high, amount)
    }
}

#[cfg(test)]
mod tests;
