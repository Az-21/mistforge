//! Parameter default, sanitization, and serialization tests.

use super::{ChoiceOption, ParameterKind, ParameterSet, ParameterSpecification, ParameterValue};
use crate::algorithms::LinearRgba;
use crate::algorithms::parameter_key::{ParameterKey, keys};

static CHOICES: &[ChoiceOption] = &[
    ChoiceOption {
        key: "slate",
        label: "Slate",
    },
    ChoiceOption {
        key: "ember",
        label: "Ember",
    },
];

static SPECIFICATIONS: &[ParameterSpecification] = &[
    ParameterSpecification {
        key: keys::FREQUENCY,
        label: "Frequency",
        description: "Cycles across the shorter edge.",
        group: Some("Structure"),
        unit: Some("cycles"),
        kind: ParameterKind::Float {
            minimum: 1.0,
            maximum: 8.0,
            step: 0.5,
            default: 4.0,
        },
    },
    ParameterSpecification {
        key: keys::OCTAVES,
        label: "Octaves",
        description: "Number of frequency bands.",
        group: Some("Structure"),
        unit: None,
        kind: ParameterKind::Integer {
            minimum: 1,
            maximum: 8,
            default: 5,
        },
    },
    ParameterSpecification {
        key: ParameterKey::new("invert"),
        label: "Invert",
        description: "Inverts the field.",
        group: None,
        unit: None,
        kind: ParameterKind::Boolean { default: false },
    },
    ParameterSpecification {
        key: ParameterKey::new("coloring"),
        label: "Coloring",
        description: "Selects the output palette.",
        group: Some("Color"),
        unit: None,
        kind: ParameterKind::Choice {
            options: CHOICES,
            default: 1,
        },
    },
    ParameterSpecification {
        key: keys::PRIMARY,
        label: "Tint",
        description: "Base color for the palette.",
        group: Some("Color"),
        unit: None,
        kind: ParameterKind::Color {
            default: LinearRgba::new(0.2, 0.4, 0.8, 0.5),
        },
    },
];

#[test]
fn declaration_order_is_preserved() {
    let parameters = ParameterSet::with_defaults(SPECIFICATIONS);
    let declared: Vec<ParameterKey> = parameters
        .specifications()
        .iter()
        .map(|specification| specification.key)
        .collect();

    assert_eq!(
        declared,
        vec![
            keys::FREQUENCY,
            keys::OCTAVES,
            ParameterKey::new("invert"),
            ParameterKey::new("coloring"),
            keys::PRIMARY,
        ],
        "the parameter pane should iterate the declared order"
    );
}

#[test]
fn defaults_match_the_declared_specifications() {
    let parameters = ParameterSet::with_defaults(SPECIFICATIONS);

    assert_eq!(parameters.len(), SPECIFICATIONS.len());
    assert!(!parameters.is_empty());
    assert_eq!(parameters.f32(keys::FREQUENCY), Some(4.0));
    assert_eq!(parameters.u32(keys::OCTAVES), Some(5));
    assert_eq!(parameters.bool(ParameterKey::new("invert")), Some(false));
    assert_eq!(
        parameters.choice(ParameterKey::new("coloring")),
        Some("ember")
    );
    assert_eq!(
        parameters.choice_index(ParameterKey::new("coloring")),
        Some(1)
    );
    assert_eq!(
        parameters.linear_rgba(keys::PRIMARY).map(|color| color.a),
        Some(1.0),
        "a color default must sanitize to opaque alpha"
    );
}

#[test]
fn typed_accessors_return_none_for_the_wrong_type() {
    let parameters = ParameterSet::with_defaults(SPECIFICATIONS);

    assert_eq!(parameters.u32(keys::FREQUENCY), None);
    assert_eq!(parameters.f32(keys::OCTAVES), None);
    assert_eq!(parameters.choice(keys::PRIMARY), None);
}

#[test]
fn float_values_clamp_and_reject_non_finite_input() {
    let mut parameters = ParameterSet::with_defaults(SPECIFICATIONS);

    assert!(parameters.set_value(keys::FREQUENCY, ParameterValue::Float(-3.0)));
    assert_eq!(parameters.f32(keys::FREQUENCY), Some(1.0));

    assert!(parameters.set_value(keys::FREQUENCY, ParameterValue::Float(100.0)));
    assert_eq!(parameters.f32(keys::FREQUENCY), Some(8.0));

    assert!(parameters.set_value(keys::FREQUENCY, ParameterValue::Float(f32::NAN)));
    assert_eq!(
        parameters.f32(keys::FREQUENCY),
        Some(4.0),
        "NaN should fall back to the declared default"
    );

    assert!(parameters.set_value(keys::FREQUENCY, ParameterValue::Float(f32::INFINITY)));
    assert_eq!(parameters.f32(keys::FREQUENCY), Some(4.0));
}

