//! Algorithm entry order and lookup tests.

use super::{entries, entry};
use crate::algorithms::algorithm::{Algorithm as _, AlgorithmIdentifier};
use crate::algorithms::noise_field::NoiseField;
use crate::algorithms::registry;

#[test]
fn entries_follow_registry_order() {
    let entries = entries();
    let expected: Vec<_> = registry::algorithms()
        .iter()
        .map(|algorithm| algorithm.identifier())
        .collect();
    let actual: Vec<_> = entries.iter().map(|entry| entry.identifier).collect();

    assert_eq!(actual, expected);
    assert_eq!(
        entries.len(),
        6,
        "the browser should list all six generators"
    );
}

#[test]
fn entries_carry_every_name_and_description() {
    for entry in entries() {
        assert!(
            !entry.name.is_empty(),
            "every algorithm needs a display name"
        );
        assert!(
            !entry.description.is_empty(),
            "every algorithm needs a description"
        );
    }
}

#[test]
fn lookup_returns_the_selected_entry() {
    let found = entry(NoiseField.identifier()).expect("the noise field should be registered");

    assert_eq!(found.identifier, NoiseField.identifier());
    assert_eq!(found.name, NoiseField.name());
    assert_eq!(found.description, NoiseField.description());
    assert!(entry(AlgorithmIdentifier::new("missing")).is_none());
}
