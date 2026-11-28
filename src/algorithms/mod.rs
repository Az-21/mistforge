//! Deterministic algorithm contract, parameters, and pixel primitives.

pub mod algorithm;
pub mod cancel_token;
pub mod canvas;
pub mod color;
pub mod contour_lines;
pub mod domain_warp;
pub mod halftone_screen;
pub mod hash;
pub mod math;
pub mod noise;
pub mod palette;
pub mod parameter_key;
pub mod parameters;
pub mod registry;
pub mod render_request;
pub mod ridged_fractal;
pub mod test_support;
pub mod truchet_tiles;
pub mod voronoi_cells;

pub use algorithm::{Algorithm, AlgorithmIdentifier, RenderOutcome};
pub use cancel_token::CancelToken;
pub use canvas::{Canvas, RowOutcome};
pub use color::{LinearRgba, Rgba8};
pub use parameter_key::ParameterKey;
pub use parameters::{ParameterKind, ParameterSet, ParameterSpecification, ParameterValue};
pub use render_request::{DomainExtent, PixelSize, RenderRequest};
