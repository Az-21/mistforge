//! Application state, preview scheduling, actions, and render pool ownership.

pub mod actions;
pub mod app_state;
pub mod preview_cache;
pub mod preview_scheduler;
pub mod render_pools;

pub use app_state::{AppState, RefreshMode, VARIATION_COUNT};
pub use preview_cache::{
    PREVIEW_LONG_EDGE, PreviewCache, PreviewKey, preview_request, preview_size_for_export,
};
pub use preview_scheduler::{
    AUTO_DEBOUNCE, AcceptOutcome, PreviewGeneration, PreviewScheduler, ScheduleDecision,
    ScheduleTrigger,
};
pub use render_pools::RenderPools;
