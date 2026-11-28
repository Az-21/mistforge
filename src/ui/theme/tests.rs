//! Consistency tests for shell color and spacing tokens.

use gpui_kit::px;

use super::{
    ACCENT, APP_BACKGROUND, BORDER, DANGER, HEADER_HEIGHT, PANEL_BACKGROUND, PREVIEW_BACKGROUND,
    SIDE_COLUMN_MAX_WIDTH, SIDE_COLUMN_MIN_WIDTH, SIDE_COLUMN_WIDTH, SPACING_LG, SPACING_MD,
    SPACING_SM, SPACING_XL, SPACING_XS, SPACING_XXS, STATUS_BAR_HEIGHT, TEXT_MUTED, TEXT_PRIMARY,
};

#[test]
fn side_column_width_stays_inside_the_documented_range() {
    assert!(
        SIDE_COLUMN_MIN_WIDTH < SIDE_COLUMN_WIDTH,
        "the default side column width should exceed the minimum"
    );
    assert!(
        SIDE_COLUMN_WIDTH < SIDE_COLUMN_MAX_WIDTH,
        "the default side column width should stay below the maximum"
    );
    assert!(
        SIDE_COLUMN_MAX_WIDTH <= px(320.0),
        "side columns should not exceed the planned 320 pixel cap"
    );
    assert!(
        SIDE_COLUMN_MIN_WIDTH >= px(240.0),
        "side columns should not shrink below the planned 240 pixel floor"
    );
}

#[test]
fn shell_regions_have_positive_height() {
    assert!(
        HEADER_HEIGHT > px(0.0),
        "the header region needs a positive height"
    );
    assert!(
        STATUS_BAR_HEIGHT > px(0.0),
        "the status bar needs a positive height"
    );
    assert!(
        STATUS_BAR_HEIGHT < HEADER_HEIGHT,
        "the status bar should stay shorter than the header"
    );
}

#[test]
fn spacing_constants_increase_with_scale() {
    let mut previous = SPACING_XXS;
    for spacing in [SPACING_XS, SPACING_SM, SPACING_MD, SPACING_LG, SPACING_XL] {
        assert!(
            previous < spacing,
            "spacing tokens should increase from extra-extra-small to extra-large"
        );
        previous = spacing;
    }
}

#[test]
fn surfaces_and_text_are_opaque() {
    for (name, color) in [
        ("app background", APP_BACKGROUND),
        ("panel background", PANEL_BACKGROUND),
        ("preview background", PREVIEW_BACKGROUND),
        ("border", BORDER),
        ("text primary", TEXT_PRIMARY),
        ("text muted", TEXT_MUTED),
        ("accent", ACCENT),
        ("danger", DANGER),
    ] {
        assert!(color.a >= 1.0_f32, "{name} should be fully opaque");
    }
}

#[test]
fn readable_text_is_lighter_than_every_surface() {
    for (name, surface) in [
        ("app background", APP_BACKGROUND),
        ("panel background", PANEL_BACKGROUND),
        ("preview background", PREVIEW_BACKGROUND),
    ] {
        assert!(
            TEXT_PRIMARY.l > surface.l,
            "primary text should be lighter than the {name}"
        );
        assert!(
            TEXT_MUTED.l > surface.l,
            "muted text should remain lighter than the {name}"
        );
    }
}
