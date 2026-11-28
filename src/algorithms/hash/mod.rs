//! Stateless integer hashing based on the `SplitMix64` finalizer.
//!
//! Mistforge has no RNG stream.
//! Coherent noise, variation seeds, and jitter all derive from a pure function of the seed and integer coordinates, so results never depend on evaluation order or global state.

use crate::algorithms::math;

const MIX_A: u64 = 0xBF58_476D_1CE4_E5B9;
const MIX_B: u64 = 0x94D0_49BB_1331_11EB;
const COORD_X: u64 = 0xD6E8_FEB8_6659_FD93;
const COORD_Y: u64 = 0xA076_1D64_78BD_642F;
const COORD_Z: u64 = 0xE703_7ED1_A0B4_28DB;
const TOP_24_SHIFT: u32 = 40;
const UNIT_DIVISOR: f64 = 16_777_216.0;

/// Applies the `SplitMix64` finalizer to one value.
#[must_use]
pub const fn hash_u64(value: u64) -> u64 {
    let mut mixed = value;
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(MIX_A);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(MIX_B);
    mixed ^ (mixed >> 31)
}

/// Hashes a seed and two integer coordinates into one value.
#[must_use]
pub fn hash2(seed: u64, x: i64, y: i64) -> u64 {
    let combined =
        seed ^ x.cast_unsigned().wrapping_mul(COORD_X) ^ y.cast_unsigned().wrapping_mul(COORD_Y);

    hash_u64(combined)
}

/// Hashes a seed and three integer coordinates into one value.
#[must_use]
pub fn hash3(seed: u64, x: i64, y: i64, z: i64) -> u64 {
    let combined = seed
        ^ x.cast_unsigned().wrapping_mul(COORD_X)
        ^ y.cast_unsigned().wrapping_mul(COORD_Y)
        ^ z.cast_unsigned().wrapping_mul(COORD_Z);

    hash_u64(combined)
}

/// Maps a seed and two coordinates into `[0, 1)` with the top 24 bits.
///
/// The division uses `f64` before narrowing once, so the value cannot round up to one.
#[must_use]
pub fn unit_f32(seed: u64, x: i64, y: i64) -> f32 {
    let bits = u32::try_from(hash2(seed, x, y) >> TOP_24_SHIFT).unwrap_or(0);
    let value = f64::from(bits) / UNIT_DIVISOR;

    math::f32_from_f64(value)
}

/// Derives the seed for one variation tile from the editable base seed.
///
/// The index is zero-based.
/// Metadata records the base seed and index, never the derived seed, because entering a derived seed as a base seed would generate a different grid.
#[must_use]
pub fn variation_seed(base_seed: u64, index: u32) -> u64 {
    hash2(base_seed, i64::from(index), 0)
}

#[cfg(test)]
mod tests;
