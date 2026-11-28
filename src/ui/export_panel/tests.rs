//! Export hint and custom resolution tests.

use std::path::Path;

use super::{export_hint_for, parse_custom_resolution};
use crate::algorithms::render_request::PixelSize;
use crate::export::export_rules::{Resolution, ResolutionPreset};

#[test]
fn export_is_disabled_for_each_missing_requirement() {
    let directory = Path::new("C:/exports");

    assert_eq!(
        export_hint_for(true, Some(0), Some(directory), true),
        Some("An export is already running.")
    );
    assert_eq!(
        export_hint_for(false, None, Some(directory), true),
        Some("Select a variation to export.")
    );
    assert_eq!(
        export_hint_for(false, Some(0), None, false),
        Some("Choose an export folder.")
    );
    assert_eq!(
        export_hint_for(false, Some(0), Some(directory), false),
        Some("The export folder is unavailable.")
    );
    assert_eq!(export_hint_for(false, Some(0), Some(directory), true), None);
}

#[test]
fn custom_resolution_text_clamps_to_the_supported_range() {
    let small = parse_custom_resolution("1", "2").expect("nonzero edges should be accepted");
    let large = parse_custom_resolution(" 9000 ", "12000").expect("large edges should clamp");

    assert_eq!(small.size().width, 256);
    assert_eq!(small.size().height, 256);
    assert_eq!(large.size().width, 8192);
    assert_eq!(large.size().height, 8192);
}

#[test]
fn custom_resolution_text_rejects_zero_and_invalid_values() {
    for (width, height) in [("0", "1080"), ("1920", "0"), ("", "1080"), ("1.5", "1080")] {
        assert!(
            parse_custom_resolution(width, height).is_err(),
            "invalid custom text should keep the last valid resolution"
        );
    }
}

#[test]
fn a_valid_custom_resolution_preserves_its_exact_size() {
    let resolution = parse_custom_resolution("1024", "768").expect("valid text should parse");

    assert_eq!(resolution, Resolution::Custom(PixelSize::new(1024, 768)));
    assert_ne!(resolution, Resolution::preset(ResolutionPreset::FullHd));
}
