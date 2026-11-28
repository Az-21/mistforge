//! Preset coverage, custom clamping, and aspect handling tests.

use std::path::PathBuf;

use super::{
    AspectRatio, ExportFormat, ExportRequest, ExportRules, MAX_CUSTOM_EDGE, MIN_CUSTOM_EDGE,
    Resolution, ResolutionError, ResolutionPreset,
};
use crate::algorithms::algorithm::AlgorithmIdentifier;
use crate::algorithms::hash;
use crate::algorithms::parameters::ParameterSet;
use crate::algorithms::registry;
use crate::algorithms::render_request::{DomainExtent, PixelSize};

#[test]
fn every_preset_is_listed_with_its_exact_size() {
    let expected = [
        ResolutionPreset::FullHd,
        ResolutionPreset::QuadHd,
        ResolutionPreset::UltraWideQuadHd,
        ResolutionPreset::UltraHd,
        ResolutionPreset::PortraitFullHd,
    ];

    assert_eq!(
        ResolutionPreset::ALL,
        expected,
        "the preset list should cover every supported wallpaper size in display order"
    );
    assert_eq!(ResolutionPreset::FullHd.size(), PixelSize::new(1920, 1080));
    assert_eq!(ResolutionPreset::QuadHd.size(), PixelSize::new(2560, 1440));
    assert_eq!(
        ResolutionPreset::UltraWideQuadHd.size(),
        PixelSize::new(3440, 1440)
    );
    assert_eq!(ResolutionPreset::UltraHd.size(), PixelSize::new(3840, 2160));
    assert_eq!(
        ResolutionPreset::PortraitFullHd.size(),
        PixelSize::new(1080, 1920)
    );
}

#[test]
fn custom_sizes_clamp_to_the_supported_range() {
    let small = Resolution::try_custom(1, 2).expect("nonzero custom sizes should be accepted");
    let large =
        Resolution::try_custom(9000, 12_000).expect("nonzero custom sizes should be accepted");

    assert_eq!(
        small.size(),
        PixelSize::new(MIN_CUSTOM_EDGE, MIN_CUSTOM_EDGE),
        "tiny nonzero edges should clamp up to the minimum"
    );
    assert_eq!(
        large.size(),
        PixelSize::new(MAX_CUSTOM_EDGE, MAX_CUSTOM_EDGE),
        "oversized edges should clamp down to the maximum"
    );
    assert!(small.is_custom(), "a clamped size should remain custom");
}

#[test]
fn custom_sizes_reject_zero() {
    assert!(matches!(
        Resolution::try_custom(0, 1080),
        Err(ResolutionError::ZeroEdge)
    ));
    assert!(matches!(
        Resolution::try_custom(1920, 0),
        Err(ResolutionError::ZeroEdge)
    ));
}

#[test]
fn same_aspect_presets_share_one_domain_extent() {
    let full_hd = Resolution::preset(ResolutionPreset::FullHd);
    let quad_hd = Resolution::preset(ResolutionPreset::QuadHd);
    let ultra_hd = Resolution::preset(ResolutionPreset::UltraHd);

    assert_eq!(
        full_hd.aspect_ratio(),
        quad_hd.aspect_ratio(),
        "1920x1080 and 2560x1440 should share one exact aspect ratio"
    );
    assert_eq!(
        full_hd.aspect_ratio(),
        ultra_hd.aspect_ratio(),
        "1920x1080 and 3840x2160 should share one exact aspect ratio"
    );
    assert_eq!(
        full_hd.domain(),
        ultra_hd.domain(),
        "same-aspect presets should share one normalized domain"
    );
    assert_eq!(
        AspectRatio::from_size(PixelSize::new(3440, 1440)),
        Resolution::preset(ResolutionPreset::UltraWideQuadHd).aspect_ratio(),
        "the ultrawide preset should preserve its 21:9 ratio"
    );
    assert_ne!(
        full_hd.aspect_ratio(),
        Resolution::preset(ResolutionPreset::UltraWideQuadHd).aspect_ratio(),
        "different aspects should remain distinct"
    );
}

#[test]
fn portrait_preset_stays_distinct_from_landscape() {
    let landscape = Resolution::preset(ResolutionPreset::FullHd);
    let portrait = Resolution::preset(ResolutionPreset::PortraitFullHd);

    assert_eq!(portrait.aspect_ratio().horizontal(), 9);
    assert_eq!(portrait.aspect_ratio().vertical(), 16);
    assert_ne!(landscape.aspect_ratio(), portrait.aspect_ratio());
}

#[test]
fn export_requests_keep_the_base_seed_and_zero_based_tile_index() {
    let algorithm = registry::algorithms()
        .first()
        .copied()
        .expect("the registry should contain an algorithm");
    let parameters = ParameterSet::with_defaults(algorithm.parameters());
    let resolution = Resolution::preset(ResolutionPreset::FullHd);
    let request = ExportRequest::for_tile(
        algorithm.identifier(),
        u64::MAX - 1,
        4,
        &parameters,
        resolution,
    )
    .expect("a preset size should build an export request");

    assert_eq!(request.base_seed, u64::MAX - 1);
    assert_eq!(request.tile_index, 4);
    assert_eq!(request.render.algorithm, algorithm.identifier());
    assert_eq!(request.render.seed, hash::variation_seed(u64::MAX - 1, 4));
    assert_eq!(request.render.size, PixelSize::new(1920, 1080));
    assert_eq!(
        request.render.domain,
        DomainExtent::from_export_size(PixelSize::new(1920, 1080))
    );
    assert_eq!(request.render.parameters, parameters);
}

#[test]
fn export_rules_build_one_variation_with_a_png_format() {
    let algorithm = registry::algorithms()
        .first()
        .copied()
        .expect("the registry should contain an algorithm");
    let parameters = ParameterSet::with_defaults(algorithm.parameters());
    let resolution = Resolution::preset(ResolutionPreset::QuadHd);
    let rules = ExportRules::new(resolution, Some(PathBuf::from("exports")));
    let request = rules
        .request(algorithm.identifier(), 11, 2, &parameters)
        .expect("the rules should build a request");

    assert_eq!(rules.format, ExportFormat::Png);
    assert_eq!(ExportFormat::Png.label(), "PNG");
    assert_eq!(request.tile_index, 2);
    assert_eq!(request.base_seed, 11);
    assert_eq!(request.render.size, PixelSize::new(2560, 1440));
}

#[test]
fn export_requests_reject_an_index_that_does_not_fit_a_u32() {
    let algorithm = registry::algorithms()
        .first()
        .copied()
        .expect("the registry should contain an algorithm");
    let parameters = ParameterSet::with_defaults(algorithm.parameters());
    let Some(oversized) = usize::try_from(u32::MAX)
        .ok()
        .and_then(|maximum| maximum.checked_add(1))
    else {
        return;
    };

    assert!(
        ExportRequest::for_tile(
            AlgorithmIdentifier::new("noise-field"),
            1,
            oversized,
            &parameters,
            Resolution::preset(ResolutionPreset::FullHd),
        )
        .is_none(),
        "an index beyond u32 should not construct an export request"
    );
}
