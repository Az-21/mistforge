//! The compile-time algorithm registry and its deterministic lookup.

use crate::algorithms::algorithm::{Algorithm, AlgorithmIdentifier};
use crate::algorithms::contour_lines::ContourLines;
use crate::algorithms::domain_warp::DomainWarp;
use crate::algorithms::halftone_screen::HalftoneScreen;
use crate::algorithms::ridged_fractal::RidgedFractal;
use crate::algorithms::truchet_tiles::TruchetTiles;
use crate::algorithms::voronoi_cells::VoronoiCells;

static ALGORITHMS: &[&dyn Algorithm] = &[
    &RidgedFractal,
    &DomainWarp,
    &VoronoiCells,
    &ContourLines,
    &TruchetTiles,
    &HalftoneScreen,
];

/// Returns every registered algorithm in display order.
#[must_use]
pub fn algorithms() -> &'static [&'static dyn Algorithm] {
    ALGORITHMS
}

/// Finds a registered algorithm by its stable identifier.
#[must_use]
pub fn find(identifier: AlgorithmIdentifier) -> Option<&'static dyn Algorithm> {
    ALGORITHMS
        .iter()
        .find(|algorithm| algorithm.identifier() == identifier)
        .copied()
}

#[cfg(test)]
mod tests;
