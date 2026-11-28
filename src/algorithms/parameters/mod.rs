//! Typed parameter specifications, values, and sanitized parameter sets.
//!
//! Specifications describe every algorithm parameter in stable declaration order, and [`ParameterSet`] stores values parallel to that order so the parameter pane never hard-codes an algorithm's fields.
//! Sanitization clamps ranges, rejects NaN and infinity, clamps choice indices, and forces opaque colors before any render consumes the values.

use std::collections::BTreeMap;

use serde::Serialize;
use serde::ser::{SerializeMap as _, SerializeTuple as _};

use crate::algorithms::color::LinearRgba;
use crate::algorithms::parameter_key::ParameterKey;

/// One selectable choice with a stable key and a display label.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChoiceOption {
    /// Stable key recorded in export metadata.
    pub key: &'static str,
    /// Human-readable label shown in the parameter pane.
    pub label: &'static str,
}

/// The typed shape and default of one parameter.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum ParameterKind {
    /// A continuous value with an inclusive range and a slider step.
    Float {
        /// The inclusive lower bound.
        minimum: f32,
        /// The inclusive upper bound.
        maximum: f32,
        /// The slider and stepper increment.
        step: f32,
        /// The declared default.
        default: f32,
    },
    /// A whole-number value with an inclusive range.
    Integer {
        /// The inclusive lower bound.
        minimum: u32,
        /// The inclusive upper bound.
        maximum: u32,
        /// The declared default.
        default: u32,
    },
    /// A two-state switch.
    Boolean {
        /// The declared default.
        default: bool,
    },
    /// A selection over a fixed set of stable choice keys.
    Choice {
        /// The selectable choices in display order.
        options: &'static [ChoiceOption],
        /// The declared default index.
        default: usize,
    },
    /// A linear-light color. Wallpaper output always forces opaque alpha.
    Color {
        /// The declared default color.
        default: LinearRgba,
    },
}

/// A declared parameter with its label, help text, and typed kind.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq)]
pub struct ParameterSpecification {
    /// Stable key used by algorithms and metadata.
    pub key: ParameterKey,
    /// Human-readable label shown beside the control.
    pub label: &'static str,
    /// One-line explanation shown under the control.
    pub description: &'static str,
    /// Optional section label used to group controls.
    pub group: Option<&'static str>,
    /// Optional unit suffix shown beside numeric values.
    pub unit: Option<&'static str>,
    /// The typed shape, range, and default of the parameter.
    pub kind: ParameterKind,
}

impl ParameterSpecification {
    fn default_value(&self) -> ParameterValue {
        let raw = self.default_value_raw();

        sanitize_value(self, &raw)
    }

    fn default_value_raw(&self) -> ParameterValue {
        match &self.kind {
            ParameterKind::Float {
                default,
                minimum,
                maximum,
                ..
            } => ParameterValue::Float(normalize_float(*default, *minimum, *maximum)),
            ParameterKind::Integer {
                default,
                minimum,
                maximum,
            } => ParameterValue::Integer(normalize_integer(*default, *minimum, *maximum)),
            ParameterKind::Boolean { default } => ParameterValue::Boolean(*default),
            ParameterKind::Choice { default, options } => {
                ParameterValue::Choice(normalize_choice(*default, options.len()))
            }
            ParameterKind::Color { default } => ParameterValue::Color(opaque_color(*default)),
        }
    }
}

/// A typed parameter value.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ParameterValue {
    /// A continuous value.
    Float(f32),
    /// A whole-number value.
    Integer(u32),
    /// A two-state value.
    Boolean(bool),
    /// An index into a choice specification's options.
    Choice(usize),
    /// A linear-light color.
    Color(LinearRgba),
}

impl Serialize for ParameterValue {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match self {
            Self::Float(value) => serializer.serialize_f32(*value),
            Self::Integer(value) => serializer.serialize_u32(*value),
            Self::Boolean(value) => serializer.serialize_bool(*value),
            Self::Choice(index) => serializer.serialize_u64(u64::try_from(*index).unwrap_or(0)),
            Self::Color(color) => {
                let mut tuple = serializer.serialize_tuple(4)?;
                tuple.serialize_element(&color.r)?;
                tuple.serialize_element(&color.g)?;
                tuple.serialize_element(&color.b)?;
                tuple.serialize_element(&color.a)?;
                tuple.end()
            }
        }
    }
}

/// A sanitized set of values held in algorithm declaration order.
#[derive(Clone, Debug, PartialEq)]
pub struct ParameterSet {
    specifications: &'static [ParameterSpecification],
    values: Vec<ParameterValue>,
}

impl ParameterSet {
    /// Builds a set from each specification's sanitized default.
    #[must_use]
    pub fn with_defaults(specifications: &'static [ParameterSpecification]) -> Self {
        let values = specifications
            .iter()
            .map(ParameterSpecification::default_value)
            .collect();

        Self {
            specifications,
            values,
        }
    }

    /// Returns a copy clamped and repaired against the given specifications.
    ///
    /// Values missing from this set fall back to their default.
    /// Values of the wrong type, out of range, non-finite, or referencing a missing choice also fall back rather than failing a render.
    #[must_use]
    pub fn sanitized(&self, specifications: &'static [ParameterSpecification]) -> Self {
        let values = specifications
            .iter()
            .map(|specification| match self.value(specification.key) {
                Some(value) => sanitize_value(specification, value),
                None => specification.default_value(),
            })
            .collect();

        Self {
            specifications,
            values,
        }
    }

