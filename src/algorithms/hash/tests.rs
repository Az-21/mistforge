//! Hash stability, bounds, and variation seed tests.

use super::{hash_u64, hash2, hash3, unit_f32, variation_seed};

#[test]
fn hashes_are_stable_within_one_build() {
    assert_eq!(hash_u64(0), hash_u64(0));
    assert_eq!(hash_u64(12_345), hash_u64(12_345));
    assert_eq!(hash2(9, -3, 7), hash2(9, -3, 7));
    assert_eq!(hash3(9, -3, 7, 11), hash3(9, -3, 7, 11));
}

#[test]
fn coordinates_and_seeds_change_the_hash() {
    assert_ne!(hash2(1, 0, 0), hash2(1, 1, 0));
    assert_ne!(hash2(1, 0, 0), hash2(1, 0, 1));
    assert_ne!(hash2(1, 0, 0), hash2(2, 0, 0));
    assert_ne!(hash3(1, 0, 0, 0), hash3(1, 0, 0, 1));
}

#[test]
fn unit_values_stay_inside_the_half_open_interval() {
    for y in -8..8 {
        for x in -8..8 {
            let value = unit_f32(77, x, y);
            assert!(
                (0.0..1.0).contains(&value),
                "unit hashing must stay below one"
            );
        }
    }
}

#[test]
fn variation_seeds_change_with_the_index_and_base_seed() {
    assert_ne!(variation_seed(42, 0), variation_seed(42, 1));
    assert_ne!(variation_seed(42, 0), variation_seed(43, 0));
    assert_eq!(
        variation_seed(42, 0),
        hash2(42, 0, 0),
        "the variation seed must use the documented derivation"
    );
}
