//! Domain-warped noise that folds a base field through bounded warp passes.
//!
//! Each pixel evaluates fBm for the warp offsets of every pass and one final field.
//! Passes and octaves are capped, and the unit gradient table is built once per render with `libm` so no transcendental runs in the pixel loop.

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

const DEFAULT_FREQUENCY: f32 = 2.5;
const DEFAULT_OCTAVES: u32 = 4;
const DEFAULT_LACUNARITY: f32 = 2.0;
const DEFAULT_GAIN: f32 = 0.55;
const DEFAULT_WARP_STRENGTH: f32 = 0.35;
const DEFAULT_WARP_PASSES: u32 = 2;
const DEFAULT_SHADOW: LinearRgba = LinearRgba::opaque(0.02, 0.08, 0.07);
const DEFAULT_HIGHLIGHT: LinearRgba = LinearRgba::opaque(0.3, 0.9, 0.7);
const MINIMUM_OCTAVES: u32 = 1;
const MAXIMUM_OCTAVES: u32 = 6;
const MINIMUM_WARP_PASSES: u32 = 1;
const MAXIMUM_WARP_PASSES: u32 = 3;
const GRADIENT_TABLE_SIZE: usize = 256;
const GRADIENT_LAST_INDEX: f32 = 255.0;
const TAU: f32 = 6.283_185_5;
const FINAL_SEED_OFFSET: u64 = 0xF1_0000;
const HALF: f32 = 0.5;

static PARAMETERS: &[ParameterSpecification] = &[
    ParameterSpecification {
        key: keys::FREQUENCY,
        label: "Frequency",
        description: "Field cycles across the shorter edge.",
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
        key: keys::OCTAVES,
        label: "Octaves",
        description: "Frequency bands summed into each field.",
        group: Some("Structure"),
        unit: None,
        kind: ParameterKind::Integer {
            minimum: MINIMUM_OCTAVES,
            maximum: MAXIMUM_OCTAVES,
            default: DEFAULT_OCTAVES,
        },
    },
    ParameterSpecification {
        key: keys::WARP_STRENGTH,
        label: "Warp Strength",
        description: "Displacement as a fraction of the shorter edge.",
        group: Some("Warp"),
        unit: None,
        kind: ParameterKind::Float {
            minimum: 0.0,
            maximum: 1.0,
            step: 0.05,
            default: DEFAULT_WARP_STRENGTH,
        },
    },
    ParameterSpecification {
        key: keys::WARP_PASSES,
        label: "Warp Passes",
        description: "Number of offsets applied before the final field.",
        group: Some("Warp"),
        unit: None,
        kind: ParameterKind::Integer {
            minimum: MINIMUM_WARP_PASSES,
            maximum: MAXIMUM_WARP_PASSES,
            default: DEFAULT_WARP_PASSES,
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
            maximum: 2.8,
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
            minimum: 0.3,
            maximum: 0.75,
            step: 0.05,
            default: DEFAULT_GAIN,
        },
    },
    ParameterSpecification {
        key: keys::PRIMARY,
        label: "Shadow",
        description: "Color at the lowest warped values.",
        group: Some("Color"),
        unit: None,
        kind: ParameterKind::Color {
            default: DEFAULT_SHADOW,
        },
    },
    ParameterSpecification {
        key: keys::SECONDARY,
        label: "Highlight",
        description: "Color at the highest warped values.",
        group: Some("Color"),
        unit: None,
        kind: ParameterKind::Color {
            default: DEFAULT_HIGHLIGHT,
        },
    },
];

/// The domain-warp generator.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default)]
pub struct DomainWarp;

impl Algorithm for DomainWarp {
    fn identifier(&self) -> AlgorithmIdentifier {
        AlgorithmIdentifier::new("domain-warp")
    }

