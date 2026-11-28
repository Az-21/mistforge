//! A rotated halftone dot screen driven by a fractal noise field.
//!
//! Each pixel samples one noise value, maps it to a dot radius, and measures the distance to the nearest rotated screen cell center.
//! Dots keep a solid core and a one-pixel fade, so the print texture stays sharp at export resolution.
//! The screen rotation, dot radius, and noise field are all derived from typed parameters.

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
const DEFAULT_OCTAVES: u32 = 2;
const DEFAULT_DENSITY: u32 = 26;
const DEFAULT_SCREEN_ANGLE: f32 = 45.0;
const DEFAULT_DOT_SCALE: f32 = 0.5;
const DEFAULT_INVERT: bool = false;
const DEFAULT_PAPER: LinearRgba = LinearRgba::opaque(0.92, 0.9, 0.84);
const DEFAULT_INK: LinearRgba = LinearRgba::opaque(0.04, 0.06, 0.12);
const MINIMUM_OCTAVES: u32 = 1;
const MAXIMUM_OCTAVES: u32 = 4;
const MINIMUM_DENSITY: u32 = 8;
const MAXIMUM_DENSITY: u32 = 80;
const MINIMUM_DOT_SCALE: f32 = 0.1;
const MAXIMUM_DOT_SCALE: f32 = 0.7;
const HALF: f32 = 0.5;
const DEGREES_PER_RADIAN: f32 = 57.295_78;
const LACUNARITY: f32 = 2.0;
const GAIN: f32 = 0.55;

static PARAMETERS: &[ParameterSpecification] = &[
    ParameterSpecification {
        key: keys::FREQUENCY,
        label: "Frequency",
        description: "Noise cycles across the shorter edge.",
        group: Some("Structure"),
        unit: Some("cycles"),
        kind: ParameterKind::Float {
            minimum: 0.5,
            maximum: 12.0,
            step: 0.25,
            default: DEFAULT_FREQUENCY,
        },
    },
    ParameterSpecification {
        key: keys::OCTAVES,
        label: "Octaves",
        description: "Frequency bands in the noise field.",
        group: Some("Structure"),
        unit: None,
        kind: ParameterKind::Integer {
            minimum: MINIMUM_OCTAVES,
            maximum: MAXIMUM_OCTAVES,
            default: DEFAULT_OCTAVES,
        },
    },
    ParameterSpecification {
        key: keys::CELL_DENSITY,
        label: "Screen Density",
        description: "Dot cells across the shorter edge.",
        group: Some("Structure"),
        unit: Some("cells"),
        kind: ParameterKind::Integer {
            minimum: MINIMUM_DENSITY,
            maximum: MAXIMUM_DENSITY,
            default: DEFAULT_DENSITY,
        },
    },
    ParameterSpecification {
        key: keys::SCREEN_ANGLE,
        label: "Screen Angle",
        description: "Rotation of the dot screen in degrees.",
        group: Some("Structure"),
        unit: Some("deg"),
        kind: ParameterKind::Float {
            minimum: 0.0,
            maximum: 180.0,
            step: 5.0,
            default: DEFAULT_SCREEN_ANGLE,
        },
    },
    ParameterSpecification {
        key: keys::DOT_SCALE,
        label: "Dot Scale",
        description: "Largest dot radius as a fraction of a screen cell.",
        group: Some("Structure"),
        unit: None,
        kind: ParameterKind::Float {
            minimum: MINIMUM_DOT_SCALE,
            maximum: MAXIMUM_DOT_SCALE,
            step: 0.05,
            default: DEFAULT_DOT_SCALE,
        },
    },
    ParameterSpecification {
        key: keys::INVERT,
        label: "Invert",
        description: "Swaps dark and light print tones.",
        group: Some("Color"),
        unit: None,
        kind: ParameterKind::Boolean {
            default: DEFAULT_INVERT,
        },
    },
    ParameterSpecification {
        key: keys::PRIMARY,
        label: "Paper",
        description: "Color for the light print tone.",
        group: Some("Color"),
        unit: None,
        kind: ParameterKind::Color {
            default: DEFAULT_PAPER,
        },
    },
    ParameterSpecification {
        key: keys::SECONDARY,
        label: "Ink",
        description: "Color for the dark print tone.",
        group: Some("Color"),
        unit: None,
        kind: ParameterKind::Color {
            default: DEFAULT_INK,
        },
    },
];

