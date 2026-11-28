//! Mistforge renders deterministic wallpapers from compile-time algorithms.
//!
//! The library owns application state, algorithms, rendering, export, and user interface code so each layer stays testable without a window.
//! The binary in `main.rs` initializes logging and opens the desktop window.
//!
//! # Layers
//!
//! | Module | Responsibility |
//! | --- | --- |
//! | [`algorithms`] | Stateless hashing, typed parameters, normalized coordinates, linear color, the RGBA canvas, and the registered generators. |
//! | [`render`] | The renderer trait and the CPU renderer that resolves a registry entry and returns one owned image. |
//! | [`app`] | Application state, preview debounce and cancellation, the preview cache, actions, and the preview and export rayon pools. |
//! | [`export`] | Resolution presets, replay metadata, streaming PNG encoding, and atomic file claims. |
//! | [`ui`] | The GPUI shell, algorithm browser, parameter editor, variation grid, export panel, theme, and preview upload helper. |
//! | [`configuration`] | The persisted export folder under the platform configuration directory. |
//!
//! # Determinism
//!
//! Algorithms derive every value from the request seed, normalized coordinates, and typed parameters.
//! They use stateless hashing, fixed evaluation order, and `libm` transcendentals, and they never read global state or scheduling order.
//! The grid may map rows across different thread counts, but one build must produce identical bytes for identical requests.
//! Tests compare same-build renders only. They never use stored reference images or cross-platform byte comparisons.
//!
//! # Runtime Boundary
//!
//! The [`algorithms`] and [`render`] modules stay runtime agnostic and contain no GPUI calls.
//! GPUI owns the UI thread and the entities that hold [`app::AppState`], and background work runs through GPUI executors.
//! Rayon only parallelizes pixel rows inside one render, and each render runs inside the intended pool's `install` method.
//!
//! # Persistence And Network
//!
//! The first release persists only the export folder and writes PNG files that the user requests.
//! It adds no telemetry, network access, plugin loader, or GPU backend.
//!
//! # Example
//!
//! ```
//! use mistforge::algorithms::algorithm::{Algorithm, AlgorithmIdentifier};
//! use mistforge::algorithms::cancel_token::CancelToken;
//! use mistforge::algorithms::parameters::ParameterSet;
//! use mistforge::algorithms::registry;
//! use mistforge::algorithms::render_request::{DomainExtent, PixelSize, RenderRequest};
//! use mistforge::render::cpu_renderer::CpuRenderer;
//! use mistforge::render::renderer::{RenderResult, Renderer as _};
//!
//! let algorithm = registry::find(AlgorithmIdentifier::new("ridged-fractal"))
//!     .expect("the built-in ridged fractal is registered");
//! let request = RenderRequest::new(
//!     algorithm.identifier(),
//!     7,
//!     PixelSize::new(32, 18),
//!     DomainExtent::from_export_size(PixelSize::new(1920, 1080)),
//!     ParameterSet::with_defaults(algorithm.parameters()),
//! );
//! let result = CpuRenderer::new().render(&request, &CancelToken::new());
//!
//! assert!(matches!(result, Ok(RenderResult::Completed(_))));
//! ```

pub mod algorithms;
pub mod app;
pub mod configuration;
pub mod export;
pub mod render;
pub mod ui;
