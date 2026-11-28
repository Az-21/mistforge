//! Stable parameter keys used by algorithm declarations and typed lookups.
//!
//! Algorithms address parameters through typed constants rather than runtime strings.
//! The constants in [`keys`] are shared so a declaration and its render code reference the same key, which makes a mismatch a single edit site.

use std::fmt;

/// A stable identifier for one algorithm parameter.
///
/// Keys compare by their static name and never allocate.
/// The name appears in export metadata, so it must stay stable once an algorithm ships.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ParameterKey(&'static str);

impl ParameterKey {
    /// Creates a key from a static parameter name.
    #[must_use]
    pub const fn new(name: &'static str) -> Self {
        Self(name)
    }

    /// Returns the static parameter name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

impl fmt::Display for ParameterKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

/// Parameter key constants shared by the shipped algorithms.
pub mod keys {
    use super::ParameterKey;

    /// Spatial frequency in cycles per shorter-edge unit.
    pub const FREQUENCY: ParameterKey = ParameterKey::new("frequency");
    /// Number of frequency bands in a fractal sum.
    pub const OCTAVES: ParameterKey = ParameterKey::new("octaves");
    /// Frequency multiplier between adjacent bands.
    pub const LACUNARITY: ParameterKey = ParameterKey::new("lacunarity");
    /// Amplitude multiplier between adjacent bands.
    pub const GAIN: ParameterKey = ParameterKey::new("gain");
    /// Warp displacement as a fraction of the shorter edge.
    pub const WARP_STRENGTH: ParameterKey = ParameterKey::new("warp-strength");
    /// Number of warp passes applied before the final field.
    pub const WARP_PASSES: ParameterKey = ParameterKey::new("warp-passes");
    /// Primary semantic color, such as ground, paper, or valley.
    pub const PRIMARY: ParameterKey = ParameterKey::new("primary");
    /// Secondary semantic color, such as highland, ink, or crest.
    pub const SECONDARY: ParameterKey = ParameterKey::new("secondary");
    /// Accent semantic color, such as a border or contour line.
    pub const ACCENT: ParameterKey = ParameterKey::new("accent");
    /// Voronoi cells per shorter-edge unit.
    pub const CELL_DENSITY: ParameterKey = ParameterKey::new("cell-density");
    /// Maximum site displacement within its Voronoi cell.
    pub const JITTER: ParameterKey = ParameterKey::new("jitter");
    /// Voronoi cell border thickness measured in cell units.
    pub const EDGE_WIDTH: ParameterKey = ParameterKey::new("edge-width");
    /// Contour interval as a fraction of the field range.
    pub const LINE_SPACING: ParameterKey = ParameterKey::new("line-spacing");
    /// Contour line width as a fraction of the shorter edge.
    pub const LINE_WIDTH: ParameterKey = ParameterKey::new("line-width");
    /// Tiling cells across the shorter edge.
    pub const TILE_DENSITY: ParameterKey = ParameterKey::new("tile-density");
    /// Rotation of a halftone screen in degrees.
    pub const SCREEN_ANGLE: ParameterKey = ParameterKey::new("screen-angle");
    /// Dot radius as a fraction of the screen cell.
    pub const DOT_SCALE: ParameterKey = ParameterKey::new("dot-scale");
    /// Swaps the foreground and background tones.
    pub const INVERT: ParameterKey = ParameterKey::new("invert");
}

#[cfg(test)]
mod tests;
