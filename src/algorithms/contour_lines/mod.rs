//! Topographic contour lines traced from one seeded noise field.
//!
//! Every pixel samples the field and its local slope, so work per pixel stays constant.
//! Line spacing is a fraction of the field range, and the anti-aliased width never drops below one pixel at any resolution.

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

const DEFAULT_FREQUENCY: f32 = 3.0;
const DEFAULT_LINE_SPACING: f32 = 0.08;
const DEFAULT_LINE_WIDTH: f32 = 0.002;
const DEFAULT_GROUND: LinearRgba = LinearRgba::opaque(0.05, 0.08, 0.16);
const DEFAULT_HIGHLAND: LinearRgba = LinearRgba::opaque(0.45, 0.66, 0.9);
const DEFAULT_CONTOUR: LinearRgba = LinearRgba::opaque(0.95, 0.98, 1.0);
const MINIMUM_LINE_SPACING: f32 = 0.02;
const MAXIMUM_LINE_SPACING: f32 = 0.3;
const MINIMUM_LINE_WIDTH: f32 = 0.001;
const MAXIMUM_LINE_WIDTH: f32 = 0.01;
const GRADIENT_STEP: f32 = 0.01;
const MINIMUM_GRADIENT: f32 = 0.000_1;
const HALF: f32 = 0.5;

static PARAMETERS: &[ParameterSpecification] = &[
    ParameterSpecification {
        key: keys::FREQUENCY,
        label: "Frequency",
        description: "Field cycles across the shorter edge.",
        group: Some("Structure"),
        unit: Some("cycles"),
        kind: ParameterKind::Float {
            minimum: 1.0,
            maximum: 12.0,
            step: 0.5,
            default: DEFAULT_FREQUENCY,
        },
    },
    ParameterSpecification {
        key: keys::LINE_SPACING,
        label: "Line Spacing",
        description: "Contour interval as a fraction of the field range.",
        group: Some("Structure"),
        unit: None,
        kind: ParameterKind::Float {
            minimum: MINIMUM_LINE_SPACING,
            maximum: MAXIMUM_LINE_SPACING,
            step: 0.01,
            default: DEFAULT_LINE_SPACING,
        },
    },
    ParameterSpecification {
        key: keys::LINE_WIDTH,
        label: "Line Width",
        description: "Line thickness as a fraction of the shorter edge.",
        group: Some("Structure"),
        unit: None,
        kind: ParameterKind::Float {
            minimum: MINIMUM_LINE_WIDTH,
            maximum: MAXIMUM_LINE_WIDTH,
            step: 0.000_5,
            default: DEFAULT_LINE_WIDTH,
        },
    },
    ParameterSpecification {
        key: keys::PRIMARY,
        label: "Ground",
        description: "Color at the lowest elevation.",
        group: Some("Color"),
        unit: None,
        kind: ParameterKind::Color {
            default: DEFAULT_GROUND,
        },
    },
    ParameterSpecification {
        key: keys::SECONDARY,
        label: "Highland",
        description: "Color at the highest elevation.",
        group: Some("Color"),
        unit: None,
        kind: ParameterKind::Color {
            default: DEFAULT_HIGHLAND,
        },
    },
    ParameterSpecification {
        key: keys::ACCENT,
        label: "Contour",
        description: "Color for the contour lines.",
        group: Some("Color"),
        unit: None,
        kind: ParameterKind::Color {
            default: DEFAULT_CONTOUR,
        },
    },
];

/// The contour line generator.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default)]
pub struct ContourLines;

impl Algorithm for ContourLines {
    fn identifier(&self) -> AlgorithmIdentifier {
        AlgorithmIdentifier::new("contour-lines")
    }

    fn name(&self) -> &'static str {
        "Contour Lines"
    }

    fn description(&self) -> &'static str {
        "Thin elevation contours over a shaded noise field, like a topographic map."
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
        let line_spacing = request
            .parameters
            .f32(keys::LINE_SPACING)
            .unwrap_or(DEFAULT_LINE_SPACING)
            .clamp(MINIMUM_LINE_SPACING, MAXIMUM_LINE_SPACING);
        let line_width = request
            .parameters
            .f32(keys::LINE_WIDTH)
            .unwrap_or(DEFAULT_LINE_WIDTH)
            .clamp(MINIMUM_LINE_WIDTH, MAXIMUM_LINE_WIDTH);
        let palette = ColorPair::new(
            request
                .parameters
                .linear_rgba(keys::PRIMARY)
                .unwrap_or(DEFAULT_GROUND),
            request
                .parameters
                .linear_rgba(keys::SECONDARY)
                .unwrap_or(DEFAULT_HIGHLAND),
        );
        let contour_color = request
            .parameters
            .linear_rgba(keys::ACCENT)
            .unwrap_or(DEFAULT_CONTOUR);
        let seed = request.seed;
        let domain = request.domain;
        let size = request.size;
        let shorter_edge = math::shorter_edge_f32(size).max(1.0);
        let line_pixels = math::anti_aliasing_width(line_width, math::shorter_edge(size));
        let settings = ContourSettings {
            frequency,
            line_spacing,
            half_width: (line_pixels / shorter_edge) * HALF,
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
                let value = contour(seed, u, v, &settings);
                let encoded = color_codec::to_rgba8(shade(value, palette, contour_color), x, y);

                for (slot, channel) in pixel.iter_mut().zip(encoded.to_array()) {
                    *slot = channel;
                }
            }

            RowOutcome::Continue
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct ContourSettings {
    frequency: f32,
    line_spacing: f32,
    half_width: f32,
}

#[derive(Clone, Copy, Debug)]
struct ContourSample {
    height: f32,
    coverage: f32,
}

#[expect(
    clippy::suboptimal_flops,
    reason = "fixed multiply-add order avoids target-dependent fused operations"
)]
fn contour(seed: u64, x: f32, y: f32, settings: &ContourSettings) -> ContourSample {
    let scaled_x = x * settings.frequency;
    let scaled_y = y * settings.frequency;
    let height = noise::value_noise(seed, scaled_x, scaled_y);
    let height_x = noise::value_noise(seed, scaled_x + GRADIENT_STEP, scaled_y);
    let height_y = noise::value_noise(seed, scaled_x, scaled_y + GRADIENT_STEP);

    let gradient_x = ((height_x - height) / GRADIENT_STEP) * settings.frequency;
    let gradient_y = ((height_y - height) / GRADIENT_STEP) * settings.frequency;
    let gradient = libm::sqrtf((gradient_x * gradient_x) + (gradient_y * gradient_y));
    let slope = if gradient > MINIMUM_GRADIENT {
        gradient
    } else {
        MINIMUM_GRADIENT
    };

    let phase = height / settings.line_spacing;
    let fraction = phase - libm::floorf(phase);
    let levels = fraction.min(1.0 - fraction);
    let distance = (levels * settings.line_spacing) / slope;
    let coverage = math::smoothstep(settings.half_width, 0.0, distance);

    ContourSample { height, coverage }
}

fn shade(sample: ContourSample, palette: ColorPair, contour_color: LinearRgba) -> LinearRgba {
    let ground = palette.mix(sample.height.clamp(0.0, 1.0));

    ground.mix(contour_color, sample.coverage)
}

#[cfg(test)]
mod tests;
