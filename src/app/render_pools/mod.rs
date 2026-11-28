//! Dedicated rayon pools for preview and export work.
//!
//! Previews use the remaining cores, and exports use a small capped pool so a full-resolution render cannot starve the grid.
//! Callers must wrap every render in the intended pool's `install` method.

use std::num::NonZeroUsize;
use std::thread;

use rayon::ThreadPool;
use rayon::ThreadPoolBuilder;
use thiserror::Error;

/// The largest thread count assigned to the export pool.
pub const MAX_EXPORT_THREADS: usize = 2;

/// The dedicated preview and export rayon pools.
#[derive(Debug)]
pub struct RenderPools {
    preview: ThreadPool,
    export: ThreadPool,
}

impl RenderPools {
    /// Builds pools from the detected available parallelism.
    ///
    /// # Errors
    ///
    /// Returns [`RenderPoolError::Build`] when rayon cannot create either pool.
    pub fn new() -> Result<Self, RenderPoolError> {
        let available = thread::available_parallelism().map_or(4, NonZeroUsize::get);

        Self::with_thread_counts(
            preview_thread_count(available),
            export_thread_count(available),
        )
    }

    /// Builds pools with explicit thread counts.
    ///
    /// # Errors
    ///
    /// Returns [`RenderPoolError::ZeroThreads`] when either count is zero and [`RenderPoolError::Build`] when rayon rejects a pool.
    pub fn with_thread_counts(
        preview_threads: usize,
        export_threads: usize,
    ) -> Result<Self, RenderPoolError> {
        if preview_threads == 0 || export_threads == 0 {
            return Err(RenderPoolError::ZeroThreads);
        }

        let preview = build_pool("preview", preview_threads)?;
        let export = build_pool("export", export_threads)?;

        Ok(Self { preview, export })
    }

    /// Returns the preview pool.
    #[must_use]
    pub const fn preview(&self) -> &ThreadPool {
        &self.preview
    }

    /// Returns the export pool.
    #[must_use]
    pub const fn export(&self) -> &ThreadPool {
        &self.export
    }

    /// Returns the preview pool's thread count.
    #[must_use]
    pub fn preview_threads(&self) -> usize {
        self.preview.current_num_threads()
    }

    /// Returns the export pool's thread count.
    #[must_use]
    pub fn export_threads(&self) -> usize {
        self.export.current_num_threads()
    }
}

/// Returns the export thread count for an available core count.
#[must_use]
pub fn export_thread_count(available: usize) -> usize {
    let maximum = available.clamp(1, MAX_EXPORT_THREADS);
    let quarter = available / 4;

    quarter.clamp(1, maximum)
}

/// Returns the preview thread count for an available core count.
#[must_use]
pub fn preview_thread_count(available: usize) -> usize {
    available
        .saturating_sub(export_thread_count(available))
        .max(1)
}

fn build_pool(name: &'static str, threads: usize) -> Result<ThreadPool, RenderPoolError> {
    ThreadPoolBuilder::new()
        .num_threads(threads)
        .thread_name(move |index| format!("mistforge-{name}-{index}"))
        .build()
        .map_err(|source| RenderPoolError::Build { pool: name, source })
}

/// Failures reported while creating render pools.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum RenderPoolError {
    /// A pool needs at least one worker thread.
    #[error("a render pool needs at least one worker thread")]
    ZeroThreads,
    /// Rayon rejected the pool configuration.
    #[error("failed to build the {pool} render pool")]
    Build {
        /// The pool that failed to build.
        pool: &'static str,
        /// The underlying rayon failure.
        #[source]
        source: rayon::ThreadPoolBuildError,
    },
}

#[cfg(test)]
mod tests;
