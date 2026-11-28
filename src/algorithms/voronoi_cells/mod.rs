//! Stateless Voronoi cells sampled through a uniform spatial grid.
//!
//! One site per grid cell derives from stateless coordinate hashing, and each pixel checks only the surrounding grid cells.
//! Cell size follows the normalized site density, so previews and exports see the same cells at different pixel densities.
//! Borders keep a solid band with a one-pixel fade, which keeps cell edges crisp instead of washing them into the interior.
//! Sites stay inside the middle half of their cell, which makes the three-by-three neighborhood sufficient for every pixel.

use crate::algorithms::algorithm::{Algorithm, AlgorithmIdentifier, RenderOutcome};
use crate::algorithms::cancel_token::CancelToken;
use crate::algorithms::canvas::{Canvas, RowOutcome};
use crate::algorithms::color as color_codec;
use crate::algorithms::color::LinearRgba;
use crate::algorithms::hash;
use crate::algorithms::math;
use crate::algorithms::palette::ColorPair;
use crate::algorithms::parameter_key::keys;
use crate::algorithms::parameters::{ParameterKind, ParameterSpecification};
use crate::algorithms::render_request::RenderRequest;

const DEFAULT_DENSITY: u32 = 8;
const DEFAULT_JITTER: f32 = 0.35;
const DEFAULT_EDGE_WIDTH: f32 = 0.03;
const DEFAULT_CELL_LOW: LinearRgba = LinearRgba::opaque(0.08, 0.35, 0.28);
const DEFAULT_CELL_HIGH: LinearRgba = LinearRgba::opaque(0.35, 0.9, 0.7);
const DEFAULT_BORDER: LinearRgba = LinearRgba::opaque(0.02, 0.08, 0.06);
const MINIMUM_DENSITY: u32 = 2;
const MAXIMUM_DENSITY: u32 = 24;
const MINIMUM_JITTER: f32 = 0.0;
const MAXIMUM_JITTER: f32 = 0.5;
const MAXIMUM_EDGE_WIDTH: f32 = 0.25;
const HALF: f32 = 0.5;
const SITE_SALT: u64 = 0x7C_0000;
const COLOR_SALT: u64 = 0xC0_0000;
const RADIAL_MINIMUM: f32 = 0.9;
const RADIAL_RANGE: f32 = 0.1;

static PARAMETERS: &[ParameterSpecification] = &[
    ParameterSpecification {
        key: keys::CELL_DENSITY,
        label: "Cell Density",
        description: "Cells across the shorter edge.",
        group: Some("Structure"),
        unit: Some("cells"),
        kind: ParameterKind::Integer {
            minimum: MINIMUM_DENSITY,
            maximum: MAXIMUM_DENSITY,
            default: DEFAULT_DENSITY,
        },
    },
    ParameterSpecification {
        key: keys::JITTER,
        label: "Jitter",
        description: "Site displacement as a fraction of a cell.",
        group: Some("Structure"),
        unit: None,
        kind: ParameterKind::Float {
            minimum: MINIMUM_JITTER,
            maximum: MAXIMUM_JITTER,
            step: 0.05,
            default: DEFAULT_JITTER,
        },
    },
    ParameterSpecification {
        key: keys::EDGE_WIDTH,
        label: "Edge Width",
        description: "Darkened border thickness in cell units.",
        group: Some("Color"),
        unit: None,
        kind: ParameterKind::Float {
            minimum: 0.0,
            maximum: MAXIMUM_EDGE_WIDTH,
            step: 0.02,
            default: DEFAULT_EDGE_WIDTH,
        },
    },
    ParameterSpecification {
        key: keys::PRIMARY,
        label: "Cell",
        description: "Color at the lowest cell values.",
        group: Some("Color"),
        unit: None,
        kind: ParameterKind::Color {
            default: DEFAULT_CELL_LOW,
        },
    },
    ParameterSpecification {
        key: keys::SECONDARY,
        label: "Cell Highlight",
        description: "Color at the highest cell values.",
        group: Some("Color"),
        unit: None,
        kind: ParameterKind::Color {
            default: DEFAULT_CELL_HIGH,
        },
    },
    ParameterSpecification {
        key: keys::ACCENT,
        label: "Border",
        description: "Color for the darkened cell borders.",
        group: Some("Color"),
        unit: None,
        kind: ParameterKind::Color {
            default: DEFAULT_BORDER,
        },
    },
];

/// The Voronoi cell generator.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default)]
pub struct VoronoiCells;

impl Algorithm for VoronoiCells {
    fn identifier(&self) -> AlgorithmIdentifier {
        AlgorithmIdentifier::new("voronoi-cells")
    }

