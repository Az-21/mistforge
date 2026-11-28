//! Preview size, request, cache key, and eviction tests.

use std::sync::Arc;

use super::{
    PREVIEW_LONG_EDGE, PreviewCache, PreviewKey, preview_request, preview_size_for_export,
};
use crate::algorithms::algorithm::{Algorithm as _, AlgorithmIdentifier};
use crate::algorithms::hash;
use crate::algorithms::parameter_key::keys;
use crate::algorithms::parameters::{ParameterSet, ParameterValue};
use crate::algorithms::render_request::{DomainExtent, PixelSize};
use crate::algorithms::ridged_fractal::RidgedFractal;
use crate::export::export_rules::{Resolution, ResolutionPreset};
use crate::render::renderer::RenderedImage;

fn parameters() -> ParameterSet {
    ParameterSet::with_defaults(RidgedFractal.parameters())
}

#[test]
fn same_aspect_resolutions_reuse_one_preview_key_and_size() {
    let full_hd = Resolution::preset(ResolutionPreset::FullHd);
    let ultra_hd = Resolution::preset(ResolutionPreset::UltraHd);
    let parameters = parameters();

    let first = PreviewKey::new(RidgedFractal.identifier(), 7, &parameters, full_hd);
    let second = PreviewKey::new(RidgedFractal.identifier(), 7, &parameters, ultra_hd);

    assert_eq!(
        first, second,
        "same-aspect resolutions should share one preview cache key"
    );
    assert_eq!(
        preview_size_for_export(full_hd.size()),
        preview_size_for_export(ultra_hd.size()),
        "same-aspect presets should share one preview size"
    );
}

#[test]
fn a_different_aspect_invalidates_the_preview_key_and_size() {
    let landscape = Resolution::preset(ResolutionPreset::FullHd);
    let ultrawide = Resolution::preset(ResolutionPreset::UltraWideQuadHd);
    let parameters = parameters();

    let first = PreviewKey::new(RidgedFractal.identifier(), 7, &parameters, landscape);
    let second = PreviewKey::new(RidgedFractal.identifier(), 7, &parameters, ultrawide);

    assert_ne!(
        first, second,
        "a different export aspect should change the preview key"
    );
    assert_ne!(
        preview_size_for_export(landscape.size()),
        preview_size_for_export(ultrawide.size()),
        "a different export aspect should change the preview size"
    );
}

#[test]
fn seed_parameter_and_algorithm_changes_invalidate_the_key() {
    let resolution = Resolution::preset(ResolutionPreset::QuadHd);
    let base = parameters();
    let key = PreviewKey::new(RidgedFractal.identifier(), 11, &base, resolution);

    let seed = PreviewKey::new(RidgedFractal.identifier(), 12, &base, resolution);
    assert_ne!(key, seed, "a new tile seed should invalidate the cache");

    let mut changed = base.clone();
    assert!(changed.set_value(keys::FREQUENCY, ParameterValue::Float(21.0)));
    let parameter = PreviewKey::new(RidgedFractal.identifier(), 11, &changed, resolution);
    assert_ne!(
        key, parameter,
        "a parameter change should invalidate the cache"
    );

    let algorithm = PreviewKey::new(
        AlgorithmIdentifier::new("domain-warp"),
        11,
        &base,
        resolution,
    );
    assert_ne!(
        key, algorithm,
        "an algorithm change should invalidate the cache"
    );
}

#[test]
fn rounded_preview_dimensions_keep_the_exact_export_domain() {
    let resolution = Resolution::preset(ResolutionPreset::UltraWideQuadHd);
    let request = preview_request(
        RidgedFractal.identifier(),
        123,
        4,
        &parameters(),
        resolution,
    )
    .expect("a valid resolution should build a preview request");
    let preview = preview_size_for_export(resolution.size());

    assert_eq!(preview, PixelSize::new(PREVIEW_LONG_EDGE, 201));
    assert_eq!(request.size, preview);
    assert_eq!(
        request.domain,
        DomainExtent::from_export_size(resolution.size()),
        "the preview request should carry the export domain, not a domain derived from rounded preview pixels"
    );
    assert_eq!(
        request.seed,
        hash::variation_seed(123, 4),
        "the preview should use the derived tile seed"
    );
}

#[test]
fn portrait_previews_cap_the_longest_edge() {
    let resolution = Resolution::preset(ResolutionPreset::PortraitFullHd);
    let preview = preview_size_for_export(resolution.size());

    assert_eq!(preview, PixelSize::new(270, 480));
    assert_eq!(preview.height, PREVIEW_LONG_EDGE);
}

#[test]
fn empty_export_sizes_do_not_build_preview_requests() {
    let request = preview_request(
        RidgedFractal.identifier(),
        1,
        0,
        &parameters(),
        Resolution::Custom(PixelSize::new(0, 1080)),
    );

    assert!(request.is_none(), "an empty export size should be rejected");
}

#[test]
fn cache_replaces_evicts_and_retains_current_generations() {
    let resolution = Resolution::preset(ResolutionPreset::FullHd);
    let parameters = parameters();
    let first = PreviewKey::new(RidgedFractal.identifier(), 1, &parameters, resolution);
    let second = PreviewKey::new(RidgedFractal.identifier(), 2, &parameters, resolution);
    let image = Arc::new(RenderedImage::new(PixelSize::new(1, 1), vec![0, 0, 0, 255]));
    let mut cache = PreviewCache::new(1);

    assert!(cache.insert(first, Arc::clone(&image)).is_none());
    assert_eq!(cache.len(), 1);
    let replaced = cache.insert(second, Arc::clone(&image));
    assert!(
        replaced.is_some(),
        "a full cache should report the buffer it evicted"
    );
    assert_eq!(cache.len(), 1);
    assert!(cache.get(first).is_none(), "the evicted key should be gone");
    assert!(cache.get(second).is_some(), "the newest key should remain");

    let mut cache = PreviewCache::new(4);
    assert!(cache.insert(first, Arc::clone(&image)).is_none());
    assert!(cache.insert(second, Arc::clone(&image)).is_none());
    let before_retain = Arc::strong_count(&image);
    cache.retain(&[second]);
    assert_eq!(cache.len(), 1);
    assert!(cache.get(second).is_some());
    assert!(
        cache.get(first).is_none(),
        "a superseded generation should release its buffers"
    );
    assert!(
        Arc::strong_count(&image) < before_retain,
        "dropping a superseded key should release its image buffer"
    );
}