#[test]
fn integers_clamp_to_the_inclusive_range() {
    let mut parameters = ParameterSet::with_defaults(SPECIFICATIONS);

    assert!(parameters.set_value(keys::OCTAVES, ParameterValue::Integer(0)));
    assert_eq!(parameters.u32(keys::OCTAVES), Some(1));

    assert!(parameters.set_value(keys::OCTAVES, ParameterValue::Integer(99)));
    assert_eq!(parameters.u32(keys::OCTAVES), Some(8));
}

#[test]
fn choice_indices_clamp_to_the_option_count() {
    let mut parameters = ParameterSet::with_defaults(SPECIFICATIONS);

    assert!(parameters.set_value(ParameterKey::new("coloring"), ParameterValue::Choice(99)));
    assert_eq!(
        parameters.choice(ParameterKey::new("coloring")),
        Some("ember")
    );
    assert_eq!(
        parameters.choice_index(ParameterKey::new("coloring")),
        Some(1)
    );

    assert!(parameters.set_value(ParameterKey::new("coloring"), ParameterValue::Choice(0)));
    assert_eq!(
        parameters.choice(ParameterKey::new("coloring")),
        Some("slate")
    );
}

#[test]
fn colors_force_opaque_alpha_and_clamp_channels() {
    let mut parameters = ParameterSet::with_defaults(SPECIFICATIONS);
    let translucent = LinearRgba::new(-2.0, 2.0, 0.5, 0.0);

    assert!(parameters.set_value(keys::PRIMARY, ParameterValue::Color(translucent)));
    let color = parameters
        .linear_rgba(keys::PRIMARY)
        .expect("the tint should remain readable");

    assert!((color.r - 0.0).abs() < f32::EPSILON);
    assert!((color.g - 1.0).abs() < f32::EPSILON);
    assert!((color.b - 0.5).abs() < f32::EPSILON);
    assert!((color.a - 1.0).abs() < f32::EPSILON);
}

#[test]
fn stale_values_fall_back_without_failing_lookups() {
    let mut parameters = ParameterSet::with_defaults(SPECIFICATIONS);

    assert!(parameters.set_value(keys::FREQUENCY, ParameterValue::Integer(3)));
    assert_eq!(
        parameters.f32(keys::FREQUENCY),
        Some(4.0),
        "a value of the wrong type should fall back to the default"
    );

    assert!(
        !parameters.set_value(ParameterKey::new("missing"), ParameterValue::Boolean(true)),
        "an unknown key must be rejected"
    );

    let sanitized = parameters.sanitized(SPECIFICATIONS);
    assert_eq!(sanitized, parameters);
}

#[test]
fn sanitized_drops_values_missing_from_the_new_specifications() {
    let parameters = ParameterSet::with_defaults(SPECIFICATIONS);
    let reduced: &'static [ParameterSpecification] = &[ParameterSpecification {
        key: keys::OCTAVES,
        label: "Octaves",
        description: "Number of frequency bands.",
        group: None,
        unit: None,
        kind: ParameterKind::Integer {
            minimum: 1,
            maximum: 8,
            default: 3,
        },
    }];
    let sanitized = parameters.sanitized(reduced);

    assert_eq!(sanitized.len(), 1);
    assert_eq!(sanitized.u32(keys::OCTAVES), Some(5));
    assert_eq!(sanitized.f32(keys::FREQUENCY), None);
}

#[test]
fn serialization_sorts_keys_and_uses_stable_choice_keys() {
    let parameters = ParameterSet::with_defaults(SPECIFICATIONS);
    let value = serde_json::to_value(&parameters).expect("parameters should serialize");
    let object = value
        .as_object()
        .expect("parameters serialize as an object");
    let keys_in_order: Vec<&String> = object.keys().collect();
    let mut expected = keys_in_order.clone();
    expected.sort();

    assert_eq!(
        keys_in_order, expected,
        "metadata keys should serialize alphabetically"
    );
    assert_eq!(
        object.get(ParameterKey::new("coloring").as_str()),
        Some(&serde_json::Value::String("ember".to_owned())),
        "a choice should serialize by its stable key"
    );
    let tint = object
        .get(keys::PRIMARY.as_str())
        .and_then(serde_json::Value::as_array)
        .expect("a color should serialize as an array");
    assert_eq!(tint.len(), 4, "a color is a four-element linear array");
}
