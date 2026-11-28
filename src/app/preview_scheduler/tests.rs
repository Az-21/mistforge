//! Debounce, cancellation, stale result, and manual mode tests.

use std::time::{Duration, Instant};

use super::{AUTO_DEBOUNCE, AcceptOutcome, PreviewScheduler, ScheduleDecision, ScheduleTrigger};
use crate::app::app_state::{RefreshMode, VARIATION_COUNT};

fn started(decision: ScheduleDecision) -> super::PreviewGeneration {
    match decision {
        ScheduleDecision::Start(generation) => generation,
        ScheduleDecision::Debounce { deadline } => {
            panic!("expected an immediate generation, received a deadline at {deadline:?}")
        }
        ScheduleDecision::Suppressed => panic!("expected an immediate generation"),
    }
}

#[test]
fn rapid_automatic_edits_coalesce_into_one_debounced_generation() {
    let mut scheduler = PreviewScheduler::new();
    let start = Instant::now();

    let first = scheduler.handle_trigger(ScheduleTrigger::ParameterEdit, RefreshMode::Auto, start);
    assert!(matches!(first, ScheduleDecision::Debounce { .. }));

    let second = scheduler.handle_trigger(
        ScheduleTrigger::ParameterEdit,
        RefreshMode::Auto,
        start + Duration::from_millis(50),
    );
    let ScheduleDecision::Debounce { deadline } = second else {
        panic!("a second edit should move the debounce deadline");
    };
    assert_eq!(deadline, start + Duration::from_millis(50) + AUTO_DEBOUNCE);
    assert!(
        scheduler.poll(start + Duration::from_millis(100)).is_none(),
        "the debounced generation should not start before the latest deadline"
    );

    let generation = scheduler
        .poll(deadline)
        .expect("the debounced generation should start at the deadline");
    assert_eq!(generation.generation, 1);
    assert!(!generation.cancel.is_cancelled());
    assert!(scheduler.is_in_flight());
}

#[test]
fn a_new_generation_cancels_the_previous_one_and_stale_results_are_discarded() {
    let mut scheduler = PreviewScheduler::new();
    let start = Instant::now();
    let first = started(scheduler.handle_trigger(
        ScheduleTrigger::RefreshRequested,
        RefreshMode::Auto,
        start,
    ));
    let first_generation = first.generation;

    let second = started(scheduler.handle_trigger(
        ScheduleTrigger::Reroll,
        RefreshMode::Auto,
        start + Duration::from_millis(10),
    ));

    assert!(
        first.cancel.is_cancelled(),
        "starting a newer generation should cancel the previous token"
    );
    assert_eq!(second.generation, first_generation + 1);
    assert_eq!(
        scheduler.accept(first_generation, 0),
        AcceptOutcome::Stale,
        "a result from the superseded generation must be discarded"
    );
    assert_eq!(
        scheduler.accept(second.generation, 0),
        AcceptOutcome::Accepted {
            completed: 1,
            total: VARIATION_COUNT
        }
    );
}

#[test]
fn an_automatic_edit_cancels_an_in_flight_generation_before_the_debounce() {
    let mut scheduler = PreviewScheduler::new();
    let start = Instant::now();
    let generation = started(scheduler.handle_trigger(
        ScheduleTrigger::RefreshRequested,
        RefreshMode::Auto,
        start,
    ));

    let decision = scheduler.handle_trigger(
        ScheduleTrigger::ParameterEdit,
        RefreshMode::Auto,
        start + Duration::from_millis(5),
    );

    assert!(matches!(decision, ScheduleDecision::Debounce { .. }));
    assert!(
        generation.cancel.is_cancelled(),
        "a newer edit should stop the current generation promptly"
    );
}

#[test]
fn tile_results_are_accepted_progressively() {
    let mut scheduler = PreviewScheduler::new();
    let generation = started(scheduler.handle_trigger(
        ScheduleTrigger::AlgorithmSelection,
        RefreshMode::Auto,
        Instant::now(),
    ));

    for index in 0..VARIATION_COUNT {
        assert_eq!(
            scheduler.accept(generation.generation, index),
            AcceptOutcome::Accepted {
                completed: index + 1,
                total: VARIATION_COUNT
            }
        );
        assert_eq!(scheduler.progress(), (index + 1, VARIATION_COUNT));
    }

    assert!(
        !scheduler.is_in_flight(),
        "the generation should finish after the last tile"
    );
    assert_eq!(
        scheduler.accept(generation.generation, 0),
        AcceptOutcome::Duplicate,
        "the completed generation should reject repeated results as already finished"
    );
}

#[test]
fn manual_mode_suppresses_edits_but_renders_explicit_actions() {
    let mut scheduler = PreviewScheduler::new();
    let now = Instant::now();

    for trigger in [
        ScheduleTrigger::ParameterEdit,
        ScheduleTrigger::SeedCommit,
        ScheduleTrigger::ResolutionChange,
    ] {
        assert!(matches!(
            scheduler.handle_trigger(trigger, RefreshMode::Manual, now),
            ScheduleDecision::Suppressed
        ));
    }

    assert!(matches!(
        scheduler.handle_trigger(ScheduleTrigger::RefreshRequested, RefreshMode::Manual, now),
        ScheduleDecision::Start(_)
    ));
    assert!(matches!(
        scheduler.handle_trigger(ScheduleTrigger::Reroll, RefreshMode::Manual, now),
        ScheduleDecision::Start(_)
    ));
    assert!(matches!(
        scheduler.handle_trigger(
            ScheduleTrigger::AlgorithmSelection,
            RefreshMode::Manual,
            now
        ),
        ScheduleDecision::Start(_)
    ));
    assert!(matches!(
        scheduler.handle_trigger(ScheduleTrigger::RefreshModeChange, RefreshMode::Manual, now),
        ScheduleDecision::Suppressed
    ));
    assert!(matches!(
        scheduler.handle_trigger(ScheduleTrigger::RefreshModeChange, RefreshMode::Auto, now),
        ScheduleDecision::Start(_)
    ));
}

#[test]
fn invalid_tile_indices_are_rejected() {
    let mut scheduler = PreviewScheduler::new();
    let generation = started(scheduler.handle_trigger(
        ScheduleTrigger::RefreshRequested,
        RefreshMode::Auto,
        Instant::now(),
    ));

    assert_eq!(
        scheduler.accept(generation.generation, VARIATION_COUNT),
        AcceptOutcome::InvalidTile
    );
    assert_eq!(scheduler.progress(), (0, VARIATION_COUNT));
}
