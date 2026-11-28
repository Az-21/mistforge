//! The single source of truth for algorithm selection, seeds, parameters, and export rules.
//!
//! Every mutation goes through a method so the shell, grid, and parameter editor never hold mutable copies of application state.
//! Preview scheduling reads this state and never writes it.

use std::array;

use crate::algorithms::algorithm::{Algorithm, AlgorithmIdentifier};
use crate::algorithms::hash;
use crate::algorithms::parameter_key::ParameterKey;
use crate::algorithms::parameters::{ParameterSet, ParameterValue};
use crate::algorithms::registry;
use crate::algorithms::render_request::{DomainExtent, PixelSize};
use crate::export::export_rules::Resolution;

/// The number of seed variations shown in the grid.
pub const VARIATION_COUNT: usize = 9;

/// How edits trigger preview rendering.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RefreshMode {
    /// Edits render after a short debounce.
    #[default]
    Auto,
    /// Edits wait for an explicit refresh, reroll, or algorithm selection.
    Manual,
}

impl RefreshMode {
    /// Returns the opposite refresh mode.
    #[must_use]
    pub const fn toggled(self) -> Self {
        match self {
            Self::Auto => Self::Manual,
            Self::Manual => Self::Auto,
        }
    }

    /// Reports whether automatic edits schedule renders.
    #[must_use]
    pub const fn is_auto(self) -> bool {
        matches!(self, Self::Auto)
    }
}

/// The application state shared by every panel in the shell.
#[derive(Clone, Debug, PartialEq)]
pub struct AppState {
    algorithm: AlgorithmIdentifier,
    base_seed: u64,
    parameters: ParameterSet,
    selected_tile: Option<usize>,
    refresh_mode: RefreshMode,
    resolution: Resolution,
    status: String,
}

impl AppState {
    /// Creates state for the first registered algorithm.
    #[must_use]
    pub fn new(base_seed: u64, resolution: Resolution) -> Self {
        let algorithm = registry::algorithms().first().copied();

        match algorithm {
            Some(algorithm) => Self {
                algorithm: algorithm.identifier(),
                base_seed,
                parameters: ParameterSet::with_defaults(algorithm.parameters()),
                selected_tile: None,
                refresh_mode: RefreshMode::Auto,
                resolution,
                status: String::new(),
            },
            None => Self {
                algorithm: AlgorithmIdentifier::new("ridged-fractal"),
                base_seed,
                parameters: ParameterSet::with_defaults(&[]),
                selected_tile: None,
                refresh_mode: RefreshMode::Auto,
                resolution,
                status: "No algorithms are registered".to_owned(),
            },
        }
    }

    /// Returns the selected algorithm identifier.
    #[must_use]
    pub const fn selected_algorithm(&self) -> AlgorithmIdentifier {
        self.algorithm
    }

    /// Resolves the selected algorithm, or `None` when the registry no longer contains it.
    #[must_use]
    pub fn algorithm(&self) -> Option<&'static dyn Algorithm> {
        registry::find(self.algorithm)
    }

    /// Selects an algorithm and restores every default parameter.
    ///
    /// Returns `false` and keeps the previous selection when the identifier is not registered.
    pub fn select_algorithm(&mut self, identifier: AlgorithmIdentifier) -> bool {
        let Some(algorithm) = registry::find(identifier) else {
            return false;
        };

        self.algorithm = identifier;
        self.parameters = ParameterSet::with_defaults(algorithm.parameters());
        true
    }

    /// Returns the editable base seed.
    #[must_use]
    pub const fn base_seed(&self) -> u64 {
        self.base_seed
    }

    /// Commits a base seed typed by the user.
    pub const fn commit_base_seed(&mut self, seed: u64) {
        self.base_seed = seed;
    }

    /// Stores a rerolled base seed as a plain value.
    pub const fn reroll(&mut self, seed: u64) {
        self.base_seed = seed;
    }

    /// Returns the derived seed for one zero-based tile.
    #[must_use]
    pub fn derived_seed(&self, tile_index: usize) -> Option<u64> {
        let index = u32::try_from(tile_index).ok()?;
        if usize::try_from(index).ok()? >= VARIATION_COUNT {
            return None;
        }

        Some(hash::variation_seed(self.base_seed, index))
    }

    /// Returns every derived tile seed in grid order.
    #[must_use]
    pub fn derived_seeds(&self) -> [u64; VARIATION_COUNT] {
        array::from_fn(|index| {
            u32::try_from(index)
                .ok()
                .map_or(0, |index| hash::variation_seed(self.base_seed, index))
        })
    }

    /// Returns the current parameter values in declaration order.
    #[must_use]
    pub const fn parameters(&self) -> &ParameterSet {
        &self.parameters
    }

    /// Replaces the parameter values after sanitizing them against the selected algorithm.
    ///
    /// Returns `false` when the selected algorithm is missing.
    pub fn set_parameters(&mut self, parameters: &ParameterSet) -> bool {
        let Some(algorithm) = self.algorithm() else {
            return false;
        };

        self.parameters = parameters.sanitized(algorithm.parameters());
        true
    }

    /// Replaces one parameter value after sanitizing it.
    pub fn set_parameter(&mut self, key: ParameterKey, value: ParameterValue) -> bool {
        self.parameters.set_value(key, value)
    }

    /// Restores every declared default for the selected algorithm.
    ///
    /// Returns `false` when the selected algorithm is missing.
    pub fn reset_parameters(&mut self) -> bool {
        let Some(algorithm) = self.algorithm() else {
            return false;
        };

        self.parameters = ParameterSet::with_defaults(algorithm.parameters());
        true
    }

    /// Returns the selected zero-based tile, or `None` when no variation is selected.
    #[must_use]
    pub const fn selected_tile(&self) -> Option<usize> {
        self.selected_tile
    }

    /// Selects one tile or clears the selection.
    ///
    /// Returns `false` and keeps the previous selection when the index is outside the grid.
    pub fn select_tile(&mut self, tile_index: Option<usize>) -> bool {
        match tile_index {
            Some(index) if index < VARIATION_COUNT => {
                self.selected_tile = Some(index);
                true
            }
            Some(_) => false,
            None => {
                self.selected_tile = None;
                true
            }
        }
    }

    /// Returns the current preview refresh mode.
    #[must_use]
    pub const fn refresh_mode(&self) -> RefreshMode {
        self.refresh_mode
    }

    /// Replaces the refresh mode.
    pub const fn set_refresh_mode(&mut self, mode: RefreshMode) {
        self.refresh_mode = mode;
    }

    /// Returns the selected export resolution.
    #[must_use]
    pub const fn resolution(&self) -> Resolution {
        self.resolution
    }

    /// Replaces the export resolution.
    pub const fn set_resolution(&mut self, resolution: Resolution) {
        self.resolution = resolution;
    }

    /// Returns the exact export size.
    #[must_use]
    pub const fn export_size(&self) -> PixelSize {
        self.resolution.size()
    }

    /// Returns the normalized domain derived from the export size.
    #[must_use]
    pub fn domain(&self) -> DomainExtent {
        self.resolution.domain()
    }

    /// Returns the status text shown in the bottom bar.
    #[must_use]
    pub fn status(&self) -> &str {
        &self.status
    }

    /// Replaces the status text.
    pub fn set_status(&mut self, status: impl Into<String>) {
        self.status = status.into();
    }
}

#[cfg(test)]
mod tests;
