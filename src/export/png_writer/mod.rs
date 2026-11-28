//! Streaming PNG encoding and atomic file claims.
//!
//! One full-resolution RGBA buffer feeds the encoder row by row through a row-sized RGB scratch buffer, so an export never allocates a second full-size image.
//! The encoder writes `{name}.png.part` first and claims the final name with a hard link, falling back to an exclusive create on filesystems without hard links.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Write as _};
use std::path::{Path, PathBuf};

use png::{BitDepth, ColorType, DeflateCompression, Filter};

use crate::algorithms::cancel_token::CancelToken;
use crate::algorithms::render_request::PixelSize;
use crate::export::export_metadata::{ExportMetadata, METADATA_KEYWORD};
use crate::export::export_rules::ExportRequest;
use crate::render::renderer::RenderedImage;

/// The extension appended to the temporary part file.
pub const PART_EXTENSION: &str = "png.part";

/// The outcome of one export action.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExportOutcome {
    /// The final file was claimed at the given path.
    Written {
        /// The final path, including any collision suffix.
        path: PathBuf,
    },
    /// Cancellation stopped the export before it claimed a final file.
    Cancelled,
}

/// Returns the filename recorded for one export request.
#[must_use]
pub fn file_name(request: &ExportRequest) -> String {
    format!(
        "{}.png",
        file_stem(
            request.render.algorithm.as_str(),
            request.base_seed,
            request.tile_index,
            request.render.size,
        )
    )
}

/// Returns the final path for one export request in a destination folder.
#[must_use]
pub fn destination_path(directory: &Path, request: &ExportRequest) -> PathBuf {
    directory.join(file_name(request))
}

/// Returns the RGB row scratch length for one image size.
///
/// The scratch buffer holds one row, never a second full image.
#[must_use]
pub fn row_scratch_bytes(size: PixelSize) -> Option<usize> {
    usize::try_from(size.width).ok()?.checked_mul(3)
}

/// Encodes one rendered variation, embeds replay metadata, and claims the final file.
///
/// The RGBA buffer must match `request.render.size` exactly.
///
/// # Errors
///
/// Returns [`ExportError`] when the directory is unavailable, the buffer does not match the request, the encoder fails, metadata cannot be serialized, or the final name cannot be claimed.
pub fn write_png(
    request: &ExportRequest,
    image: &RenderedImage,
    metadata: &ExportMetadata,
    directory: &Path,
    cancel: &CancelToken,
) -> Result<ExportOutcome, ExportError> {
    let expected = request
        .render
        .size
        .buffer_len()
        .ok_or(ExportError::InvalidSize {
            width: request.render.size.width,
            height: request.render.size.height,
        })?;
    if image.size != request.render.size || image.rgba.len() != expected {
        return Err(ExportError::BufferMismatch {
            expected,
            actual: image.rgba.len(),
        });
    }
    if !directory.is_dir() {
        return Err(ExportError::DirectoryUnavailable {
            path: directory.to_path_buf(),
        });
    }

    let stem = file_stem(
        request.render.algorithm.as_str(),
        request.base_seed,
        request.tile_index,
        request.render.size,
    );
    let part_path = directory.join(format!("{stem}.{PART_EXTENSION}"));
    let json = metadata
        .to_json()
        .map_err(|source| ExportError::Metadata { source })?;

    match encode_image(&part_path, image, &json, cancel) {
        Ok(()) => {}
        Err(EncodeFailure::Cancelled) => {
            remove_best_effort(&part_path);
            return Ok(ExportOutcome::Cancelled);
        }
        Err(EncodeFailure::Error(error)) => {
            remove_best_effort(&part_path);
            return Err(error);
        }
    }

    match claim(&part_path, directory, &stem) {
        Ok(path) => Ok(ExportOutcome::Written { path }),
        Err(error) => {
            remove_best_effort(&part_path);
            Err(error)
        }
    }
}

