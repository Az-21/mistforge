//! Domain extent and request serialization tests.

use super::{DomainExtent, PixelSize, RenderRequest};
use crate::algorithms::algorithm::AlgorithmIdentifier;
use crate::algorithms::parameter_key::{ParameterKey, keys};
use crate::algorithms::parameters::{ParameterKind, ParameterSet, ParameterSpecification};

static SPECIFICATIONS: &[ParameterSpecification] = &[ParameterSpecification {
    key: ParameterKey::new("frequency"),
    label: "Frequency",
    description: "Cycles across the shorter edge.",
    group: None,
    unit: Some("cycles"),
    kind: ParameterKind::Float {
        minimum: 1.0,
        maximum: 8.0,
        step: 0.5,
        default: 4.0,
    },
}];

fn sample_request() -> RenderRequest {
    RenderRequest {
        algorithm: AlgorithmIdentifier::new("ridged-fractal"),
        seed: 12_345_678_901_234_567_890,
        size: PixelSize::new(480, 270),
        domain: DomainExtent::from_export_size(PixelSize::new(1920, 1080)),
        parameters: ParameterSet::with_defaults(SPECIFICATIONS),
    }
}

#[test]
fn domain_extent_uses_the_exact_export_size() {
    let extent = DomainExtent::from_export_size(PixelSize::new(2560, 1440));
    assert!((extent.height - 1.0).abs() < f64::EPSILON);
    assert!((extent.width - (2560.0 / 1440.0)).abs() < 0.000_1);
}

#[test]
fn buffer_length_matches_the_pixel_count() {
    assert_eq!(PixelSize::new(4, 3).buffer_len(), Some(48));
    assert_eq!(PixelSize::new(0, 3).buffer_len(), Some(0));
    assert!(
        PixelSize::new(u32::MAX, u32::MAX).buffer_len().is_none(),
        "an overflowing buffer length should be reported instead of wrapping"
    );
}

#[test]
fn request_serializes_deterministically_through_json() {
    let request = sample_request();
    let first = serde_json::to_string(&request).expect("the request should serialize");
    let parsed: serde_json::Value =
        serde_json::from_str(&first).expect("the serialized request should be valid JSON");
    let second = serde_json::to_value(&request).expect("the request should convert to a value");

    assert_eq!(
        parsed, second,
        "a JSON round trip should preserve every serialized field"
    );
    assert_eq!(
        parsed.get("algorithm").and_then(serde_json::Value::as_str),
        Some("ridged-fractal"),
        "the identifier should serialize as its stable string"
    );
    assert_eq!(
        parsed
            .get("parameters")
            .and_then(|parameters| parameters.get(keys::FREQUENCY.as_str()))
            .and_then(serde_json::Value::as_f64),
        Some(4.0),
        "the parameter default should serialize under its stable key"
    );
}
