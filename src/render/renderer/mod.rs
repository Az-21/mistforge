//! The renderer seam between normalized requests and pixel backends.
//!
//! A [`Renderer`] executes one [`RenderRequest`] and returns pixels ready for display or encoding.
//! The trait isolates scheduling from execution so a future backend can replace the CPU implementation without changing the algorithm contract.

use thiserror::Error;

use crate::algorithms::algorithm::AlgorithmIdentifier;
use crate::algorithms::cancel_token::CancelToken;
use crate::algorithms::render_request::{PixelSize, RenderRequest};

/// One rendered RGBA8 image.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenderedImage {
    /// The image size in physical pixels.
    pub size: PixelSize,
    /// The RGBA8 buffer in row-major order.
    pub rgba: Vec<u8>,
}

impl RenderedImage {
    /// Builds a rendered image from its size and RGBA buffer.
    #[must_use]
    pub fn new(size: PixelSize, rgba: Vec<u8>) -> Self {
        Self { size, rgba }
    }
}

/// The result of one render job.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenderResult {
    /// The render completed with an owned buffer.
    Completed(RenderedImage),
    /// Cancellation stopped the render before it finished.
    Cancelled,
}

/// Failures reported by a renderer before or after pixel work.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum RenderError {
    /// The request named an algorithm that is not registered.
    #[error("unknown algorithm identifier {identifier}")]
    UnknownAlgorithm {
        /// The identifier that failed to resolve.
        identifier: AlgorithmIdentifier,
    },
    /// The requested size is empty or too large to allocate.
    #[error("invalid render size {size:?}")]
    InvalidSize {
        /// The rejected size.
        size: PixelSize,
    },
    /// A backend returned a buffer whose length does not match the request.
    #[error("buffer length mismatch: expected {expected} bytes, received {actual}")]
    BufferMismatch {
        /// The expected RGBA byte count.
        expected: usize,
        /// The byte count the backend produced.
        actual: usize,
    },
}

/// Executes a render request and returns pixels ready for display or encoding.
pub trait Renderer: Send + Sync {
    /// Renders one request, honoring cooperative cancellation.
    ///
    /// # Errors
    ///
    /// Returns [`RenderError`] for an unknown algorithm, an invalid size, or a backend buffer that does not match the requested size.
    fn render(
        &self,
        request: &RenderRequest,
        cancel: &CancelToken,
    ) -> Result<RenderResult, RenderError>;
}

#[cfg(test)]
mod tests;
