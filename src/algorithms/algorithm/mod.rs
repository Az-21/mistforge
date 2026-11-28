//! The algorithm contract and its stable identifiers.
//!
//! An [`Algorithm`] is a deterministic wallpaper generator registered at compile time.
//! Implementations must return identical pixels for identical requests on the same build and machine, and must not read global random state, clocks, environment variables, or files.
//!
//! Determinism rules for every implementation:
//!
//! - All randomness comes from [`crate::algorithms::hash`] keyed by the request seed.
//! - Spatial parameters use shorter-edge normalized coordinates, never pixel space.
//! - Floating-point work uses `f32`, avoids `mul_add`, and never reassociates.
//! - No thread-local or global state influences output.
//! - Row order never changes results, so parallel rendering is safe.
//! - Cancellation is checked at least once per rendered row.

use std::fmt;

use serde::Serialize;

use crate::algorithms::cancel_token::CancelToken;
use crate::algorithms::canvas::Canvas;
use crate::algorithms::parameters::ParameterSpecification;
use crate::algorithms::render_request::RenderRequest;

/// Stable identifier used in filenames, registry lookups, and tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
pub struct AlgorithmIdentifier(&'static str);

impl AlgorithmIdentifier {
    /// Creates an identifier from a static name.
    #[must_use]
    pub const fn new(name: &'static str) -> Self {
        Self(name)
    }

    /// Returns the static identifier string.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

impl fmt::Display for AlgorithmIdentifier {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

/// The outcome of one algorithm render.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderOutcome {
    /// Every row completed.
    Completed,
    /// The render stopped because cancellation was requested.
    Cancelled,
}

/// A deterministic wallpaper generator registered at compile time.
pub trait Algorithm: Send + Sync {
    /// Returns the stable identifier used by the registry and export metadata.
    fn identifier(&self) -> AlgorithmIdentifier;

    /// Returns the human-readable name shown in the algorithm browser.
    fn name(&self) -> &'static str;

    /// Returns the one-line description shown under the algorithm list.
    fn description(&self) -> &'static str;

    /// Returns the declared parameters in stable declaration order.
    fn parameters(&self) -> &'static [ParameterSpecification];

    /// Renders the request into a caller-owned canvas.
    ///
    /// The implementation checks cancellation at least once per row and returns [`RenderOutcome::Cancelled`] when it stops early.
    fn render(
        &self,
        request: &RenderRequest,
        canvas: &mut Canvas,
        cancel: &CancelToken,
    ) -> RenderOutcome;
}

#[cfg(test)]
mod tests;
