//! Registry uniqueness, defaults, and cross-scheduling determinism tests.

use std::collections::BTreeSet;

use rayon::ThreadPoolBuilder;

use super::{algorithms, find};
use crate::algorithms::algorithm::{Algorithm, AlgorithmIdentifier, RenderOutcome};
use crate::algorithms::cancel_token::CancelToken;
use crate::algorithms::canvas::Canvas;
use crate::algorithms::color::LinearRgba;
use crate::algorithms::parameter_key::keys;
use crate::algorithms::parameters::{ParameterKind, ParameterSet, ParameterValue};
use crate::algorithms::render_request::{DomainExtent, PixelSize, RenderRequest};
use crate::algorithms::test_support::{buffers_match, structural_similarity};

fn request_for(
    algorithm: &dyn Algorithm,
    seed: u64,
    size: PixelSize,
    export: PixelSize,
) -> RenderRequest {
    RenderRequest {
        algorithm: algorithm.identifier(),
        seed,
        size,
        domain: DomainExtent::from_export_size(export),
        parameters: ParameterSet::with_defaults(algorithm.parameters()),
    }
}

fn render_in_pool(algorithm: &dyn Algorithm, request: &RenderRequest, threads: usize) -> Vec<u8> {
    let pool = ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .expect("the test pool should build");
    let mut canvas = Canvas::try_new(request.size.width, request.size.height)
        .expect("the test canvas should allocate");
    let cancel = CancelToken::new();
    let outcome = pool.install(|| algorithm.render(request, &mut canvas, &cancel));

    assert_eq!(
        outcome,
        RenderOutcome::Completed,
        "the registry test render should complete"
    );
    canvas.into_rgba()
}

#[test]
fn identifiers_and_names_are_unique() {
    let mut identifiers = BTreeSet::new();
    let mut names = BTreeSet::new();

    for &algorithm in algorithms() {
        assert!(
            identifiers.insert(algorithm.identifier()),
            "algorithm identifiers must be unique"
        );
        assert!(
            names.insert(algorithm.name()),
            "algorithm display names must be unique"
        );
    }
}

#[test]
fn registry_lookup_finds_every_algorithm() {
    for &algorithm in algorithms() {
        let found = find(algorithm.identifier());

        assert!(
            found.is_some(),
            "every registered identifier should resolve"
        );
    }
    assert!(
        find(AlgorithmIdentifier::new("missing")).is_none(),
        "an unknown identifier should not resolve"
    );
}

#[test]
fn semantic_color_slots_affect_every_generator() {
    let test_color = LinearRgba::opaque(1.0, 0.0, 1.0);

    for &algorithm in algorithms() {
        let base = request_for(
            algorithm,
            71,
            PixelSize::new(48, 27),
            PixelSize::new(1920, 1080),
        );
        let base_render = render_in_pool(algorithm, &base, 1);

        for key in [keys::PRIMARY, keys::SECONDARY, keys::ACCENT] {
            if base.parameters.value(key).is_none() {
                continue;
            }
            let mut changed = base.clone();
            assert!(
                changed
                    .parameters
                    .set_value(key, ParameterValue::Color(test_color)),
                "the color slot should accept a test color"
            );
            let changed_render = render_in_pool(algorithm, &changed, 1);

            assert!(
                !buffers_match(&base_render, &changed_render),
                "{} should react to {}",
                algorithm.identifier(),
                key
            );
        }
    }
}

#[test]
fn registry_contains_six_generators() {
    let expected = [
        "ridged-fractal",
        "domain-warp",
        "voronoi-cells",
        "contour-lines",
        "truchet-tiles",
        "halftone-screen",
    ];

    assert_eq!(
        algorithms().len(),
        expected.len(),
        "the registry should contain six generators"
    );
    for identifier in expected {
        assert!(
            find(AlgorithmIdentifier::new(identifier)).is_some(),
            "{identifier} should be registered"
        );
    }
}

#[test]
fn parameter_keys_are_unique_and_resolve() {
    for &algorithm in algorithms() {
        let specifications = algorithm.parameters();
        let parameters = ParameterSet::with_defaults(specifications);
        let mut keys = BTreeSet::new();

        for specification in specifications {
            assert!(
                keys.insert(specification.key),
                "parameter keys must be unique within one algorithm"
            );
            assert!(
                parameters.value(specification.key).is_some(),
                "every declared key should resolve in the default set"
            );
        }
        assert_eq!(
            parameters.len(),
            specifications.len(),
            "the default set should hold one value per specification"
        );
    }
}

