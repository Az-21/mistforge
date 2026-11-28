//! Mistforge renders deterministic wallpapers from compile-time algorithms.
//!
//! The library owns application state, algorithms, rendering, export, and user
//! interface code so each layer stays testable without a window. The binary in
//! `main.rs` initializes logging and opens the desktop window.

pub mod algorithms;
pub mod app;
pub mod configuration;
pub mod export;
pub mod render;
pub mod ui;