    /// Returns the specifications this set was built against.
    #[must_use]
    pub fn specifications(&self) -> &'static [ParameterSpecification] {
        self.specifications
    }

    /// Returns the number of declared parameters.
    #[must_use]
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Reports whether the set declares no parameters.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// Returns the specification for one key.
    #[must_use]
    pub fn specification(&self, key: ParameterKey) -> Option<&ParameterSpecification> {
        self.specifications
            .iter()
            .find(|specification| specification.key == key)
    }

    /// Returns the typed value for one key.
    #[must_use]
    pub fn value(&self, key: ParameterKey) -> Option<&ParameterValue> {
        let index = self
            .specifications
            .iter()
            .position(|specification| specification.key == key)?;

        self.values.get(index)
    }

    /// Returns a float parameter value.
    #[must_use]
    pub fn f32(&self, key: ParameterKey) -> Option<f32> {
        match self.value(key)? {
            ParameterValue::Float(value) => Some(*value),
            _ => None,
        }
    }

    /// Returns an integer parameter value.
    #[must_use]
    pub fn u32(&self, key: ParameterKey) -> Option<u32> {
        match self.value(key)? {
            ParameterValue::Integer(value) => Some(*value),
            _ => None,
        }
    }

    /// Returns a boolean parameter value.
    #[must_use]
    pub fn bool(&self, key: ParameterKey) -> Option<bool> {
        match self.value(key)? {
            ParameterValue::Boolean(value) => Some(*value),
            _ => None,
        }
    }

    /// Returns the stable choice key selected for a parameter.
    #[must_use]
    pub fn choice(&self, key: ParameterKey) -> Option<&str> {
        let index = self.choice_index(key)?;
        let ParameterKind::Choice { options, .. } = &self.specification(key)?.kind else {
            return None;
        };

        options.get(index).map(|option| option.key)
    }

    /// Returns the selected choice index for a parameter.
    #[must_use]
    pub fn choice_index(&self, key: ParameterKey) -> Option<usize> {
        match self.value(key)? {
            ParameterValue::Choice(index) => Some(*index),
            _ => None,
        }
    }

    /// Returns a linear color parameter value.
    #[must_use]
    pub fn linear_rgba(&self, key: ParameterKey) -> Option<LinearRgba> {
        match self.value(key)? {
            ParameterValue::Color(color) => Some(*color),
            _ => None,
        }
    }

    /// Replaces one value after sanitizing it against its specification.
    ///
    /// Returns `false` and changes nothing when the key is not declared.
    #[must_use]
    pub fn set_value(&mut self, key: ParameterKey, value: ParameterValue) -> bool {
        let index = self
            .specifications
            .iter()
            .position(|specification| specification.key == key);

        let Some(index) = index else {
            return false;
        };
        let Some(specification) = self.specifications.get(index) else {
            return false;
        };
        let sanitized = sanitize_value(specification, &value);

        match self.values.get_mut(index) {
            Some(slot) => {
                *slot = sanitized;
                true
            }
            None => false,
        }
    }
}

impl Serialize for ParameterSet {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let mut sorted: BTreeMap<&str, &ParameterValue> = BTreeMap::new();
        for specification in self.specifications {
            if let Some(value) = self.value(specification.key) {
                sorted.insert(specification.key.as_str(), value);
            }
        }

        let mut map = serializer.serialize_map(Some(sorted.len()))?;
        for (key, value) in &sorted {
            if let ParameterValue::Choice(index) = value {
                let choice_key = self
                    .specification(ParameterKey::new(key))
                    .and_then(|specification| match &specification.kind {
                        ParameterKind::Choice { options, .. } => {
                            options.get(*index).map(|option| option.key)
                        }
                        _ => None,
                    })
                    .unwrap_or_default();
                map.serialize_entry(key, choice_key)?;
            } else {
                map.serialize_entry(key, value)?;
            }
        }
        map.end()
    }
}

fn sanitize_value(
    specification: &ParameterSpecification,
    value: &ParameterValue,
) -> ParameterValue {
    match (&specification.kind, value) {
        (
            ParameterKind::Float {
                minimum,
                maximum,
                default,
                ..
            },
            ParameterValue::Float(value),
        ) => {
            let chosen = if value.is_finite() { *value } else { *default };
            ParameterValue::Float(normalize_float(chosen, *minimum, *maximum))
        }
        (
            ParameterKind::Integer {
                minimum, maximum, ..
            },
            ParameterValue::Integer(value),
        ) => ParameterValue::Integer(normalize_integer(*value, *minimum, *maximum)),
        (ParameterKind::Boolean { .. }, ParameterValue::Boolean(value)) => {
            ParameterValue::Boolean(*value)
        }
        (ParameterKind::Choice { options, .. }, ParameterValue::Choice(index)) => {
            ParameterValue::Choice(normalize_choice(*index, options.len()))
        }
        (ParameterKind::Color { .. }, ParameterValue::Color(color)) => {
            ParameterValue::Color(opaque_color(*color))
        }
        _ => specification.default_value_raw(),
    }
}

fn normalize_float(value: f32, minimum: f32, maximum: f32) -> f32 {
    let finite = if value.is_finite() {
        value
    } else if minimum.is_finite() {
        minimum
    } else {
        0.0
    };

    if finite < minimum {
        minimum
    } else if finite > maximum {
        maximum
    } else {
        finite
    }
}

fn normalize_integer(value: u32, minimum: u32, maximum: u32) -> u32 {
    if value < minimum {
        minimum
    } else if value > maximum {
        maximum
    } else {
        value
    }
}

fn normalize_choice(index: usize, option_count: usize) -> usize {
    if option_count == 0 {
        0
    } else {
        index.min(option_count.saturating_sub(1))
    }
}

fn opaque_color(color: LinearRgba) -> LinearRgba {
    LinearRgba::new(
        normalize_unit(color.r),
        normalize_unit(color.g),
        normalize_unit(color.b),
        1.0,
    )
}

fn normalize_unit(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests;