/// The halftone screen generator.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default)]
pub struct HalftoneScreen;

impl Algorithm for HalftoneScreen {
    fn identifier(&self) -> AlgorithmIdentifier {
        AlgorithmIdentifier::new("halftone-screen")
    }

    fn name(&self) -> &'static str {
        "Halftone Screen"
    }

    fn description(&self) -> &'static str {
        "Rotated dot screens that turn a noise field into crisp print texture."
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
        let density = request
            .parameters
            .u32(keys::CELL_DENSITY)
            .unwrap_or(DEFAULT_DENSITY)
            .clamp(MINIMUM_DENSITY, MAXIMUM_DENSITY);
        let angle = request
            .parameters
            .f32(keys::SCREEN_ANGLE)
            .unwrap_or(DEFAULT_SCREEN_ANGLE)
            .clamp(0.0, 180.0);
        let dot_scale = request
            .parameters
            .f32(keys::DOT_SCALE)
            .unwrap_or(DEFAULT_DOT_SCALE)
            .clamp(MINIMUM_DOT_SCALE, MAXIMUM_DOT_SCALE);
        let invert = request
            .parameters
            .bool(keys::INVERT)
            .unwrap_or(DEFAULT_INVERT);
        let palette = ColorPair::new(
            request
                .parameters
                .linear_rgba(keys::PRIMARY)
                .unwrap_or(DEFAULT_PAPER),
            request
                .parameters
                .linear_rgba(keys::SECONDARY)
                .unwrap_or(DEFAULT_INK),
        );
        let density = math::f32_from_u32(density);
        let shorter_edge = math::shorter_edge_f32(request.size).max(1.0);
        let angle = angle / DEGREES_PER_RADIAN;
        let settings = ScreenSettings {
            frequency,
            octaves,
            density,
            cos_angle: libm::cosf(angle),
            sin_angle: libm::sinf(angle),
            dot_scale,
            anti_alias: density / shorter_edge,
            invert,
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
                let coverage = screen_coverage(seed, u, v, &settings);
                let encoded = color_codec::to_rgba8(shade(coverage, palette), x, y);

                for (slot, channel) in pixel.iter_mut().zip(encoded.to_array()) {
                    *slot = channel;
                }
            }

            RowOutcome::Continue
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct ScreenSettings {
    frequency: f32,
    octaves: u32,
    density: f32,
    cos_angle: f32,
    sin_angle: f32,
    dot_scale: f32,
    anti_alias: f32,
    invert: bool,
}

#[expect(
    clippy::suboptimal_flops,
    reason = "fixed multiply-add order avoids target-dependent fused operations"
)]
fn screen_coverage(seed: u64, x: f32, y: f32, settings: &ScreenSettings) -> f32 {
    let field = math::smoothstep(
        0.18,
        0.82,
        noise::fractal(
            seed,
            x,
            y,
            settings.frequency,
            settings.octaves,
            LACUNARITY,
            GAIN,
        ),
    );
    let rotated_x = (x * settings.cos_angle) + (y * settings.sin_angle);
    let rotated_y = (y * settings.cos_angle) - (x * settings.sin_angle);
    let scaled_x = rotated_x * settings.density;
    let scaled_y = rotated_y * settings.density;
    let cell_x = libm::floorf(scaled_x);
    let cell_y = libm::floorf(scaled_y);
    let local_x = scaled_x - cell_x - HALF;
    let local_y = scaled_y - cell_y - HALF;
    let distance = libm::sqrtf((local_x * local_x) + (local_y * local_y));
    let radius = settings.dot_scale * libm::sqrtf(field.clamp(0.0, 1.0));
    let fade_end = radius + settings.anti_alias;
    let coverage = 1.0 - math::smoothstep(radius - settings.anti_alias, fade_end, distance);

    if settings.invert {
        1.0 - coverage
    } else {
        coverage
    }
}

fn shade(coverage: f32, palette: ColorPair) -> LinearRgba {
    palette.mix(coverage)
}

#[cfg(test)]
mod tests;
