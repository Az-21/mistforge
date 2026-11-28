//! Seed, selection, refresh mode, and stale parameter tests for application state.

use super::{AppState, RefreshMode, VARIATION_COUNT};
use crate::algorithms::algorithm::AlgorithmIdentifier;
use crate::algorithms::hash;
use crate::algorithms::parameter_key::keys;
use crate::algorithms::parameters::{
    ParameterKind, ParameterSet, ParameterSpecification, ParameterValue,
};
use crate::algorithms::registry;
use crate::export::export_rules::{Resolution, ResolutionPreset};

static STALE_SPECIFICATIONS: &[ParameterSpecification] = &[ParameterSpecification {
    key: keys::OCTAVES,
    label: "Octaves",
    description: "A parameter that does not belong to the selected algorithm.",
    group: None,
    unit: None,
    kind: ParameterKind::Float {
        minimum: 1.0,
        maximum: 8.0,
        step: 1.0,
        default: 3.0,
    },
}];

fn state() -> AppState {
    AppState::new(12_345, Resolution::preset(ResolutionPreset::FullHd))
}

#[test]
fn a_seed_commit_updates_every_derived_tile_seed() {
    let mut state = state();
    let original = state.derived_seeds();

    state.commit_base_seed(99);

    assert_eq!(state.base_seed(), 99);
    assert_ne!(
        original,
        state.derived_seeds(),
        "committing a base seed should change the derived grid"
    );
    for (index, seed) in state.derived_seeds().iter().enumerate() {
        let expected = u32::try_from(index)
            .ok()
            .map(|index| hash::variation_seed(99, index));
        assert_eq!(Some(*seed), expected);
    }
}

#[test]
fn selecting_an_algorithm_loads_its_defaults() {
    let mut state = state();
    let algorithms = registry::algorithms();
    let Some(&first) = algorithms.first() else {
        panic!("the registry should contain at least one algorithm");
    };
    let Some(&second) = algorithms.get(1) else {
        panic!("the registry should contain at least two algorithms");
    };

    assert!(
        state.set_parameter(keys::FREQUENCY, ParameterValue::Float(20.0)),
        "the first algorithm should declare a frequency parameter"
    );
    assert!(state.select_algorithm(second.identifier()));

    assert_eq!(state.selected_algorithm(), second.identifier());
    assert_eq!(
        state.parameters(),
        &ParameterSet::with_defaults(second.parameters()),
        "algorithm selection should replace stale values with the new defaults"
    );

    assert!(state.select_algorithm(first.identifier()));
    assert_eq!(
        state.parameters(),
        &ParameterSet::with_defaults(first.parameters())
    );
}

#[test]
fn unknown_algorithm_selection_is_rejected_without_changing_state() {
    let mut state = state();
    let previous = state.selected_algorithm();

    assert!(!state.select_algorithm(AlgorithmIdentifier::new("missing")));

    assert_eq!(state.selected_algorithm(), previous);
}

#[test]
fn tile_selection_accepts_grid_indices_and_rejects_the_rest() {
    let mut state = state();

    assert!(state.select_tile(Some(0)));
    assert_eq!(state.selected_tile(), Some(0));
    assert!(state.select_tile(Some(VARIATION_COUNT - 1)));
    assert_eq!(state.selected_tile(), Some(VARIATION_COUNT - 1));
    assert!(
        !state.select_tile(Some(VARIATION_COUNT)),
        "an out-of-grid index should be rejected"
    );
    assert_eq!(
        state.selected_tile(),
        Some(VARIATION_COUNT - 1),
        "a rejected selection should preserve the previous tile"
    );
    assert!(
        state.select_tile(None),
        "clearing the selection should succeed"
    );
    assert_eq!(state.selected_tile(), None);
}

#[test]
fn refresh_mode_changes_are_recorded() {
    let mut state = state();

    assert_eq!(state.refresh_mode(), RefreshMode::Auto);
    state.set_refresh_mode(RefreshMode::Manual);
    assert_eq!(state.refresh_mode(), RefreshMode::Manual);
    assert_eq!(state.refresh_mode().toggled(), RefreshMode::Auto);
}

#[test]
fn reset_restores_every_default_parameter() {
    let mut state = state();
    let Some(algorithm) = state.algorithm() else {
        panic!("the selected algorithm should resolve");
    };
    let defaults = ParameterSet::with_defaults(algorithm.parameters());

    assert!(
        state.set_parameter(keys::FREQUENCY, ParameterValue::Float(20.0)),
        "the first algorithm should declare a frequency parameter"
    );
    assert_ne!(state.parameters(), &defaults);
    assert!(state.reset_parameters());
    assert_eq!(
        state.parameters(),
        &defaults,
        "reset should restore every default for the selected algorithm"
    );
}

#[test]
fn stale_parameters_fall_back_to_the_selected_defaults() {
    let mut state = state();
    let stale_parameters = ParameterSet::with_defaults(STALE_SPECIFICATIONS);

    assert!(state.set_parameters(&stale_parameters));

    let Some(selected) = state.algorithm() else {
        panic!("the selected algorithm should resolve");
    };
    assert_eq!(
        state.parameters(),
        &ParameterSet::with_defaults(selected.parameters()),
        "parameters with no matching key should fall back to the selected defaults"
    );
}

#[test]
fn resolution_changes_update_the_domain_and_export_size() {
    let mut state = state();
    let wide = Resolution::preset(ResolutionPreset::UltraWideQuadHd);

    state.set_resolution(wide);

    assert_eq!(state.export_size(), wide.size());
    assert_eq!(state.domain(), wide.domain());
}

#[test]
fn status_text_is_owned_by_application_state() {
    let mut state = state();
    state.set_status("3 of 9 previews ready");
    assert_eq!(state.status(), "3 of 9 previews ready");
}