enum EncodeFailure {
    Cancelled,
    Error(ExportError),
}

fn encode_image(
    path: &Path,
    image: &RenderedImage,
    json: &str,
    cancel: &CancelToken,
) -> Result<(), EncodeFailure> {
    let file = File::create(path).map_err(|source| {
        EncodeFailure::Error(ExportError::CreatePart {
            path: path.to_path_buf(),
            source,
        })
    })?;
    let mut buffered = BufWriter::new(file);
    let mut encoder = png::Encoder::new(&mut buffered, image.size.width, image.size.height);
    encoder.set_color(ColorType::Rgb);
    encoder.set_depth(BitDepth::Eight);
    encoder.set_deflate_compression(DeflateCompression::FdeflateUltraFast);
    encoder.set_filter(Filter::Up);
    encoder
        .add_itxt_chunk(METADATA_KEYWORD.to_owned(), json.to_owned())
        .map_err(|source| encode_error(path, source))?;

    let mut writer = encoder
        .write_header()
        .map_err(|source| encode_error(path, source))?;
    {
        let mut stream = writer
            .stream_writer()
            .map_err(|source| encode_error(path, source))?;
        let row_length = usize::try_from(image.size.width)
            .ok()
            .and_then(|width| width.checked_mul(4))
            .ok_or(EncodeFailure::Error(ExportError::InvalidSize {
                width: image.size.width,
                height: image.size.height,
            }))?;
        let mut scratch = Vec::with_capacity(row_scratch_bytes(image.size).ok_or(
            EncodeFailure::Error(ExportError::InvalidSize {
                width: image.size.width,
                height: image.size.height,
            }),
        )?);
        let mut rows = 0usize;

        for row in image.rgba.chunks_exact(row_length) {
            if cancel.is_cancelled() {
                return Err(EncodeFailure::Cancelled);
            }

            scratch.clear();
            for pixel in row.as_chunks::<4>().0 {
                scratch.extend_from_slice(&[
                    pixel.first().copied().unwrap_or(0),
                    pixel.get(1).copied().unwrap_or(0),
                    pixel.get(2).copied().unwrap_or(0),
                ]);
            }
            stream.write_all(&scratch).map_err(|source| {
                EncodeFailure::Error(ExportError::Write {
                    path: path.to_path_buf(),
                    source,
                })
            })?;
            rows = rows.checked_add(1).unwrap_or(rows);
        }

        if rows != usize::try_from(image.size.height).unwrap_or(usize::MAX) {
            return Err(EncodeFailure::Error(ExportError::BufferMismatch {
                expected: image.size.buffer_len().unwrap_or(0),
                actual: image.rgba.len(),
            }));
        }

        stream
            .finish()
            .map_err(|source| encode_error(path, source))?;
    }
    writer
        .finish()
        .map_err(|source| encode_error(path, source))?;

    Ok(())
}

fn encode_error(path: &Path, source: png::EncodingError) -> EncodeFailure {
    EncodeFailure::Error(ExportError::Encode {
        path: path.to_path_buf(),
        source,
    })
}

fn claim(part: &Path, directory: &Path, stem: &str) -> Result<PathBuf, ExportError> {
    let mut suffix = 0u32;

    loop {
        let candidate = candidate_path(directory, stem, suffix);
        match fs::hard_link(part, &candidate) {
            Ok(()) => {
                remove_best_effort(part);
                return Ok(candidate);
            }
            Err(source) if source.kind() == io::ErrorKind::AlreadyExists => {
                suffix = next_suffix(suffix)?;
            }
            Err(_source) => return claim_with_new_file(part, directory, stem, suffix),
        }
    }
}

