//! Renderer seam between requests and pixel backends.

pub mod cpu_renderer;
pub mod renderer;

pub use cpu_renderer::CpuRenderer;
pub use renderer::{RenderError, RenderResult, RenderedImage, Renderer};
