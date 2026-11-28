//! Export rules, resolution presets, and the single-variation export request.
//!
//! Previews derive their pixel size and normalized domain from the exact export size, so every resolution rule lives here instead of in the interface.
//! An export always targets one variation, and the request keeps the editable base seed and zero-based tile index beside the derived tile seed.

use std::fmt;
use std::path::PathBuf;

use crate::algorithms::algorithm::AlgorithmIdentifier;
use crate::algorithms::hash;
use crate::algorithms::parameters::ParameterSet;
use crate::algorithms::render_request::{DomainExtent, PixelSize, RenderRequest};

/// The smallest allowed custom export edge.
pub const MIN_CUSTOM_EDGE: u32 = 256;
/// The largest allowed custom export edge.
pub const MAX_CUSTOM_EDGE: u32 = 8192;

/// The named wallpaper resolutions offered by the export panel.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ResolutionPreset {
    /// 1920 by 1080 pixels, 16:9 landscape.
    FullHd,
    /// 2560 by 1440 pixels, 16:9 landscape.
    QuadHd,
    /// 3440 by 1440 pixels, 21:9 ultrawide.
    UltraWideQuadHd,
    /// 3840 by 2160 pixels, 16:9 landscape.
    UltraHd,
    /// 1080 by 1920 pixels, 9:16 portrait.
    PortraitFullHd,
}

impl ResolutionPreset {
    /// Every preset in display order.
    pub const ALL: [Self; 5] = [
        Self::FullHd,
        Self::QuadHd,
        Self::UltraWideQuadHd,
        Self::UltraHd,
        Self::PortraitFullHd,
    ];

    /// Returns the human-readable label shown in the preset selector.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::FullHd => "1920 x 1080",
            Self::QuadHd => "2560 x 1440",
            Self::UltraWideQuadHd => "3440 x 1440",
            Self::UltraHd => "3840 x 2160",
            Self::PortraitFullHd => "1080 x 1920",
        }
    }

    /// Returns the exact preset size.
    #[must_use]
    pub const fn size(self) -> PixelSize {
        match self {
            Self::FullHd => PixelSize::new(1920, 1080),
            Self::QuadHd => PixelSize::new(2560, 1440),
            Self::UltraWideQuadHd => PixelSize::new(3440, 1440),
            Self::UltraHd => PixelSize::new(3840, 2160),
            Self::PortraitFullHd => PixelSize::new(1080, 1920),
        }
    }
}

impl fmt::Display for ResolutionPreset {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.label())
    }
}

/// A positive aspect ratio reduced to its smallest whole numbers.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AspectRatio {
    horizontal: u32,
    vertical: u32,
}

impl AspectRatio {
    /// Reduces a pixel size to its exact aspect ratio.
    ///
    /// An empty size has no meaningful ratio, so it maps to one-to-one and callers that build previews reject empty sizes first.
    #[must_use]
    pub fn from_size(size: PixelSize) -> Self {
        let divisor = greatest_common_divisor(size.width, size.height);
        if divisor == 0 {
            return Self {
                horizontal: 1,
                vertical: 1,
            };
        }

        Self {
            horizontal: size.width.checked_div(divisor).unwrap_or(1),
            vertical: size.height.checked_div(divisor).unwrap_or(1),
        }
    }

    /// Returns the reduced horizontal component.
    #[must_use]
    pub const fn horizontal(self) -> u32 {
        self.horizontal
    }

    /// Returns the reduced vertical component.
    #[must_use]
    pub const fn vertical(self) -> u32 {
        self.vertical
    }
}

/// The selected export resolution, either a named preset or a validated custom size.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Resolution {
    /// One of the named wallpaper presets.
    Preset(ResolutionPreset),
    /// A custom size already clamped to the supported range.
    Custom(PixelSize),
}

impl Resolution {
    /// Builds a resolution from a named preset.
    #[must_use]
    pub const fn preset(preset: ResolutionPreset) -> Self {
        Self::Preset(preset)
    }

    /// Validates and clamps a custom size.
    ///
    /// A zero edge is rejected. Any other edge is clamped to [`MIN_CUSTOM_EDGE`] through [`MAX_CUSTOM_EDGE`].
    ///
    /// # Errors
    ///
    /// Returns [`ResolutionError::ZeroEdge`] when either dimension is zero.
    pub fn try_custom(width: u32, height: u32) -> Result<Self, ResolutionError> {
        if width == 0 || height == 0 {
            return Err(ResolutionError::ZeroEdge);
        }

        Ok(Self::Custom(PixelSize::new(
            width.clamp(MIN_CUSTOM_EDGE, MAX_CUSTOM_EDGE),
            height.clamp(MIN_CUSTOM_EDGE, MAX_CUSTOM_EDGE),
        )))
    }