#[test]
fn declared_defaults_satisfy_their_ranges() {
    for &algorithm in algorithms() {
        let parameters = ParameterSet::with_defaults(algorithm.parameters());

        for specification in algorithm.parameters() {
            match &specification.kind {
                ParameterKind::Float {
                    minimum, maximum, ..
                } => {
                    let value = parameters
                        .f32(specification.key)
                        .expect("a float default should resolve");
                    assert!(
                        value >= *minimum && value <= *maximum,
                        "the float default for {} should stay inside its range",
                        specification.key
                    );
                    assert!(value.is_finite(), "a float default must stay finite");
                }
                ParameterKind::Integer {
                    minimum, maximum, ..
                } => {
                    let value = parameters
                        .u32(specification.key)
                        .expect("an integer default should resolve");
                    assert!(
                        value >= *minimum && value <= *maximum,
                        "the integer default for {} should stay inside its range",
                        specification.key
                    );
                }
                ParameterKind::Boolean { .. } => {
                    assert!(parameters.bool(specification.key).is_some());
                }
                ParameterKind::Choice { options, .. } => {
                    let index = parameters
                        .choice_index(specification.key)
                        .expect("a choice default should resolve");
                    assert!(
                        index < options.len(),
                        "the choice default for {} should select a declared option",
                        specification.key
                    );
                }
                ParameterKind::Color { .. } => {
                    let color = parameters
                        .linear_rgba(specification.key)
                        .expect("a color default should resolve");
                    assert!(
                        (color.a - 1.0).abs() < f32::EPSILON,
                        "a color default must stay opaque"
                    );
                }
            }
        }
    }
}

#[test]
fn every_algorithm_renders_at_a_tiny_size() {
    for &algorithm in algorithms() {
        let request = request_for(
            algorithm,
            5,
            PixelSize::new(8, 5),
            PixelSize::new(1920, 1080),
        );
        let bytes = render_in_pool(algorithm, &request, 1);

        assert_eq!(bytes.len(), 8 * 5 * 4);
    }
}

#[test]
fn renders_match_across_thread_counts() {
    for &algorithm in algorithms() {
        let request = request_for(
            algorithm,
            31,
            PixelSize::new(96, 54),
            PixelSize::new(1920, 1080),
        );
        let single = render_in_pool(algorithm, &request, 1);
        let four = render_in_pool(algorithm, &request, 4);

        assert!(
            buffers_match(&single, &four),
            "{} must not depend on rayon thread count",
            algorithm.identifier()
        );
    }
}

#[test]
fn cross_resolution_structure_is_preserved() {
    let export = PixelSize::new(3840, 2160);
    let small_size = PixelSize::new(256, 144);
    let large_size = PixelSize::new(512, 288);
    let mut failures = Vec::new();

    for &algorithm in algorithms() {
        let small_request = request_for(algorithm, 44, small_size, export);
        let large_request = request_for(algorithm, 44, large_size, export);
        let small = render_in_pool(algorithm, &small_request, 1);
        let large = render_in_pool(algorithm, &large_request, 1);
        let score = structural_similarity(&small, small_size, &large, large_size)
            .expect("both renders should match their declared sizes");
        let threshold = threshold_for(algorithm.identifier());

        if score < threshold {
            failures.push(format!(
                "{}: {score} below {threshold}",
                algorithm.identifier()
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "cross-resolution scores below threshold: {failures:?}"
    );
}

fn threshold_for(identifier: AlgorithmIdentifier) -> f32 {
    match identifier.as_str() {
        "ridged-fractal" | "domain-warp" => 0.82,
        "voronoi-cells" => 0.88,
        "contour-lines" | "truchet-tiles" => 0.85,
        _ => 0.80,
    }
}

#[test]
fn parameter_keys_are_named() {
    for &algorithm in algorithms() {
        for specification in algorithm.parameters() {
            assert!(
                !specification.key.as_str().is_empty(),
                "a parameter key must never be empty"
            );
        }
    }
}
