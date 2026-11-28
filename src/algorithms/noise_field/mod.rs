//! A single-octave coherent noise field with a tinted or monochrome palette.
//!
//! Every pixel costs one value-noise evaluation, so the generator runs in constant work per pixel.
//! Lattice coordinates come from the normalized domain and the request seed, never from pixel indices.

use crate::algorithms::algorithm::{Algorithm, AlgorithmIdentifier, RenderOutcome};
use crate::algorithms::cancel_token::CancelToken;
use crate::algorithms::canvas::{Canvas, RowOutcome};
use crate::algorithms::color as color_codec;
use crate::algorithms::color::LinearRgba;
use crate::algorithms::math;
use crate::algorithms::noise;
use crate::algorithms::parameter_key::keys;
use crate::algorithms::parameters::{ChoiceOption, ParameterKind, ParameterSpecification};
use crate::algorithms::render_request::RenderRequest;

const DEFAULT_FREQUENCY: f32 = 6.0;
const DEFAULT_COLORING: usize = 1;
const DEFAULT_TINT: LinearRgba = LinearRgba::opaque(0.18, 0.45, 0.72);
const TINTED_CHOICE: &str = "tinted";
const MINIMUM_INTENSITY: f32 = 0.03;
const INTENSITY_RANGE: f32 = 0.97;

static COLORING_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        key: "monochrome",
        label: "Monochrome",
    },
    ChoiceOption {
        key: TINTED_CHOICE,
        label: "Tinted",
    },
];

static PARAMETERS: &[ParameterSpecification] = &[
    ParameterSpecification {
        key: keys::FREQUENCY,
        label: "Frequency",
        description: "Noise cycles across the shorter edge.",
        group: Some("Structure"),
        unit: Some("cycles"),
        kind: ParameterKind::Float {
            minimum: 0.5,
            maximum: 24.0,
            step: 0.5,
            default: DEFAULT_FREQUENCY,
        },
    },
    ParameterSpecification {
        key: keys::COLORING,
        label: "Coloring",
        description: "Tints the field or renders it in grayscale.",
        group: Some("Color"),
        unit: None,
        kind: ParameterKind::Choice {
            options: COLORING_OPTIONS,
            default: DEFAULT_COLORING,
        },
    },
    ParameterSpecification {
        key: keys::TINT,
        label: "Tint",
        description: "Base linear color for the tinted palette.",
        group: Some("Color"),
        unit: None,
        kind: ParameterKind::Color {
            default: DEFAULT_TINT,
        },
    },
];

/// The coherent noise field generator.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default)]
pub struct NoiseField;

impl Algorithm for NoiseField {
    fn identifier(&self) -> AlgorithmIdentifier {
        AlgorithmIdentifier::new("noise-field")
    }

    fn name(&self) -> &'static str {
        "Noise Field"
    }

    fn description(&self) -> &'static str {
        "Soft coherent noise that reads as mist, smoke, or brushed texture."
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
        let tint = request
            .parameters
            .linear_rgba(keys::TINT)
            .unwrap_or(DEFAULT_TINT);
        let monochrome = request
            .parameters
            .choice(keys::COLORING)
            .is_some_and(|choice| choice != TINTED_CHOICE);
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
                let value = noise::value_noise(seed, u * frequency, v * frequency);
                let encoded = color_codec::to_rgba8(shade(value, tint, monochrome), x, y);

                for (slot, channel) in pixel.iter_mut().zip(encoded.to_array()) {
                    *slot = channel;
                }
            }

            RowOutcome::Continue
        })
    }
}

#[expect(
    clippy::suboptimal_flops,
    reason = "fixed multiply-add order avoids target-dependent fused operations"
)]
fn shade(value: f32, tint: LinearRgba, monochrome: bool) -> LinearRgba {
    let intensity = MINIMUM_INTENSITY + (INTENSITY_RANGE * value.clamp(0.0, 1.0));

    if monochrome {
        LinearRgba::opaque(intensity, intensity, intensity)
    } else {
        LinearRgba::opaque(tint.r * intensity, tint.g * intensity, tint.b * intensity)
    }
}

#[cfg(test)]
mod tests;
