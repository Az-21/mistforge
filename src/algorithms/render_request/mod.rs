//! Render request data shared by scheduling, tests, and future backends.
//!
//! The domain extent always derives from the exact export size, never from rounded preview pixels, so every preview samples the export domain.

use serde::Serialize;

use crate::algorithms::algorithm::AlgorithmIdentifier;
use crate::algorithms::parameters::ParameterSet;

/// Requested image size in physical pixels.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct PixelSize {
    /// The image width in pixels.
    pub width: u32,
    /// The image height in pixels.
    pub height: u32,
}

impl PixelSize {
    /// Creates a pixel size from its two dimensions.
    #[must_use]
    pub const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }

    /// Reports whether either dimension is zero.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// Returns the RGBA buffer length, or `None` when the size is empty or overflows.
    #[must_use]
    pub fn buffer_len(self) -> Option<usize> {
        let pixels = usize::try_from(self.width)
            .ok()?
            .checked_mul(usize::try_from(self.height).ok()?)?;
        pixels.checked_mul(4)
    }
}

/// Total visible normalized domain measured in shorter-edge units.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct DomainExtent {
    /// The full horizontal normalized span.
    pub width: f64,
    /// The full vertical normalized span.
    pub height: f64,
}

impl DomainExtent {
    /// Builds the extent from the exact export size, never from rounded preview pixels.
    #[must_use]
    pub fn from_export_size(size: PixelSize) -> Self {
        let shorter = size.width.min(size.height);
        if shorter == 0 {
            return Self {
                width: 0.0,
                height: 0.0,
            };
        }

        Self {
            width: f64::from(size.width) / f64::from(shorter),
            height: f64::from(size.height) / f64::from(shorter),
        }
    }
}

/// Everything an algorithm needs to produce an image.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RenderRequest {
    /// The generator to invoke.
    pub algorithm: AlgorithmIdentifier,
    /// Tile seed derived from the editable base seed and zero-based tile index.
    pub seed: u64,
    /// Requested image size in physical pixels.
    pub size: PixelSize,
    /// Domain derived from the exact export aspect ratio, not rounded preview pixels.
    pub domain: DomainExtent,
    /// Typed parameter values in declaration order.
    pub parameters: ParameterSet,
}

impl RenderRequest {
    /// Builds a complete render request from its five fields.
    #[must_use]
    pub fn new(
        algorithm: AlgorithmIdentifier,
        seed: u64,
        size: PixelSize,
        domain: DomainExtent,
        parameters: ParameterSet,
    ) -> Self {
        Self {
            algorithm,
            seed,
            size,
            domain,
            parameters,
        }
    }
}

#[cfg(test)]
mod tests;
