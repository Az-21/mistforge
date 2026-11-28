//! Replay metadata round-trip and typed parameter tests.

use std::collections::BTreeMap;

use super::{ExportMetadata, METADATA_SCHEMA, restore_parameters};
use crate::algorithms::algorithm::AlgorithmIdentifier;
use crate::algorithms::color::LinearRgba;
use crate::algorithms::hash;
use crate::algorithms::math;
use crate::algorithms::parameter_key::{ParameterKey, keys};
use crate::algorithms::parameters::{
    ParameterKind, ParameterSet, ParameterSpecification, ParameterValue,
};
use crate::algorithms::registry;
use crate::export::export_rules::{ExportRequest, Resolution, ResolutionPreset};

static BOOLEAN_SPECIFICATIONS: &[ParameterSpecification] = &[ParameterSpecification {
    key: ParameterKey::new("enabled"),
    label: "Enabled",
    description: "A test switch.",
    group: None,
    unit: None,
    kind: ParameterKind::Boolean { default: false },
}];

fn request(algorithm: AlgorithmIdentifier, resolution: Resolution) -> ExportRequest {
    let algorithm =
        registry::find(algorithm).expect("the requested algorithm should be registered");
    let parameters = ParameterSet::with_defaults(algorithm.parameters());

    ExportRequest::for_tile(
        algorithm.identifier(),
        u64::MAX - 3,
        3,
        &parameters,
        resolution,
    )
    .expect("a preset should build an export request")
}

#[test]
fn metadata_round_trips_through_json() {
    let request = request(
        AlgorithmIdentifier::new("noise-field"),
        Resolution::preset(ResolutionPreset::FullHd),
    );
    let metadata = ExportMetadata::new(&request);
    let json = metadata.to_json().expect("metadata should serialize");
    let restored = ExportMetadata::from_json(&json).expect("metadata should deserialize");

    assert_eq!(restored, metadata, "metadata should round-trip unchanged");
    assert_eq!(restored.schema, METADATA_SCHEMA);
    assert_eq!(restored.width, 1920);
    assert_eq!(restored.height, 1080);
    assert_eq!(restored.tile_index, 3);
    assert_eq!(restored.parameters, request.render.parameters);
}

#[test]
fn base_seed_stays_exact_as_a_decimal_string() {
    let request = request(
        AlgorithmIdentifier::new("noise-field"),
        Resolution::preset(ResolutionPreset::FullHd),
    );
    let metadata = ExportMetadata::new(&request);
    let json = metadata.to_json().expect("metadata should serialize");

    assert!(
        json.contains("\"base_seed\":\"18446744073709551612\""),
        "the full u64 base seed should survive JSON as a decimal string"
    );
    assert_eq!(metadata.base_seed_value(), Some(u64::MAX - 3));
    assert_eq!(
        metadata.derived_seed(),
        Some(hash::variation_seed(u64::MAX - 3, 3)),
        "replay should reconstruct the derived seed from the base seed and tile index"
    );
}

#[test]
fn parameter_keys_serialize_alphabetically() {
    let request = request(
        AlgorithmIdentifier::new("noise-field"),
        Resolution::preset(ResolutionPreset::FullHd),
    );
    let metadata = ExportMetadata::new(&request);
    let value = serde_json::to_value(&metadata).expect("metadata should serialize");
    let parameters = value
        .get("parameters")
        .and_then(serde_json::Value::as_object)
        .expect("metadata should contain a parameter object");
    let names: Vec<&str> = parameters.keys().map(String::as_str).collect();
    let mut sorted = names.clone();
    sorted.sort_unstable();

    assert_eq!(
        names, sorted,
        "metadata parameter keys should sort alphabetically rather than follow declaration order"
    );
}

#[test]
fn choices_serialize_their_stable_key_and_colors_serialize_as_arrays() {
    let request = request(
        AlgorithmIdentifier::new("noise-field"),
        Resolution::preset(ResolutionPreset::FullHd),
    );
    let metadata = ExportMetadata::new(&request);
    let value = serde_json::to_value(&metadata).expect("metadata should serialize");
    let parameters = value
        .get("parameters")
        .and_then(serde_json::Value::as_object)
        .expect("metadata should contain a parameter object");
    let choice = parameters
        .get(keys::COLORING.as_str())
        .and_then(serde_json::Value::as_str);
    let tint = parameters
        .get(keys::TINT.as_str())
        .and_then(serde_json::Value::as_array);
    let expected_choice = metadata.parameters.choice(keys::COLORING);
    let expected_tint = metadata
        .parameters
        .linear_rgba(keys::TINT)
        .expect("the tint should resolve");

    assert_eq!(choice, expected_choice);
    assert_eq!(tint.map(Vec::len), Some(4));
    assert_eq!(
        tint.and_then(|components| components.first())
            .and_then(serde_json::Value::as_f64)
            .map(math::f32_from_f64),
        Some(expected_tint.r),
        "color components should round-trip as linear RGBA values"
    );
}

