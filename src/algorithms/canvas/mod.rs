//! The RGBA8 canvas with checked pixel access and row parallelism.
//!
//! The crate denies slice indexing, so the canvas exposes checked accessors and row slices instead of raw indices.
//! Algorithms write pixels through a row closure, which keeps cancellation checks and parallel scheduling close to the pixel work.

use std::sync::atomic::{AtomicBool, Ordering};

use rayon::prelude::*;

use crate::algorithms::algorithm::RenderOutcome;
use crate::algorithms::color::{self, LinearRgba, Rgba8};

const PIXEL_BYTES: usize = 4;

/// The outcome of one row of pixel work.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowOutcome {
    /// The row completed and later rows should run.
    Continue,
    /// The row stopped early and no later rows should be scheduled.
    Cancel,
}

/// One RGBA8 image buffer with checked access.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Canvas {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl Canvas {
    /// Allocates a zeroed canvas of the requested size.
    ///
    /// Returns `None` for an empty or overflowing size, or when the buffer cannot be reserved.
    #[must_use]
    pub fn try_new(width: u32, height: u32) -> Option<Self> {
        let pixel_count = usize::try_from(width)
            .ok()?
            .checked_mul(usize::try_from(height).ok()?)?;
        let byte_count = pixel_count.checked_mul(PIXEL_BYTES)?;
        if byte_count == 0 {
            return None;
        }

        let mut pixels = Vec::new();
        pixels.try_reserve_exact(byte_count).ok()?;
        pixels.resize(byte_count, 0);

        Some(Self {
            width,
            height,
            pixels,
        })
    }

    /// Returns the image width in pixels.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// Returns the image height in pixels.
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// Returns the RGBA bytes for display or encoding.
    #[must_use]
    pub fn as_rgba(&self) -> &[u8] {
        &self.pixels
    }

    /// Consumes the canvas and returns its RGBA bytes.
    #[must_use]
    pub fn into_rgba(self) -> Vec<u8> {
        self.pixels
    }

    /// Fills every pixel with one opaque color.
    pub fn fill(&mut self, color: Rgba8) {
        let channels = color.to_array();
        for pixel in self.pixels.as_chunks_mut::<PIXEL_BYTES>().0 {
            for (slot, value) in pixel.iter_mut().zip(channels) {
                *slot = value;
            }
        }
    }

    /// Writes one encoded pixel and reports whether the coordinate was inside the image.
    #[must_use]
    pub fn set(&mut self, x: u32, y: u32, color: Rgba8) -> bool {
        let Some(offset) = self.byte_offset(x, y) else {
            return false;
        };
        let Some(end) = offset.checked_add(PIXEL_BYTES) else {
            return false;
        };

        match self.pixels.get_mut(offset..end) {
            Some(pixel) => color.write_to(pixel),
            None => false,
        }
    }

    /// Encodes and writes one linear color, forcing opaque alpha.
    ///
    /// Returns whether the coordinate was inside the image.
    #[must_use]
    pub fn set_linear(&mut self, x: u32, y: u32, color: LinearRgba) -> bool {
        self.set(x, y, color::to_rgba8(color, x, y))
    }

    /// Reads one pixel, or `None` when the coordinate is outside the image.
    #[must_use]
    pub fn get(&self, x: u32, y: u32) -> Option<Rgba8> {
        let offset = self.byte_offset(x, y)?;
        let end = offset.checked_add(PIXEL_BYTES)?;
        let pixel = self.pixels.get(offset..end)?;
        let mut channels = pixel.iter().copied();

        Some(Rgba8::new(
            channels.next()?,
            channels.next()?,
            channels.next()?,
            channels.next()?,
        ))
    }

    /// Iterates rows with their vertical index.
    pub fn rows_mut(&mut self) -> impl Iterator<Item = (u32, &mut [u8])> {
        let row_bytes = usize::try_from(self.width)
            .unwrap_or(0)
            .checked_mul(PIXEL_BYTES)
            .unwrap_or(1)
            .max(1);

        self.pixels
            .chunks_mut(row_bytes)
            .enumerate()
            .map(|(index, row): (usize, &mut [u8])| (u32::try_from(index).unwrap_or(0), row))
    }

    /// Runs row work on the current rayon pool and reports cancellation.
    ///
    /// Callers must invoke the render inside `pool.install(|| ...)` for the intended pool. A bare call uses rayon's global pool.
    /// The work stops scheduling new rows after one row returns [`RowOutcome::Cancel`] and lets in-flight rows finish.
    pub fn map_rows_parallel<F>(&mut self, work: F) -> RenderOutcome
    where
        F: Fn(u32, &mut [u8]) -> RowOutcome + Send + Sync,
    {
        let Some(row_bytes) = usize::try_from(self.width)
            .ok()
            .and_then(|width| width.checked_mul(PIXEL_BYTES))
        else {
            return RenderOutcome::Cancelled;
        };
        if row_bytes == 0 {
            return RenderOutcome::Completed;
        }

        let cancelled = AtomicBool::new(false);
        let run = self
            .pixels
            .par_chunks_mut(row_bytes)
            .enumerate()
            .try_for_each(|(index, row)| {
                if cancelled.load(Ordering::Acquire) {
                    return Err(());
                }

                match work(u32::try_from(index).unwrap_or(0), row) {
                    RowOutcome::Continue => Ok(()),
                    RowOutcome::Cancel => {
                        cancelled.store(true, Ordering::Release);
                        Err(())
                    }
                }
            });

        if run.is_err() {
            RenderOutcome::Cancelled
        } else {
            RenderOutcome::Completed
        }
    }

    fn byte_offset(&self, x: u32, y: u32) -> Option<usize> {
        if x >= self.width || y >= self.height {
            return None;
        }

        let row = usize::try_from(y)
            .ok()?
            .checked_mul(usize::try_from(self.width).ok()?)?;
        let pixel = row.checked_add(usize::try_from(x).ok()?)?;
        pixel.checked_mul(PIXEL_BYTES)
    }
}

#[cfg(test)]
mod tests;
