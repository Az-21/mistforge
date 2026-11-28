//! Control mapping, decimal derivation, and sanitized edit tests.

use super::{ParameterControl, apply_edit, control_for, decimals_for_step, format_float};
use crate::algorithms::color::LinearRgba;
use crate::algorithms::parameter_key::{ParameterKey, keys};
use crate::algorithms::parameters::{
    ChoiceOption, ParameterKind, ParameterSet, ParameterSpecification, ParameterValue,
};

static CHOICES: &[ChoiceOption] = &[
    ChoiceOption {
        key: "first",
        label: "First",
    },
    ChoiceOption {
        key: "second",
        label: "Second",
    },
];

const FLOAT: ParameterSpecification = ParameterSpecification {
    key: keys::FREQUENCY,
    label: "Frequency",
    description: "A float control.",
    group: None,
    unit: Some("cycles"),
    kind: ParameterKind::Float {
        minimum: 1.0,
        maximum: 8.0,
        step: 0.5,
        default: 4.0,
    },
};

const INTEGER: ParameterSpecification = ParameterSpecification {
    key: keys::OCTAVES,
    label: "Octaves",
    description: "An integer control.",
    group: None,
    unit: None,
    kind: ParameterKind::Integer {
        minimum: 1,
        maximum: 8,
        default: 4,
    },
};

const BOOLEAN: ParameterSpecification = ParameterSpecification {
    key: ParameterKey::new("enabled"),
    label: "Enabled",
    description: "A boolean control.",
    group: None,
    unit: None,
    kind: ParameterKind::Boolean { default: true },
};

const CHOICE: ParameterSpecification = ParameterSpecification {
    key: ParameterKey::new("coloring"),
    label: "Coloring",
    description: "A choice control.",
    group: None,
    unit: None,
    kind: ParameterKind::Choice {
        options: CHOICES,
        default: 0,
    },
};

const COLOR: ParameterSpecification = ParameterSpecification {
    key: keys::PRIMARY,
    label: "Tint",
    description: "A color control.",
    group: None,
    unit: None,
    kind: ParameterKind::Color {
        default: LinearRgba::opaque(0.2, 0.4, 0.8),
    },
};

static SPECIFICATIONS: &[ParameterSpecification] = &[FLOAT, INTEGER, BOOLEAN, CHOICE, COLOR];

#[test]
fn every_parameter_kind_maps_to_a_control() {
    assert_eq!(
        control_for(&SPECIFICATIONS[0]),
        ParameterControl::FloatSlider {
            minimum: 1.0,
            maximum: 8.0,
            step: 0.5,
            decimals: 1,
        }
    );
    assert_eq!(
        control_for(&SPECIFICATIONS[1]),
        ParameterControl::IntegerSlider {
            minimum: 1,
            maximum: 8,
        }
    );
    assert_eq!(
        control_for(&SPECIFICATIONS[2]),
        ParameterControl::BooleanSwitch
    );
    assert_eq!(
        control_for(&SPECIFICATIONS[3]),
        ParameterControl::ChoiceSelector { options: 2 }
    );
    assert_eq!(
        control_for(&SPECIFICATIONS[4]),
        ParameterControl::ColorPicker
    );
}

#[test]
fn fixed_decimals_follow_the_declared_step() {
    assert_eq!(decimals_for_step(1.0), 0);
    assert_eq!(decimals_for_step(0.5), 1);
    assert_eq!(decimals_for_step(0.25), 2);
    assert_eq!(decimals_for_step(0.05), 2);
    assert_eq!(decimals_for_step(0.001), 3);
    assert_eq!(format_float(0.25, 2), "0.25");
    assert_eq!(format_float(4.0, 0), "4");
}

#[test]
fn edited_parameters_are_sanitized_before_scheduling() {
    let mut parameters = ParameterSet::with_defaults(SPECIFICATIONS);

    assert!(apply_edit(
        &mut parameters,
        FLOAT.key,
        ParameterValue::Float(100.0)
    ));
    assert_eq!(parameters.f32(FLOAT.key), Some(8.0));

    assert!(apply_edit(
        &mut parameters,
        FLOAT.key,
        ParameterValue::Float(f32::NAN)
    ));
    assert_eq!(
        parameters.f32(FLOAT.key),
        Some(4.0),
        "a rejected float should fall back to its default"
    );

    assert!(apply_edit(
        &mut parameters,
        INTEGER.key,
        ParameterValue::Integer(99)
    ));
    assert_eq!(parameters.u32(INTEGER.key), Some(8));

    assert!(apply_edit(
        &mut parameters,
        CHOICE.key,
        ParameterValue::Choice(99)
    ));
    assert_eq!(parameters.choice_index(CHOICE.key), Some(1));

    assert!(apply_edit(
        &mut parameters,
        COLOR.key,
        ParameterValue::Color(LinearRgba::new(0.2, 0.4, 0.8, 0.25))
    ));
    assert_eq!(
        parameters.linear_rgba(COLOR.key).map(|color| color.a),
        Some(1.0),
        "color edits should force opaque alpha"
    );

    assert!(
        !apply_edit(
            &mut parameters,
            ParameterKey::new("missing"),
            ParameterValue::Float(1.0)
        ),
        "an undeclared key should be rejected"
    );
}