#[test]
fn typed_parameters_round_trip_as_f32_and_integers() {
    let request = request(
        AlgorithmIdentifier::new("ridged-fractal"),
        Resolution::preset(ResolutionPreset::UltraWideQuadHd),
    );
    let metadata = ExportMetadata::new(&request);
    let json = metadata.to_json().expect("metadata should serialize");
    let restored = ExportMetadata::from_json(&json).expect("metadata should deserialize");

    let frequency = restored
        .parameters
        .f32(keys::FREQUENCY)
        .expect("frequency should resolve");
    let source = request
        .render
        .parameters
        .f32(keys::FREQUENCY)
        .expect("frequency should resolve");
    assert_eq!(
        frequency.to_bits(),
        source.to_bits(),
        "float parameters should compare as the f32 values algorithms consume"
    );
    assert_eq!(
        restored.parameters.u32(keys::OCTAVES),
        request.render.parameters.u32(keys::OCTAVES)
    );
    assert_eq!(
        restored.parameters.linear_rgba(keys::TINT),
        request.render.parameters.linear_rgba(keys::TINT)
    );
}

#[test]
fn boolean_values_restore_by_type() {
    let mut raw = BTreeMap::new();
    raw.insert("enabled".to_owned(), serde_json::Value::Bool(true));
    let parameters = restore_parameters(BOOLEAN_SPECIFICATIONS, &raw);

    assert_eq!(parameters.bool(ParameterKey::new("enabled")), Some(true));
}

#[test]
fn missing_parameters_fall_back_to_defaults() {
    let raw = BTreeMap::new();
    let parameters = restore_parameters(BOOLEAN_SPECIFICATIONS, &raw);
    let defaults = ParameterSet::with_defaults(BOOLEAN_SPECIFICATIONS);

    assert_eq!(parameters, defaults);
}

#[test]
fn unknown_algorithms_and_schemas_are_rejected() {
    let request = request(
        AlgorithmIdentifier::new("noise-field"),
        Resolution::preset(ResolutionPreset::FullHd),
    );
    let metadata = ExportMetadata::new(&request);
    let json = metadata.to_json().expect("metadata should serialize");
    let unknown_algorithm = json.replace("\"noise-field\"", "\"missing-algorithm\"");
    let unknown_schema = json.replace("\"schema\":1", "\"schema\":2");

    assert!(ExportMetadata::from_json(&unknown_algorithm).is_err());
    assert!(ExportMetadata::from_json(&unknown_schema).is_err());
}

#[test]
fn stable_choice_keys_survive_a_restored_metadata_set() {
    let request = request(
        AlgorithmIdentifier::new("noise-field"),
        Resolution::preset(ResolutionPreset::FullHd),
    );
    let metadata = ExportMetadata::new(&request);
    let json = metadata.to_json().expect("metadata should serialize");
    let restored = ExportMetadata::from_json(&json).expect("metadata should deserialize");
    let choice = restored.parameters.choice(keys::COLORING);

    assert!(
        matches!(choice, Some(key) if key == "monochrome" || key == "tinted"),
        "a restored choice should use one of the declared stable keys"
    );
    assert_eq!(
        restored.parameters.choice_index(keys::COLORING),
        metadata.parameters.choice_index(keys::COLORING)
    );
}

#[test]
fn color_serialization_keeps_linear_components() {
    let color = LinearRgba::new(0.1, 0.2, 0.3, 1.0);
    let value = serde_json::to_value(ParameterValue::Color(color)).expect("color should serialize");
    let components = value
        .as_array()
        .expect("a color should serialize as an array");

    assert_eq!(components.len(), 4);
    assert_eq!(
        components
            .first()
            .and_then(serde_json::Value::as_f64)
            .map(math::f32_from_f64),
        Some(0.1)
    );
}
