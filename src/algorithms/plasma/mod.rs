//! A plasma field built from a fixed set of seeded sine waves.
//!
//! Every pixel evaluates the same bounded wave count, so work per pixel stays constant.
//! Wave frequencies are cycles per shorter-edge unit, and each wave phase derives from the request seed.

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

const DEFAULT_FREQUENCY: f32 = 2.5;
const DEFAULT_WAVES: u32 = 3;
const DEFAULT_TINT: LinearRgba = LinearRgba::opaque(0.55, 0.22, 0.78);
const MINIMUM_WAVES: u32 = 1;
const MAXIMUM_WAVES: u32 = 5;
const TAU: f32 = 6.283_185_5;
const HALF: f32 = 0.5;
const WAVE_SALT: u64 = 0x9A_0000;
const MINIMUM_INTENSITY: f32 = 0.05;
const INTENSITY_RANGE: f32 = 0.95;

/// Unit-length wave directions spread around the circle.
static DIRECTIONS: &[(f32, f32)] = &[
    (1.0, 0.0),
    (0.5, 0.866_025_4),
    (-0.5, 0.866_025_4),
    (-0.866_025_4, -0.5),
    (0.258_819, -0.965_926),
];

static PARAMETERS: &[ParameterSpecification] = &[
    ParameterSpecification {
        key: keys::FREQUENCY,
        label: "Frequency",
        description: "Wave cycles across the shorter edge.",
        group: Some("Structure"),
        unit: Some("cycles"),
        kind: ParameterKind::Float {
            minimum: 0.5,
            maximum: 8.0,
            step: 0.25,
            default: DEFAULT_FREQUENCY,
        },
    },
    ParameterSpecification {
        key: keys::WAVES,
        label: "Waves",
        description: "Sine waves summed into the field.",
        group: Some("Structure"),
        unit: None,
        kind: ParameterKind::Integer {
            minimum: MINIMUM_WAVES,
            maximum: MAXIMUM_WAVES,
            default: DEFAULT_WAVES,
        },
    },
    ParameterSpecification {
        key: keys::TINT,
        label: "Tint",
        description: "Base linear color for the plasma palette.",
        group: Some("Color"),
        unit: None,
        kind: ParameterKind::Color {
            default: DEFAULT_TINT,
        },
    },
];

/// The plasma generator.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default)]
pub struct Plasma;

impl Algorithm for Plasma {
    fn identifier(&self) -> AlgorithmIdentifier {
        AlgorithmIdentifier::new("plasma")
    }

    fn name(&self) -> &'static str {
        "Plasma"
    }

    fn description(&self) -> &'static str {
        "Seeded sine waves that form soft, saturated bands and blobs."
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
        let frequency = request
            .parameters
            .f32(keys::FREQUENCY)
            .unwrap_or(DEFAULT_FREQUENCY);
        let waves = request
            .parameters
            .u32(keys::WAVES)
            .unwrap_or(DEFAULT_WAVES)
            .clamp(MINIMUM_WAVES, MAXIMUM_WAVES);
        let tint = request
            .parameters
            .linear_rgba(keys::TINT)
            .unwrap_or(DEFAULT_TINT);
        let seed = request.seed;
        let domain = request.domain;
        let size = request.size;
        let horizontal = math::pixel_center_coordinates(size.width, domain.width);
        let waves = wave_table(seed, waves);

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
                let value = field(&waves, u, v, frequency);
                let encoded = color_codec::to_rgba8(shade(value, tint), x, y);

                for (slot, channel) in pixel.iter_mut().zip(encoded.to_array()) {
                    *slot = channel;
                }
            }

            RowOutcome::Continue
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct Wave {
    direction_x: f32,
    direction_y: f32,
    phase: f32,
}

fn wave_table(seed: u64, waves: u32) -> Vec<Wave> {
    let count = usize::try_from(waves).unwrap_or(0);
    let mut table = Vec::new();
    if table.try_reserve_exact(count).is_err() {
        return table;
    }

    for index in 0..count {
        let (direction_x, direction_y) = DIRECTIONS.get(index).copied().unwrap_or((1.0, 0.0));
        let wave_index = i64::try_from(index).unwrap_or(0);
        let phase = TAU * hash::unit_f32(seed.wrapping_add(WAVE_SALT), wave_index, 0);
        table.push(Wave {
            direction_x,
            direction_y,
            phase,
        });
    }

    table
}

#[expect(
    clippy::suboptimal_flops,
    reason = "fixed multiply-add order avoids target-dependent fused operations"
)]
fn field(waves: &[Wave], x: f32, y: f32, frequency: f32) -> f32 {
    let mut total = 0.0;

    for wave in waves {
        let projected = (wave.direction_x * x) + (wave.direction_y * y);
        let angle = wave.phase + (TAU * frequency * projected);

        total += libm::sinf(angle);
    }

    let count = math::f32_from_u32(u32::try_from(waves.len()).unwrap_or(1).max(1));
    (HALF * ((total / count) + 1.0)).clamp(0.0, 1.0)
}

#[expect(
    clippy::suboptimal_flops,
    reason = "fixed multiply-add order avoids target-dependent fused operations"
)]
fn shade(value: f32, tint: LinearRgba) -> LinearRgba {
    let intensity = MINIMUM_INTENSITY + (INTENSITY_RANGE * value.clamp(0.0, 1.0));

    LinearRgba::opaque(tint.r * intensity, tint.g * intensity, tint.b * intensity)
}

#[cfg(test)]
mod tests;
