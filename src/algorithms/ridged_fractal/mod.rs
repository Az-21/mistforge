//! A ridged fractal field with bounded octaves and early termination.
//!
//! Each octave folds a value-noise sample around its midpoint, producing sharp crests that read as mountain ridges or fibrous rock.
//! The amplitude check stops early once a band cannot change an 8-bit channel.

use crate::algorithms::algorithm::{Algorithm, AlgorithmIdentifier, RenderOutcome};
use crate::algorithms::cancel_token::CancelToken;
use crate::algorithms::canvas::{Canvas, RowOutcome};
use crate::algorithms::color as color_codec;
use crate::algorithms::color::LinearRgba;
use crate::algorithms::math;
use crate::algorithms::noise;
use crate::algorithms::palette::ColorPair;
use crate::algorithms::parameter_key::keys;
use crate::algorithms::parameters::{ParameterKind, ParameterSpecification};
use crate::algorithms::render_request::RenderRequest;

const DEFAULT_FREQUENCY: f32 = 4.0;
const DEFAULT_OCTAVES: u32 = 5;
const DEFAULT_LACUNARITY: f32 = 2.0;
const DEFAULT_GAIN: f32 = 0.5;
const DEFAULT_VALLEY: LinearRgba = LinearRgba::opaque(0.1, 0.04, 0.02);
const DEFAULT_CREST: LinearRgba = LinearRgba::opaque(0.95, 0.55, 0.2);
const MINIMUM_OCTAVES: u32 = 1;
const MAXIMUM_OCTAVES: u32 = 8;
const ONE_BYTE_STEP: f32 = 1.0 / 255.0;

static PARAMETERS: &[ParameterSpecification] = &[
    ParameterSpecification {
        key: keys::FREQUENCY,
        label: "Frequency",
        description: "Ridge cycles across the shorter edge.",
        group: Some("Structure"),
        unit: Some("cycles"),
        kind: ParameterKind::Float {
            minimum: 1.0,
            maximum: 16.0,
            step: 0.5,
            default: DEFAULT_FREQUENCY,
        },
    },
    ParameterSpecification {
        key: keys::OCTAVES,
        label: "Octaves",
        description: "Frequency bands summed into the ridge field.",
        group: Some("Structure"),
        unit: None,
        kind: ParameterKind::Integer {
            minimum: MINIMUM_OCTAVES,
            maximum: MAXIMUM_OCTAVES,
            default: DEFAULT_OCTAVES,
        },
    },
    ParameterSpecification {
        key: keys::LACUNARITY,
        label: "Lacunarity",
        description: "Frequency multiplier between adjacent bands.",
        group: Some("Structure"),
        unit: None,
        kind: ParameterKind::Float {
            minimum: 1.5,
            maximum: 3.0,
            step: 0.1,
            default: DEFAULT_LACUNARITY,
        },
    },
    ParameterSpecification {
        key: keys::GAIN,
        label: "Gain",
        description: "Amplitude multiplier between adjacent bands.",
        group: Some("Structure"),
        unit: None,
        kind: ParameterKind::Float {
            minimum: 0.25,
            maximum: 0.8,
            step: 0.05,
            default: DEFAULT_GAIN,
        },
    },
    ParameterSpecification {
        key: keys::PRIMARY,
        label: "Valley",
        description: "Color at the lowest ridge values.",
        group: Some("Color"),
        unit: None,
        kind: ParameterKind::Color {
            default: DEFAULT_VALLEY,
        },
    },
    ParameterSpecification {
        key: keys::SECONDARY,
        label: "Crest",
        description: "Color at the highest ridge values.",
        group: Some("Color"),
        unit: None,
        kind: ParameterKind::Color {
            default: DEFAULT_CREST,
        },
    },
];

/// The ridged fractal generator.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default)]
pub struct RidgedFractal;

impl Algorithm for RidgedFractal {
    fn identifier(&self) -> AlgorithmIdentifier {
        AlgorithmIdentifier::new("ridged-fractal")
    }

    fn name(&self) -> &'static str {
        "Ridged Fractal"
    }

    fn description(&self) -> &'static str {
        "Folded fractal noise with sharp crests for mountain and mineral textures."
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
        let octaves = request
            .parameters
            .u32(keys::OCTAVES)
            .unwrap_or(DEFAULT_OCTAVES)
            .clamp(MINIMUM_OCTAVES, MAXIMUM_OCTAVES);
        let lacunarity = request
            .parameters
            .f32(keys::LACUNARITY)
            .unwrap_or(DEFAULT_LACUNARITY);
        let gain = request.parameters.f32(keys::GAIN).unwrap_or(DEFAULT_GAIN);
        let palette = ColorPair::new(
            request
                .parameters
                .linear_rgba(keys::PRIMARY)
                .unwrap_or(DEFAULT_VALLEY),
            request
                .parameters
                .linear_rgba(keys::SECONDARY)
                .unwrap_or(DEFAULT_CREST),
        );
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
                let value = ridged(seed, u, v, frequency, octaves, lacunarity, gain);
                let encoded = color_codec::to_rgba8(palette.mix(value), x, y);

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
fn ridged(
    seed: u64,
    x: f32,
    y: f32,
    frequency: f32,
    octaves: u32,
    lacunarity: f32,
    gain: f32,
) -> f32 {
    let mut amplitude = 1.0;
    let mut total = 0.0;
    let mut maximum = 0.0;
    let mut current_frequency = frequency;
    let mut octave = 0;

    while octave < octaves {
        let band_seed = seed.wrapping_add(u64::from(octave));
        let sample = noise::value_noise(band_seed, x * current_frequency, y * current_frequency);
        let ridge = 1.0 - libm::fabsf((2.0 * sample) - 1.0);

        total += amplitude * ridge * ridge;
        maximum += amplitude;
        amplitude *= gain;
        if amplitude < ONE_BYTE_STEP {
            break;
        }

        current_frequency *= lacunarity;
        octave = octave.saturating_add(1);
    }

    if maximum > 0.0 {
        (total / maximum).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests;
