//! Key identity and display tests.

use super::{ParameterKey, keys};

#[test]
fn equal_names_produce_equal_keys() {
    let first = ParameterKey::new("frequency");
    let second = keys::FREQUENCY;

    assert_eq!(
        first, second,
        "keys built from the same static name should compare equal"
    );
    assert_eq!(
        first.as_str(),
        "frequency",
        "the key should return its static name"
    );
}

#[test]
fn display_uses_the_parameter_name() {
    assert_eq!(
        keys::WARP_STRENGTH.to_string(),
        "warp-strength",
        "display should expose the stable metadata name"
    );
}

#[test]
fn shared_keys_stay_unique() {
    let all = [
        keys::FREQUENCY,
        keys::OCTAVES,
        keys::LACUNARITY,
        keys::GAIN,
        keys::WARP_STRENGTH,
        keys::WARP_PASSES,
        keys::PRIMARY,
        keys::SECONDARY,
        keys::ACCENT,
        keys::CELL_DENSITY,
        keys::JITTER,
        keys::EDGE_WIDTH,
        keys::LINE_SPACING,
        keys::LINE_WIDTH,
        keys::TILE_DENSITY,
        keys::SCREEN_ANGLE,
        keys::DOT_SCALE,
        keys::INVERT,
    ];

    for (index, key) in all.iter().enumerate() {
        for (other_index, other) in all.iter().enumerate() {
            if index != other_index {
                assert_ne!(
                    key, other,
                    "shared parameter keys must not collide across algorithms"
                );
            }
        }
    }
}
