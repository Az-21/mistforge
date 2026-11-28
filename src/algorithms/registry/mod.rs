//! The compile-time algorithm registry and its deterministic lookup.

use crate::algorithms::algorithm::{Algorithm, AlgorithmIdentifier};
use crate::algorithms::domain_warp::DomainWarp;
use crate::algorithms::noise_field::NoiseField;
use crate::algorithms::ridged_fractal::RidgedFractal;

static ALGORITHMS: &[&dyn Algorithm] = &[&NoiseField, &RidgedFractal, &DomainWarp];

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