    /// Returns the exact export size.
    #[must_use]
    pub const fn size(self) -> PixelSize {
        match self {
            Self::Preset(preset) => preset.size(),
            Self::Custom(size) => size,
        }
    }

    /// Returns the exact aspect ratio of the export size.
    #[must_use]
    pub fn aspect_ratio(self) -> AspectRatio {
        AspectRatio::from_size(self.size())
    }

    /// Derives the normalized domain from the exact export size.
    #[must_use]
    pub fn domain(self) -> DomainExtent {
        DomainExtent::from_export_size(self.size())
    }

    /// Reports whether this resolution is a custom size.
    #[must_use]
    pub const fn is_custom(self) -> bool {
        matches!(self, Self::Custom(_))
    }
}

impl Default for Resolution {
    fn default() -> Self {
        Self::Preset(ResolutionPreset::FullHd)
    }
}

fn greatest_common_divisor(mut left: u32, mut right: u32) -> u32 {
    while right != 0 {
        let remainder = left.checked_rem(right).unwrap_or(0);
        left = right;
        right = remainder;
    }

    left
}

/// Failures reported while validating a custom resolution.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ResolutionError {
    /// One edge was zero, which cannot name a wallpaper size.
    #[error("custom resolution edges must be nonzero")]
    ZeroEdge,
}

/// The file format written by an export.
///
/// The first release writes PNG only. The enum remains a separate control so a later format changes the writer and the panel rather than the request.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ExportFormat {
    /// A PNG image with embedded replay metadata.
    #[default]
    Png,
}

impl ExportFormat {
    /// Returns the short uppercase label shown in the export panel.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Png => "PNG",
        }
    }
}

/// The resolution, destination folder, and format selected for export.
#[non_exhaustive]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExportRules {
    /// The exact export resolution.
    pub resolution: Resolution,
    /// The destination folder chosen by the user, or `None` when none resolved.
    pub directory: Option<PathBuf>,
    /// The selected output format.
    pub format: ExportFormat,
}

impl ExportRules {
    /// Creates rules with the given resolution and destination.
    #[must_use]
    pub fn new(resolution: Resolution, directory: Option<PathBuf>) -> Self {
        Self {
            resolution,
            directory,
            format: ExportFormat::Png,
        }
    }

    /// Builds the request for one zero-based variation.
    ///
    /// Returns `None` when the resolution is empty or the tile index does not fit a `u32`.
    #[must_use]
    pub fn request(
        &self,
        algorithm: AlgorithmIdentifier,
        base_seed: u64,
        tile_index: usize,
        parameters: &ParameterSet,
    ) -> Option<ExportRequest> {
        ExportRequest::for_tile(
            algorithm,
            base_seed,
            tile_index,
            parameters,
            self.resolution,
        )
    }
}

/// One selected variation rendered at full export resolution.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq)]
pub struct ExportRequest {
    /// The full-resolution render description, including the derived tile seed.
    pub render: RenderRequest,
    /// The editable base seed recorded for replay.
    pub base_seed: u64,
    /// The zero-based grid index recorded for replay.
    pub tile_index: u32,
}

impl ExportRequest {
    /// Builds a full-resolution request for one zero-based variation.
    ///
    /// The render seed derives from [`hash::variation_seed`], and the domain derives from the exact export size.
    /// Returns `None` when the index does not fit a `u32` or the size is empty.
    #[must_use]
    pub fn for_tile(
        algorithm: AlgorithmIdentifier,
        base_seed: u64,
        tile_index: usize,
        parameters: &ParameterSet,
        resolution: Resolution,
    ) -> Option<Self> {
        let tile_index = u32::try_from(tile_index).ok()?;
        let size = resolution.size();
        if size.is_empty() {
            return None;
        }

        let render = RenderRequest::new(
            algorithm,
            hash::variation_seed(base_seed, tile_index),
            size,
            DomainExtent::from_export_size(size),
            parameters.clone(),
        );

        Some(Self {
            render,
            base_seed,
            tile_index,
        })
    }
}

#[cfg(test)]
mod tests;
