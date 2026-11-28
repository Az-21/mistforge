//! Preview sizing, request construction, and generation-local caching.
//!
//! A preview always samples the exact export domain.
//! The cache key therefore uses the reduced export aspect ratio and the preview pixel size rounds only the sampling grid.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::algorithms::algorithm::AlgorithmIdentifier;
use crate::algorithms::hash;
use crate::algorithms::parameters::{ParameterSet, ParameterValue};
use crate::algorithms::render_request::{DomainExtent, PixelSize, RenderRequest};
use crate::export::export_rules::{AspectRatio, Resolution};
use crate::render::renderer::RenderedImage;

/// The longest edge of every preview image in pixels.
pub const PREVIEW_LONG_EDGE: u32 = 480;

/// A stable key for one preview image.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PreviewKey {
    /// The generating algorithm.
    pub algorithm: AlgorithmIdentifier,
    /// The derived tile seed.
    pub seed: u64,
    /// A deterministic hash of every declared parameter value.
    pub parameter_hash: u64,
    /// The exact export aspect ratio, not the rounded preview pixel ratio.
    pub aspect: AspectRatio,
}

impl PreviewKey {
    /// Builds a cache key from one tile request's contents.
    #[must_use]
    pub fn new(
        algorithm: AlgorithmIdentifier,
        seed: u64,
        parameters: &ParameterSet,
        resolution: Resolution,
    ) -> Self {
        Self {
            algorithm,
            seed,
            parameter_hash: parameter_hash(parameters),
            aspect: resolution.aspect_ratio(),
        }
    }
}

/// Rounds the export size down onto the preview sampling grid.
///
/// Preview round trips preserve the export domain because the request carries the export extent separately.
#[must_use]
pub fn preview_size_for_export(export: PixelSize) -> PixelSize {
    let longer = export.width.max(export.height);
    if longer == 0 {
        return PixelSize::new(0, 0);
    }

    if export.width >= export.height {
        PixelSize::new(
            PREVIEW_LONG_EDGE,
            scaled_edge(PREVIEW_LONG_EDGE, export.height, longer),
        )
    } else {
        PixelSize::new(
            scaled_edge(PREVIEW_LONG_EDGE, export.width, longer),
            PREVIEW_LONG_EDGE,
        )
    }
}

/// Builds the render request for one preview tile.
///
/// The request carries the exact export domain and a derived variation seed.
/// Returns `None` when the resolution is empty or the tile index does not fit the seed derivation input.
#[must_use]
pub fn preview_request(
    algorithm: AlgorithmIdentifier,
    base_seed: u64,
    tile_index: usize,
    parameters: &ParameterSet,
    resolution: Resolution,
) -> Option<RenderRequest> {
    let export = resolution.size();
    if export.is_empty() {
        return None;
    }

    let index = u32::try_from(tile_index).ok()?;
    let seed = hash::variation_seed(base_seed, index);
    let size = preview_size_for_export(export);
    if size.is_empty() {
        return None;
    }

    Some(RenderRequest::new(
        algorithm,
        seed,
        size,
        DomainExtent::from_export_size(export),
        parameters.clone(),
    ))
}

/// A bounded cache of preview images keyed by algorithm, seed, parameter hash, and aspect.
#[derive(Debug)]
pub struct PreviewCache {
    capacity: usize,
    entries: BTreeMap<PreviewKey, Arc<RenderedImage>>,
}

impl PreviewCache {
    /// Creates a cache with the given maximum number of images.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            entries: BTreeMap::new(),
        }
    }

    /// Returns the cached image for a key.
    #[must_use]
    pub fn get(&self, key: PreviewKey) -> Option<Arc<RenderedImage>> {
        self.entries.get(&key).cloned()
    }

    /// Inserts an image and returns the buffer it replaced.
    ///
    /// When the cache is full, the lexicographically first key is evicted.
    /// Eviction is deterministic so a preview session drops buffers in a repeatable order.
    pub fn insert(
        &mut self,
        key: PreviewKey,
        image: Arc<RenderedImage>,
    ) -> Option<Arc<RenderedImage>> {
        let replaced = self.entries.insert(key, image);
        if self.entries.len() > self.capacity
            && let Some(evicted) = self.entries.keys().next().copied()
            && evicted != key
        {
            let dropped = self.entries.remove(&evicted);
            return replaced.or(dropped);
        }

        replaced
    }

    /// Drops every entry whose key is not in the current generation.
    pub fn retain(&mut self, keys: &[PreviewKey]) {
        self.entries.retain(|key, _| keys.contains(key));
    }

    /// Drops every cached buffer.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Returns the number of cached images.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Reports whether the cache holds no images.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

fn scaled_edge(long_edge: u32, other: u32, longer: u32) -> u32 {
    if longer == 0 {
        return 1;
    }

    let numerator = u64::from(other)
        .checked_mul(u64::from(long_edge))
        .unwrap_or(0);
    let half = u64::from(longer).checked_div(2).unwrap_or(0);
    let rounded = numerator
        .checked_add(half)
        .unwrap_or(numerator)
        .checked_div(u64::from(longer))
        .unwrap_or(1);

    u32::try_from(rounded).map_or(1, |edge| edge.max(1))
}

fn parameter_hash(parameters: &ParameterSet) -> u64 {
    let mut state = FNV_OFFSET;
    for specification in parameters.specifications() {
        state = hash_bytes(state, specification.key.as_str().as_bytes());
        let Some(value) = parameters.value(specification.key) else {
            continue;
        };
        state = hash_value(state, value);
    }

    state
}

fn hash_value(state: u64, value: &ParameterValue) -> u64 {
    match value {
        ParameterValue::Float(value) => hash_bytes(state, &value.to_bits().to_le_bytes()),
        ParameterValue::Integer(value) => hash_bytes(state, &value.to_le_bytes()),
        ParameterValue::Boolean(value) => hash_bytes(state, &[u8::from(*value)]),
        ParameterValue::Choice(value) => {
            hash_bytes(state, &u64::try_from(*value).unwrap_or(0).to_le_bytes())
        }
        ParameterValue::Color(color) => {
            let mut next = hash_bytes(state, &color.r.to_bits().to_le_bytes());
            next = hash_bytes(next, &color.g.to_bits().to_le_bytes());
            next = hash_bytes(next, &color.b.to_bits().to_le_bytes());
            hash_bytes(next, &color.a.to_bits().to_le_bytes())
        }
    }
}

fn hash_bytes(mut state: u64, bytes: &[u8]) -> u64 {
    for byte in bytes {
        state ^= u64::from(*byte);
        state = state.wrapping_mul(FNV_PRIME);
    }

    state
}

const FNV_OFFSET: u64 = 0xCBF2_9CE4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01B3;

#[cfg(test)]
mod tests;
