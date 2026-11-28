//! Algorithm entry order, search, and lookup tests.

use super::{entries, entry, filtered_entries, matches_query};
use crate::algorithms::algorithm::{Algorithm as _, AlgorithmIdentifier};
use crate::algorithms::registry;
use crate::algorithms::ridged_fractal::RidgedFractal;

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
        4,
        "the browser should list all four generators"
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
    let found = entry(RidgedFractal.identifier()).expect("the ridged fractal should be registered");

    assert_eq!(found.identifier, RidgedFractal.identifier());
    assert_eq!(found.name, RidgedFractal.name());
    assert_eq!(found.description, RidgedFractal.description());
    assert!(entry(AlgorithmIdentifier::new("missing")).is_none());
}

#[test]
fn search_matches_name_identifier_and_description_case_insensitively() {
    let ridged =
        entry(RidgedFractal.identifier()).expect("the ridged fractal should be registered");
    let description_word = ridged
        .description
        .split_whitespace()
        .find(|word| word.chars().all(char::is_alphabetic))
        .expect("every description should contain a plain word");

    assert!(matches_query(&ridged, ""));
    assert!(matches_query(&ridged, "   "));
    assert!(matches_query(&ridged, "RIDGED"));
    assert!(matches_query(&ridged, "ridged-fractal"));
    assert!(matches_query(&ridged, "Fractal"));
    assert!(matches_query(&ridged, description_word));
    assert!(!matches_query(&ridged, "definitely missing"));
}

#[test]
fn filtering_returns_matching_entries_in_display_order() {
    let filtered = filtered_entries("VORONOI");

    assert_eq!(
        filtered.len(),
        1,
        "the identifier search should select one generator"
    );
    assert_eq!(filtered[0].name, "Voronoi Cells");
    assert_eq!(
        filtered_entries("")
            .iter()
            .map(|entry| entry.identifier)
            .collect::<Vec<_>>(),
        entries()
            .iter()
            .map(|entry| entry.identifier)
            .collect::<Vec<_>>(),
        "an empty query should keep display order"
    );
    assert!(
        filtered_entries("no such generator").is_empty(),
        "the empty state needs a reliable empty result"
    );
}