    fn name(&self) -> &'static str {
        "Domain Warp"
    }

    fn description(&self) -> &'static str {
        "Noise folded through displaced coordinates for flowing marble and liquid forms."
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
        let warp_strength = request
            .parameters
            .f32(keys::WARP_STRENGTH)
            .unwrap_or(DEFAULT_WARP_STRENGTH);
        let warp_passes = request
            .parameters
            .u32(keys::WARP_PASSES)
            .unwrap_or(DEFAULT_WARP_PASSES)
            .clamp(MINIMUM_WARP_PASSES, MAXIMUM_WARP_PASSES);
        let palette = ColorPair::new(
            request
                .parameters
                .linear_rgba(keys::PRIMARY)
                .unwrap_or(DEFAULT_SHADOW),
            request
                .parameters
                .linear_rgba(keys::SECONDARY)
                .unwrap_or(DEFAULT_HIGHLIGHT),
        );
        let seed = request.seed;
        let domain = request.domain;
        let size = request.size;
        let gradients = GradientTable::new();
        let settings = WarpSettings {
            frequency,
            octaves,
            lacunarity,
            gain,
            strength: warp_strength,
            passes: warp_passes,
        };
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
                let value = warp_field(seed, u, v, &settings, &gradients);
                let encoded = color_codec::to_rgba8(palette.mix(value), x, y);

                for (slot, channel) in pixel.iter_mut().zip(encoded.to_array()) {
                    *slot = channel;
                }
            }

            RowOutcome::Continue
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct WarpSettings {
    frequency: f32,
    octaves: u32,
    lacunarity: f32,
    gain: f32,
    strength: f32,
    passes: u32,
}

#[expect(
    clippy::suboptimal_flops,
    reason = "fixed multiply-add order avoids target-dependent fused operations"
)]
fn warp_field(
    seed: u64,
    x: f32,
    y: f32,
    settings: &WarpSettings,
    gradients: &GradientTable,
) -> f32 {
    let mut warp_x = x;
    let mut warp_y = y;
    let mut pass = 0;

    while pass < settings.passes {
        let pass_offset = u64::from(pass).wrapping_mul(2);
        let offset_x = noise::fractal(
            seed.wrapping_add(pass_offset).wrapping_add(101),
            warp_x,
            warp_y,
            settings.frequency,
            settings.octaves,
            settings.lacunarity,
            settings.gain,
        );
        let offset_y = noise::fractal(
            seed.wrapping_add(pass_offset).wrapping_add(202),
            warp_x + 5.2,
            warp_y - 3.7,
            settings.frequency,
            settings.octaves,
            settings.lacunarity,
            settings.gain,
        );
        let (first_x, first_y) = gradients.sample(offset_x);
        let (second_x, second_y) = gradients.sample(offset_y);

        warp_x += settings.strength * ((first_x + second_x) * HALF);
        warp_y += settings.strength * ((first_y + second_y) * HALF);
        pass = pass.saturating_add(1);
    }

    noise::fractal(
        seed.wrapping_add(FINAL_SEED_OFFSET),
        warp_x,
        warp_y,
        settings.frequency,
        settings.octaves,
        settings.lacunarity,
        settings.gain,
    )
}

struct GradientTable {
    entries: Vec<(f32, f32)>,
}

impl GradientTable {
    fn new() -> Self {
        let mut entries = Vec::with_capacity(GRADIENT_TABLE_SIZE);
        let count = math::f32_from_u32(u32::try_from(GRADIENT_TABLE_SIZE).unwrap_or(1));

        for index in 0..GRADIENT_TABLE_SIZE {
            let step = math::f32_from_u32(u32::try_from(index).unwrap_or(0)) / count;
            let angle = TAU * step;
            entries.push((libm::cosf(angle), libm::sinf(angle)));
        }

        Self { entries }
    }

    fn sample(&self, value: f32) -> (f32, f32) {
        let index = math::usize_from_f32((value.clamp(0.0, 1.0) * GRADIENT_LAST_INDEX).round());

        self.entries.get(index).copied().unwrap_or((1.0, 0.0))
    }
}

#[cfg(test)]
mod tests;
