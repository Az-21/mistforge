//! Preview debounce, generation tracking, and latest-wins cancellation.
//!
//! The scheduler owns only timing and generation state.
//! It returns decisions that the application turns into one GPUI background-executor task per tile.

use std::time::{Duration, Instant};

use crate::algorithms::cancel_token::CancelToken;
use crate::app::app_state::{RefreshMode, VARIATION_COUNT};

/// The idle delay before an automatic preview generation starts.
pub const AUTO_DEBOUNCE: Duration = Duration::from_millis(150);

/// The edit or action that asks for previews.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduleTrigger {
    /// A parameter control changed.
    ParameterEdit,
    /// The base seed field committed a valid value.
    SeedCommit,
    /// The reroll action drew a new base seed.
    Reroll,
    /// The user selected another algorithm.
    AlgorithmSelection,
    /// The export resolution changed.
    ResolutionChange,
    /// The refresh mode changed to the mode passed with the trigger.
    RefreshModeChange,
    /// The user pressed the explicit refresh action.
    RefreshRequested,
}

impl ScheduleTrigger {
    /// Reports whether the trigger presents a new generation immediately.
    #[must_use]
    pub const fn is_immediate(self) -> bool {
        matches!(
            self,
            Self::Reroll | Self::AlgorithmSelection | Self::RefreshRequested
        )
    }
}

/// One started preview generation.
#[non_exhaustive]
#[derive(Clone, Debug)]
pub struct PreviewGeneration {
    /// The generation number that results must carry.
    pub generation: u64,
    /// The token shared with every tile task in this generation.
    pub cancel: CancelToken,
}

/// What the scheduler directs the application to do next.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum ScheduleDecision {
    /// Start a new generation now.
    Start(PreviewGeneration),
    /// Wait until the deadline, then call [`PreviewScheduler::poll`].
    Debounce {
        /// The instant at which the generation becomes due.
        deadline: Instant,
    },
    /// Manual mode keeps the previous previews and schedules nothing.
    Suppressed,
}

/// The outcome of one tile result.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcceptOutcome {
    /// The result belongs to the current generation and was counted.
    Accepted {
        /// The number of tiles accepted so far.
        completed: usize,
        /// The total number of tiles.
        total: usize,
    },
    /// The result belongs to a superseded generation.
    Stale,
    /// The tile index is outside the grid.
    InvalidTile,
    /// The current generation already accepted this tile.
    Duplicate,
}

/// Tracks debounce deadlines, the current generation, and progressive tile results.
#[derive(Debug)]
pub struct PreviewScheduler {
    generation: u64,
    in_flight: Option<CancelToken>,
    pending_deadline: Option<Instant>,
    accepted: [bool; VARIATION_COUNT],
    completed: usize,
}

impl PreviewScheduler {
    /// Creates a scheduler with no generation in flight.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            generation: 0,
            in_flight: None,
            pending_deadline: None,
            accepted: [false; VARIATION_COUNT],
            completed: 0,
        }
    }

    /// Handles one edit or action under the current refresh mode.
    ///
    /// Automatic edits cancel the in-flight generation and wait for the debounce deadline.
    /// Manual mode suppresses automatic edits but still starts on refresh, reroll, and algorithm selection.
    pub fn handle_trigger(
        &mut self,
        trigger: ScheduleTrigger,
        mode: RefreshMode,
        now: Instant,
    ) -> ScheduleDecision {
        if trigger.is_immediate() {
            return ScheduleDecision::Start(self.start());
        }

        match (mode, trigger) {
            (RefreshMode::Manual, ScheduleTrigger::RefreshModeChange) => {
                ScheduleDecision::Suppressed
            }
            (RefreshMode::Auto, ScheduleTrigger::RefreshModeChange) => {
                ScheduleDecision::Start(self.start())
            }
            (RefreshMode::Manual, _) => ScheduleDecision::Suppressed,
            (RefreshMode::Auto, _) => {
                self.cancel_in_flight();
                let deadline = now.checked_add(AUTO_DEBOUNCE).unwrap_or(now);
                self.pending_deadline = Some(deadline);
                ScheduleDecision::Debounce { deadline }
            }
        }
    }

    /// Starts the pending generation when its deadline has passed.
    ///
    /// Call this from a GPUI timer task that the application resets on every edit.
    pub fn poll(&mut self, now: Instant) -> Option<PreviewGeneration> {
        let deadline = self.pending_deadline?;
        if now < deadline {
            return None;
        }

        self.pending_deadline = None;
        Some(self.start())
    }

    /// Cancels the in-flight generation and returns its token.
    pub fn cancel_in_flight(&mut self) -> Option<CancelToken> {
        let token = self.in_flight.take()?;
        token.cancel();
        Some(token)
    }

    /// Accepts one tile result only when it belongs to the current generation.
    pub fn accept(&mut self, generation: u64, tile_index: usize) -> AcceptOutcome {
        if generation != self.generation {
            return AcceptOutcome::Stale;
        }

        if tile_index >= VARIATION_COUNT {
            return AcceptOutcome::InvalidTile;
        }

        let Some(accepted) = self.accepted.get_mut(tile_index) else {
            return AcceptOutcome::InvalidTile;
        };
        if *accepted {
            return AcceptOutcome::Duplicate;
        }
        if self.in_flight.is_none() {
            return AcceptOutcome::Stale;
        }

        *accepted = true;
        self.completed = self.completed.checked_add(1).unwrap_or(self.completed);
        if self.completed == VARIATION_COUNT {
            self.in_flight = None;
        }

        AcceptOutcome::Accepted {
            completed: self.completed,
            total: VARIATION_COUNT,
        }
    }

    /// Returns the current generation number.
    #[must_use]
    pub const fn generation(&self) -> u64 {
        self.generation
    }

    /// Reports whether a generation is in flight.
    #[must_use]
    pub fn is_in_flight(&self) -> bool {
        self.in_flight.is_some()
    }

    /// Returns the pending debounce deadline.
    #[must_use]
    pub const fn pending_deadline(&self) -> Option<Instant> {
        self.pending_deadline
    }

    /// Returns accepted and total counts for the current generation.
    #[must_use]
    pub const fn progress(&self) -> (usize, usize) {
        (self.completed, VARIATION_COUNT)
    }

    fn start(&mut self) -> PreviewGeneration {
        self.cancel_in_flight();
        self.pending_deadline = None;
        self.generation = self.generation.checked_add(1).unwrap_or(1);
        self.accepted = [false; VARIATION_COUNT];
        self.completed = 0;

        let cancel = CancelToken::new();
        self.in_flight = Some(cancel.clone());

        PreviewGeneration {
            generation: self.generation,
            cancel,
        }
    }
}

impl Default for PreviewScheduler {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests;
