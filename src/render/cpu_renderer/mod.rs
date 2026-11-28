//! The CPU renderer that drives registered algorithms through the canvas.
//!
//! The renderer resolves the algorithm, allocates one canvas, and maps the algorithm outcome to a completed image or a cancelled job.
//! Row parallelism comes from the caller's rayon pool, so the scheduler controls which pool executes the work.

use crate::algorithms::algorithm::RenderOutcome;
use crate::algorithms::cancel_token::CancelToken;
use crate::algorithms::canvas::Canvas;
use crate::algorithms::registry;
use crate::algorithms::render_request::RenderRequest;
use crate::render::renderer::{RenderError, RenderResult, RenderedImage, Renderer};

/// The CPU renderer backed by the compile-time algorithm registry.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default)]
pub struct CpuRenderer;

impl CpuRenderer {
    /// Creates a CPU renderer.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl Renderer for CpuRenderer {
    fn render(
        &self,
        request: &RenderRequest,
        cancel: &CancelToken,
    ) -> Result<RenderResult, RenderError> {
        let algorithm = registry::find(request.algorithm).ok_or(RenderError::UnknownAlgorithm {
            identifier: request.algorithm,
        })?;

        if request.size.is_empty() {
            return Err(RenderError::InvalidSize { size: request.size });
        }

        let mut canvas = Canvas::try_new(request.size.width, request.size.height)
            .ok_or(RenderError::InvalidSize { size: request.size })?;

        if cancel.is_cancelled() {
            return Ok(RenderResult::Cancelled);
        }

        let outcome = algorithm.render(request, &mut canvas, cancel);
        if outcome == RenderOutcome::Cancelled {
            return Ok(RenderResult::Cancelled);
        }

        let rgba = canvas.into_rgba();
        let expected = request.size.buffer_len().unwrap_or(0);
        let actual = rgba.len();
        if expected != actual {
            return Err(RenderError::BufferMismatch { expected, actual });
        }

        Ok(RenderResult::Completed(RenderedImage {
            size: request.size,
            rgba,
        }))
    }
}

#[cfg(test)]
mod tests;
