//! Truchet arc tiles on a seeded square grid.
//!
//! Each grid cell picks one corner from the request seed and draws a quarter-circle arc of half-cell radius around it.
//! The arc keeps a solid core and a one-pixel fade, so the curves stay crisp at any resolution.
//! Every pixel evaluates one cell hash pair and one circle distance, which keeps work per pixel constant.

use crate::algorithms::algorithm::{Algorithm, AlgorithmIdentifier, RenderOutcome};
use crate::algorithms::cancel_token::CancelToken;
use crate::algorithms::canvas::{Canvas, RowOutcome};
use crate::algorithms::color as color_codec;
use crate::algorithms::color::LinearRgba;
use crate::algorithms::hash;
use crate::algorithms::math;
use crate::algorithms::parameter_key::keys;
use crate::algorithms::parameters::{ParameterKind, ParameterSpecification};
use crate::algorithms::render_request::RenderRequest;

const DEFAULT_DENSITY: u32 = 10;
const DEFAULT_LINE_WIDTH: f32 = 0.06;
const DEFAULT_BACKGROUND: LinearRgba = LinearRgba::opaque(0.08, 0.05, 0.02);
const DEFAULT_ARC: LinearRgba = LinearRgba::opaque(0.95, 0.7, 0.3);
const MINIMUM_DENSITY: u32 = 2;
const MAXIMUM_DENSITY: u32 = 32;
const MINIMUM_LINE_WIDTH: f32 = 0.005;
const MAXIMUM_LINE_WIDTH: f32 = 0.15;
const HALF: f32 = 0.5;
const TILE_SALT: u64 = 0x7A_0000;
const COLOR_SALT: u64 = 0xC1_0000;
const ARC_MINIMUM: f32 = 0.55;
const ARC_RANGE: f32 = 0.45;

static PARAMETERS: &[ParameterSpecification] = &[
    ParameterSpecification {
        key: keys::TILE_DENSITY,
        label: "Tile Density",
        description: "Tiles across the shorter edge.",
        group: Some("Structure"),
        unit: Some("tiles"),
        kind: ParameterKind::Integer {
            minimum: MINIMUM_DENSITY,
            maximum: MAXIMUM_DENSITY,
            default: DEFAULT_DENSITY,
        },
    },
    ParameterSpecification {
        key: keys::LINE_WIDTH,
        label: "Line Width",
        description: "Arc thickness in tile units.",
        group: Some("Structure"),
        unit: None,
        kind: ParameterKind::Float {
            minimum: MINIMUM_LINE_WIDTH,
            maximum: MAXIMUM_LINE_WIDTH,
            step: 0.005,
            default: DEFAULT_LINE_WIDTH,
        },
    },
    ParameterSpecification {
        key: keys::PRIMARY,
        label: "Background",
        description: "Color behind the tile arcs.",
        group: Some("Color"),
        unit: None,
        kind: ParameterKind::Color {
            default: DEFAULT_BACKGROUND,
        },
    },
    ParameterSpecification {
        key: keys::SECONDARY,
        label: "Arc",
        description: "Color for the tile arcs.",
        group: Some("Color"),
        unit: None,
        kind: ParameterKind::Color {
            default: DEFAULT_ARC,
        },
    },
];

/// The Truchet arc tile generator.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default)]
pub struct TruchetTiles;

impl Algorithm for TruchetTiles {
    fn identifier(&self) -> AlgorithmIdentifier {
        AlgorithmIdentifier::new("truchet-tiles")
    }

    fn name(&self) -> &'static str {
        "Truchet Tiles"
    }

    fn description(&self) -> &'static str {
        "Seeded quarter-circle arcs that weave into crisp, continuous tile curves."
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
        let density = request
            .parameters
            .u32(keys::TILE_DENSITY)
            .unwrap_or(DEFAULT_DENSITY)
            .clamp(MINIMUM_DENSITY, MAXIMUM_DENSITY);
        let line_width = request
            .parameters
            .f32(keys::LINE_WIDTH)
            .unwrap_or(DEFAULT_LINE_WIDTH)
            .clamp(MINIMUM_LINE_WIDTH, MAXIMUM_LINE_WIDTH);
        let background = request
            .parameters
            .linear_rgba(keys::PRIMARY)
            .unwrap_or(DEFAULT_BACKGROUND);
        let arc_color = request
            .parameters
            .linear_rgba(keys::SECONDARY)
            .unwrap_or(DEFAULT_ARC);
        let density = math::f32_from_u32(density);
        let shorter_edge = math::shorter_edge_f32(request.size).max(1.0);
        let settings = TruchetSettings {
            density,
            half_width: line_width * HALF,
            anti_alias: density / shorter_edge,
        };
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
                let value = tile_value(seed, u, v, &settings);
                let encoded = color_codec::to_rgba8(shade(value, background, arc_color), x, y);

                for (slot, channel) in pixel.iter_mut().zip(encoded.to_array()) {
                    *slot = channel;
                }
            }

            RowOutcome::Continue
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct TruchetSettings {
    density: f32,
    half_width: f32,
    anti_alias: f32,
}

#[derive(Clone, Copy, Debug)]
struct TileSample {
    coverage: f32,
    value: f32,
}

#[expect(
    clippy::suboptimal_flops,
    reason = "fixed multiply-add order avoids target-dependent fused operations"
)]
fn tile_value(seed: u64, x: f32, y: f32, settings: &TruchetSettings) -> TileSample {
    let scaled_x = x * settings.density;
    let scaled_y = y * settings.density;
    let cell_x = math::i64_from_f32(libm::floorf(scaled_x));
    let cell_y = math::i64_from_f32(libm::floorf(scaled_y));
    let local_x = scaled_x - math::f32_from_i64(cell_x);
    let local_y = scaled_y - math::f32_from_i64(cell_y);
    let corner = hash::hash2(seed.wrapping_add(TILE_SALT), cell_x, cell_y) & 3;
    let (corner_x, corner_y) = match corner {
        0 => (0.0, 0.0),
        1 => (1.0, 0.0),
        2 => (1.0, 1.0),
        _ => (0.0, 1.0),
    };
    let delta_x = local_x - corner_x;
    let delta_y = local_y - corner_y;
    let distance = libm::sqrtf((delta_x * delta_x) + (delta_y * delta_y));
    let ring_distance = libm::fabsf(distance - HALF);
    let fade_end = settings.half_width + settings.anti_alias;
    let coverage = 1.0 - math::smoothstep(settings.half_width, fade_end, ring_distance);

    TileSample {
        coverage,
        value: hash::unit_f32(seed.wrapping_add(COLOR_SALT), cell_x, cell_y),
    }
}

#[expect(
    clippy::suboptimal_flops,
    reason = "fixed multiply-add order avoids target-dependent fused operations"
)]
fn shade(sample: TileSample, background: LinearRgba, arc_color: LinearRgba) -> LinearRgba {
    let arc = arc_color.scaled(ARC_MINIMUM + (ARC_RANGE * sample.value));

    background.mix(arc, sample.coverage)
}

#[cfg(test)]
mod tests;
