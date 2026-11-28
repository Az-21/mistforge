//! Identifier and outcome tests.

use super::{Algorithm, AlgorithmIdentifier, RenderOutcome};
use crate::algorithms::cancel_token::CancelToken;
use crate::algorithms::canvas::Canvas;
use crate::algorithms::parameters::ParameterSpecification;
use crate::algorithms::render_request::RenderRequest;

#[test]
fn identifiers_compare_by_their_stable_name() {
    assert_eq!(
        AlgorithmIdentifier::new("ridged-fractal"),
        AlgorithmIdentifier::new("ridged-fractal"),
        "identifiers built from one name should be equal"
    );
    assert_ne!(
        AlgorithmIdentifier::new("ridged-fractal"),
        AlgorithmIdentifier::new("domain-warp"),
        "different names must produce different identifiers"
    );
}

#[test]
fn identifier_display_and_serialization_use_the_name() {
    let identifier = AlgorithmIdentifier::new("ridged-fractal");

    assert_eq!(identifier.to_string(), "ridged-fractal");
    assert_eq!(
        serde_json::to_string(&identifier).expect("the identifier should serialize"),
        "\"ridged-fractal\"",
        "metadata should record the stable identifier string"
    );
}

#[test]
fn render_outcomes_are_comparable() {
    assert_eq!(RenderOutcome::Completed, RenderOutcome::Completed);
    assert_ne!(RenderOutcome::Completed, RenderOutcome::Cancelled);
}

struct Stub;

impl Algorithm for Stub {
    fn identifier(&self) -> AlgorithmIdentifier {
        AlgorithmIdentifier::new("stub")
    }

    fn name(&self) -> &'static str {
        "Stub"
    }

    fn description(&self) -> &'static str {
        "A test-only algorithm."
    }

    fn parameters(&self) -> &'static [ParameterSpecification] {
        &[]
    }

    fn render(
        &self,
        _request: &RenderRequest,
        _canvas: &mut Canvas,
        _cancel: &CancelToken,
    ) -> RenderOutcome {
        RenderOutcome::Completed
    }
}

#[test]
fn the_trait_is_object_safe() {
    fn accepts_dyn(_algorithm: &dyn Algorithm) {}

    accepts_dyn(&Stub);
}