fn claim_with_new_file(
    part: &Path,
    directory: &Path,
    stem: &str,
    mut suffix: u32,
) -> Result<PathBuf, ExportError> {
    loop {
        let candidate = candidate_path(directory, stem, suffix);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(mut destination) => {
                let copied = copy_part(part, &candidate, &mut destination);
                if let Err(error) = copied {
                    remove_best_effort(&candidate);
                    return Err(error);
                }
                drop(destination);
                remove_best_effort(part);
                return Ok(candidate);
            }
            Err(source) if source.kind() == io::ErrorKind::AlreadyExists => {
                suffix = next_suffix(suffix)?;
            }
            Err(source) => {
                return Err(ExportError::CreateFinal {
                    path: candidate,
                    source,
                });
            }
        }
    }
}

fn copy_part(part: &Path, candidate: &Path, destination: &mut File) -> Result<(), ExportError> {
    let mut source = File::open(part).map_err(|source| ExportError::Write {
        path: part.to_path_buf(),
        source,
    })?;
    io::copy(&mut source, destination).map_err(|source| ExportError::Write {
        path: candidate.to_path_buf(),
        source,
    })?;
    destination.sync_all().map_err(|source| ExportError::Write {
        path: candidate.to_path_buf(),
        source,
    })
}

fn candidate_path(directory: &Path, stem: &str, suffix: u32) -> PathBuf {
    if suffix == 0 {
        return directory.join(format!("{stem}.png"));
    }

    directory.join(format!("{stem}-{suffix}.png"))
}

fn next_suffix(suffix: u32) -> Result<u32, ExportError> {
    suffix.checked_add(1).ok_or(ExportError::NameExhausted)
}

fn file_stem(algorithm: &str, base_seed: u64, tile_index: u32, size: PixelSize) -> String {
    format!(
        "mistforge-{algorithm}-{base_seed}-t{tile_index}-{}x{}",
        size.width, size.height
    )
}

fn remove_best_effort(path: &Path) {
    if let Err(source) = fs::remove_file(path)
        && source.kind() != io::ErrorKind::NotFound
    {
        tracing::warn!(path = %path.display(), %source, "failed to remove a partial export file");
    }
}

/// Failures reported while writing one export.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ExportError {
    /// The destination directory does not exist.
    #[error("the export directory {path} is unavailable")]
    DirectoryUnavailable {
        /// The directory that could not be found.
        path: PathBuf,
    },
    /// The requested size is empty or cannot be represented.
    #[error("the export size {width} by {height} is invalid")]
    InvalidSize {
        /// The requested width.
        width: u32,
        /// The requested height.
        height: u32,
    },
    /// The image buffer does not match the request.
    #[error("the image buffer has {actual} bytes but {expected} were expected")]
    BufferMismatch {
        /// The expected byte length.
        expected: usize,
        /// The actual byte length.
        actual: usize,
    },
    /// The part file could not be created.
    #[error("failed to create the partial export {path}")]
    CreatePart {
        /// The partial file path.
        path: PathBuf,
        /// The underlying I/O failure.
        #[source]
        source: io::Error,
    },
    /// The final file could not be created where hard links are unavailable.
    #[error("failed to create the export file {path}")]
    CreateFinal {
        /// The final file path.
        path: PathBuf,
        /// The underlying I/O failure.
        #[source]
        source: io::Error,
    },
    /// Image bytes could not be written.
    #[error("failed to write the export {path}")]
    Write {
        /// The file being written.
        path: PathBuf,
        /// The underlying I/O failure.
        #[source]
        source: io::Error,
    },
    /// The PNG encoder rejected or failed the image.
    #[error("failed to encode the export {path}")]
    Encode {
        /// The file being encoded.
        path: PathBuf,
        /// The underlying encoding failure.
        #[source]
        source: png::EncodingError,
    },
    /// The replay metadata could not be serialized.
    #[error("failed to serialize export metadata")]
    Metadata {
        /// The underlying JSON failure.
        #[source]
        source: serde_json::Error,
    },
    /// Every collision suffix was already taken.
    #[error("the export filename ran out of collision suffixes")]
    NameExhausted,
}

#[cfg(test)]
mod tests;