    fn name(&self) -> &'static str {
        "Voronoi Cells"
    }

    fn description(&self) -> &'static str {
        "Seeded cells with tinted interiors and darkened borders."
    }

    fn parameters(&self) -> &'static [ParameterSpecification] {
        PARAMETERS
    }

    fn render(
        &self,
        request: &RenderRequest,
        canvas: &mut Canvas,
        cancel: &CancelToken,
    ) -> RenderOutcome {
        let palette = ColorPair::new(
            request
                .parameters
                .linear_rgba(keys::PRIMARY)
                .unwrap_or(DEFAULT_CELL_LOW),
            request
                .parameters
                .linear_rgba(keys::SECONDARY)
                .unwrap_or(DEFAULT_CELL_HIGH),
        );
        let border = request
            .parameters
            .linear_rgba(keys::ACCENT)
            .unwrap_or(DEFAULT_BORDER);
        let settings = settings_for(request);
        let seed = request.seed;
        let domain = request.domain;
        let size = request.size;
        let horizontal = math::pixel_center_coordinates(size.width, domain.width);

        canvas.map_rows_parallel(|y, row| {
            if cancel.is_cancelled() {
                return RowOutcome::Cancel;
            }

            let v = math::pixel_center_coordinate(y, size.height, domain.height);
            for (x_index, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let x = u32::try_from(x_index).unwrap_or(0);
                let u = horizontal
                    .get(x_index)
                    .copied()
                    .unwrap_or_else(|| math::pixel_center_coordinate(x, size.width, domain.width));
                let sample = cell_distances(seed, u, v, &settings);
                let encoded =
                    color_codec::to_rgba8(shade(sample, seed, palette, border, &settings), x, y);

                for (slot, channel) in pixel.iter_mut().zip(encoded.to_array()) {
                    *slot = channel;
                }
            }

            RowOutcome::Continue
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct VoronoiSettings {
    density: f32,
    jitter: f32,
    edge_width: f32,
    edge_anti_alias: f32,
}

fn settings_for(request: &RenderRequest) -> VoronoiSettings {
    let density = request
        .parameters
        .u32(keys::CELL_DENSITY)
        .unwrap_or(DEFAULT_DENSITY)
        .clamp(MINIMUM_DENSITY, MAXIMUM_DENSITY);
    let jitter = request
        .parameters
        .f32(keys::JITTER)
        .unwrap_or(DEFAULT_JITTER)
        .clamp(MINIMUM_JITTER, MAXIMUM_JITTER);
    let edge_width = request
        .parameters
        .f32(keys::EDGE_WIDTH)
        .unwrap_or(DEFAULT_EDGE_WIDTH)
        .clamp(0.0, MAXIMUM_EDGE_WIDTH);
    let density = math::f32_from_u32(density);
    let shorter_edge = math::shorter_edge_f32(request.size).max(1.0);

    VoronoiSettings {
        density,
        jitter,
        edge_width,
        edge_anti_alias: density / shorter_edge,
    }
}

#[derive(Clone, Copy, Debug)]
struct CellSample {
    nearest: f32,
    second: f32,
    cell_x: i64,
    cell_y: i64,
}

#[expect(
    clippy::suboptimal_flops,
    reason = "fixed multiply-add order avoids target-dependent fused operations"
)]
fn cell_distances(seed: u64, x: f32, y: f32, settings: &VoronoiSettings) -> CellSample {
    let base_x = math::i64_from_f32(libm::floorf(x * settings.density));
    let base_y = math::i64_from_f32(libm::floorf(y * settings.density));
    let mut nearest = f32::INFINITY;
    let mut second = f32::INFINITY;
    let mut nearest_x = base_x;
    let mut nearest_y = base_y;
    let mut offset_y = -1_i64;

    while offset_y <= 1 {
        let cell_y = base_y.wrapping_add(offset_y);
        let mut offset_x = -1_i64;
        while offset_x <= 1 {
            let cell_x = base_x.wrapping_add(offset_x);
            let (site_x, site_y) =
                site_position(seed, cell_x, cell_y, settings.jitter, settings.density);
            let delta_x = site_x - x;
            let delta_y = site_y - y;
            let distance = (delta_x * delta_x) + (delta_y * delta_y);

            if distance < nearest {
                second = nearest;
                nearest = distance;
                nearest_x = cell_x;
                nearest_y = cell_y;
            } else if distance < second {
                second = distance;
            }

            offset_x = offset_x.wrapping_add(1);
        }

        offset_y = offset_y.wrapping_add(1);
    }

    CellSample {
        nearest: libm::sqrtf(nearest),
        second: libm::sqrtf(second),
        cell_x: nearest_x,
        cell_y: nearest_y,
    }
}

fn site_position(seed: u64, cell_x: i64, cell_y: i64, jitter: f32, density: f32) -> (f32, f32) {
    let jitter_x = hash::unit_f32(seed, cell_x, cell_y);
    let jitter_y = hash::unit_f32(seed.wrapping_add(SITE_SALT), cell_x, cell_y);
    let offset_x = (jitter_x - HALF) * jitter;
    let offset_y = (jitter_y - HALF) * jitter;
    let site_x = (math::f32_from_i64(cell_x) + HALF + offset_x) / density;
    let site_y = (math::f32_from_i64(cell_y) + HALF + offset_y) / density;

    (site_x, site_y)
}

#[expect(
    clippy::suboptimal_flops,
    reason = "fixed multiply-add order avoids target-dependent fused operations"
)]
fn shade(
    sample: CellSample,
    seed: u64,
    palette: ColorPair,
    border_color: LinearRgba,
    settings: &VoronoiSettings,
) -> LinearRgba {
    let cell_value = hash::unit_f32(seed.wrapping_add(COLOR_SALT), sample.cell_x, sample.cell_y);
    let depth = (sample.nearest * settings.density).clamp(0.0, 1.0);
    let radial = RADIAL_MINIMUM + (RADIAL_RANGE * depth);
    let border = (sample.second - sample.nearest) * settings.density;
    let edge = if settings.edge_width > 0.0 {
        let fade_end = settings.edge_width + settings.edge_anti_alias;
        1.0 - math::smoothstep(settings.edge_width, fade_end, border)
    } else {
        0.0
    };
    let fill = palette.mix(cell_value).scaled(radial);

    fill.mix(border_color, edge)
}

#[cfg(test)]
mod tests;
