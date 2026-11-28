//! Replay metadata embedded in every exported PNG.
//!
//! The payload records the algorithm identifier, the editable base seed as a decimal string, the zero-based tile index, the image dimensions, and every parameter value.
//! Parameter keys serialize through a sorted map, choices serialize their stable key, and colors serialize as four linear RGBA components.
//! Deserialization resolves the algorithm through the registry so typed parameter values and choices round-trip.

use std::collections::BTreeMap;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};

use crate::algorithms::algorithm::AlgorithmIdentifier;
use crate::algorithms::color::LinearRgba;
use crate::algorithms::hash;
use crate::algorithms::math;
use crate::algorithms::parameters::{
    ParameterKind, ParameterSet, ParameterSpecification, ParameterValue,
};
use crate::algorithms::registry;
use crate::export::export_rules::ExportRequest;

/// The metadata schema written by this build.
pub const METADATA_SCHEMA: u32 = 1;

/// The `iTXt` keyword carrying the JSON payload.
pub const METADATA_KEYWORD: &str = "mistforge";

/// The replay description stored with an exported image.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ExportMetadata {
    /// The metadata schema version.
    pub schema: u32,
    /// The stable algorithm identifier.
    pub algorithm: AlgorithmIdentifier,
    /// The editable base seed as a decimal string so JSON tools keep full precision.
    pub base_seed: String,
    /// The zero-based variation index.
    pub tile_index: u32,
    /// The image width in pixels.
    pub width: u32,
    /// The image height in pixels.
    pub height: u32,
    /// Every parameter value in declaration order, serialized through sorted keys.
    pub parameters: ParameterSet,
}

impl ExportMetadata {
    /// Builds metadata for one export request.
    #[must_use]
    pub fn new(request: &ExportRequest) -> Self {
        Self {
            schema: METADATA_SCHEMA,
            algorithm: request.render.algorithm,
            base_seed: request.base_seed.to_string(),
            tile_index: request.tile_index,
            width: request.render.size.width,
            height: request.render.size.height,
            parameters: request.render.parameters.clone(),
        }
    }

    /// Parses the recorded base seed.
    #[must_use]
    pub fn base_seed_value(&self) -> Option<u64> {
        self.base_seed.parse::<u64>().ok()
    }

    /// Reconstructs the derived tile seed from the recorded base seed and zero-based tile index.
    #[must_use]
    pub fn derived_seed(&self) -> Option<u64> {
        Some(hash::variation_seed(
            self.base_seed_value()?,
            self.tile_index,
        ))
    }

    /// Serializes the metadata to compact JSON.
    ///
    /// # Errors
    ///
    /// Returns the underlying JSON failure when a parameter or field cannot be serialized.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    /// Deserializes metadata from a JSON payload.
    ///
    /// # Errors
    ///
    /// Returns the underlying JSON failure when the payload is malformed, uses another schema, or names an unregistered algorithm.
    pub fn from_json(text: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(text)
    }
}

#[derive(Deserialize)]
struct RawExportMetadata {
    schema: u32,
    algorithm: String,
    base_seed: String,
    tile_index: u32,
    width: u32,
    height: u32,
    parameters: BTreeMap<String, serde_json::Value>,
}

impl<'de> Deserialize<'de> for ExportMetadata {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = RawExportMetadata::deserialize(deserializer)?;
        if raw.schema != METADATA_SCHEMA {
            return Err(D::Error::custom(format!(
                "unsupported metadata schema {}",
                raw.schema
            )));
        }

        let algorithm = registry::algorithms()
            .iter()
            .find(|algorithm| algorithm.identifier().as_str() == raw.algorithm)
            .copied()
            .ok_or_else(|| D::Error::custom(format!("unknown algorithm {}", raw.algorithm)))?;
        let parameters = restore_parameters(algorithm.parameters(), &raw.parameters);

        Ok(Self {
            schema: raw.schema,
            algorithm: algorithm.identifier(),
            base_seed: raw.base_seed,
            tile_index: raw.tile_index,
            width: raw.width,
            height: raw.height,
            parameters,
        })
    }
}

fn restore_parameters(
    specifications: &'static [ParameterSpecification],
    raw: &BTreeMap<String, serde_json::Value>,
) -> ParameterSet {
    let mut parameters = ParameterSet::with_defaults(specifications);

    for specification in specifications {
        let Some(value) = raw.get(specification.key.as_str()) else {
            continue;
        };
        let Some(restored) = restore_value(specification, value) else {
            continue;
        };
        if !parameters.set_value(specification.key, restored) {
            tracing::debug!(
                key = specification.key.as_str(),
                "export metadata parameter did not resolve"
            );
        }
    }

    parameters
}

fn restore_value(
    specification: &ParameterSpecification,
    value: &serde_json::Value,
) -> Option<ParameterValue> {
    match (&specification.kind, value) {
        (ParameterKind::Float { .. }, serde_json::Value::Number(number)) => {
            Some(ParameterValue::Float(math::f32_from_f64(number.as_f64()?)))
        }
        (ParameterKind::Integer { .. }, serde_json::Value::Number(number)) => Some(
            ParameterValue::Integer(u32::try_from(number.as_u64()?).ok()?),
        ),
        (ParameterKind::Boolean { .. }, serde_json::Value::Bool(flag)) => {
            Some(ParameterValue::Boolean(*flag))
        }
        (ParameterKind::Choice { options, .. }, serde_json::Value::String(key)) => options
            .iter()
            .position(|option| option.key == key)
            .map(ParameterValue::Choice),
        (ParameterKind::Color { .. }, serde_json::Value::Array(components)) => {
            color_from_components(components)
        }
        _ => None,
    }
}

fn color_from_components(components: &[serde_json::Value]) -> Option<ParameterValue> {
    let red = component(components.first()?)?;
    let green = component(components.get(1)?)?;
    let blue = component(components.get(2)?)?;
    let alpha = component(components.get(3)?)?;

    Some(ParameterValue::Color(LinearRgba::new(
        red, green, blue, alpha,
    )))
}

fn component(value: &serde_json::Value) -> Option<f32> {
    Some(math::f32_from_f64(value.as_f64()?))
}

#[cfg(test)]
mod tests;
