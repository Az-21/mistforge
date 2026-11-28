//! Conversion and normalized-coordinate tests.

use super::{
    anti_aliasing_width, f32_from_f64, f32_from_i64, f32_from_u32, i64_from_normalized,
    pixel_center_coordinate, pixel_center_coordinates, shorter_edge, shorter_edge_f32,
};
use crate::algorithms::render_request::{DomainExtent, PixelSize};

#[test]
fn numeric_helpers_preserve_representable_values() {
    assert!((f32_from_u32(42) - 42.0).abs() < f32::EPSILON);
    assert!((f32_from_i64(-7) + 7.0).abs() < f32::EPSILON);
    assert!((f32_from_f64(0.25) - 0.25).abs() < f32::EPSILON);
    assert!(
        f32_from_f64(f64::NAN).is_nan(),
        "a NaN cast stays NaN instead of silently becoming zero"
    );
}

#[test]
fn lattice_rounding_uses_the_floor() {
    assert_eq!(i64_from_normalized(1.75), 1, "positive values floor down");
    assert_eq!(i64_from_normalized(-1.25), -2, "negative values floor down");
}

#[test]
fn pixel_centers_map_to_the_same_normalized_point_at_two_resolutions() {
    let extent = DomainExtent::from_export_size(PixelSize::new(1920, 1080));
    let small = pixel_center_coordinate(128, 256, extent.width);
    let large = pixel_center_coordinate(256, 512, extent.width);

    assert!(
        (small - large).abs() < 0.01,
        "the same relative pixel center should map to one normalized coordinate within one pixel"
    );
}

#[test]
fn domain_extent_keeps_the_short_axis_at_one_unit() {
    let landscape = DomainExtent::from_export_size(PixelSize::new(3440, 1440));
    assert!(
        (landscape.height - 1.0).abs() < f64::EPSILON,
        "the shorter axis should span one unit"
    );
    assert!(
        (landscape.width - (3440.0 / 1440.0)).abs() < 0.000_1,
        "the longer axis should span the aspect ratio"
    );

    let portrait = DomainExtent::from_export_size(PixelSize::new(1080, 1920));
    assert!(
        (portrait.width - 1.0).abs() < f64::EPSILON,
        "a portrait shorter axis should span one unit"
    );
    assert!(
        (portrait.height - (1920.0 / 1080.0)).abs() < 0.000_1,
        "a portrait longer axis should span the aspect ratio"
    );
}

#[test]
fn equal_normalized_radii_stay_circular_across_aspect_ratios() {
    for size in [PixelSize::new(1920, 1080), PixelSize::new(3440, 1440)] {
        let extent = DomainExtent::from_export_size(size);
        let horizontal_pixels_per_unit = f64::from(size.width) / extent.width;
        let vertical_pixels_per_unit = f64::from(size.height) / extent.height;

        assert!(
            (horizontal_pixels_per_unit - vertical_pixels_per_unit).abs() < 0.000_1,
            "one shorter-edge unit must cover the same pixel distance on both axes"
        );
        assert!(
            (extent.width.min(extent.height) - 1.0).abs() < f64::EPSILON,
            "the shared unit is the shorter edge"
        );
        assert!(
            extent.width > 1.0,
            "the longer axis should expose extra domain instead of stretching features"
        );
    }
}

#[test]
fn rounded_preview_pixels_keep_the_export_domain() {
    let export = DomainExtent::from_export_size(PixelSize::new(3440, 1440));
    let preview = PixelSize::new(480, 201);

    assert_eq!(
        DomainExtent::from_export_size(PixelSize::new(3440, 1440)),
        export,
        "the export size should define one stable domain"
    );
    assert!(
        (f64::from(preview.width) / f64::from(preview.height) - (3440.0 / 1440.0)).abs() < 0.01,
        "a rounded preview keeps the export aspect within a sampling fraction"
    );
}

#[test]
fn shorter_edge_helpers_ignore_the_orientation() {
    assert_eq!(shorter_edge(PixelSize::new(1920, 1080)), 1080);
    assert_eq!(shorter_edge(PixelSize::new(1080, 1920)), 1080);
    assert!((shorter_edge_f32(PixelSize::new(40, 30)) - 30.0).abs() < f32::EPSILON);
}

#[test]
fn pixel_center_lookup_matches_the_scalar_helper() {
    let extent = DomainExtent::from_export_size(PixelSize::new(3440, 1440));
    let coordinates = pixel_center_coordinates(97, extent.width);

    assert_eq!(
        coordinates.len(),
        97,
        "every horizontal pixel needs one coordinate"
    );
    for (index, coordinate) in coordinates.iter().enumerate() {
        let pixel = u32::try_from(index).expect("the lookup index should fit a u32");
        assert_eq!(
            *coordinate,
            pixel_center_coordinate(pixel, 97, extent.width),
            "the lookup must preserve the scalar mapping exactly"
        );
    }
}

#[test]
fn anti_aliasing_width_has_a_one_pixel_floor() {
    assert!(
        (anti_aliasing_width(0.000_1, 480) - 1.0).abs() < f32::EPSILON,
        "thin features must never fall below one pixel"
    );
    assert!(
        (anti_aliasing_width(0.05, 1000) - 50.0).abs() < 0.001,
        "wider features should scale with the shorter edge"
    );
}
