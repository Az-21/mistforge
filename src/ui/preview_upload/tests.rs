//! Channel order and buffer validation tests for the preview upload helper.

use super::preview_render_image;

#[test]
fn upload_helper_swaps_rgba_to_the_bgra_order_gpui_expects() {
    let rgba = [
        1_u8, 2, 3, 255, // opaque red-ish pixel
        4, 5, 6, 128, // translucent pixel with a distinct alpha
    ];

    let image = preview_render_image(2, 1, &rgba).expect("a matching buffer should build an image");
    let bytes = image.as_bytes(0).expect("the frame should expose bytes");

    assert_eq!(
        bytes,
        &[3, 2, 1, 255, 6, 5, 4, 128],
        "the helper should swap red and blue while preserving green and alpha"
    );
}

#[test]
fn upload_helper_reports_the_requested_dimensions() {
    let rgba = [10_u8, 20, 30, 255];
    let image = preview_render_image(1, 1, &rgba).expect("a matching buffer should build an image");
    let size = image.size(0);

    assert_eq!(size.width.0, 1, "the uploaded image should keep its width");
    assert_eq!(
        size.height.0, 1,
        "the uploaded image should keep its height"
    );
}

#[test]
fn upload_helper_rejects_a_mismatched_buffer() {
    let rgba = [1_u8, 2, 3, 255];

    assert!(
        preview_render_image(2, 2, &rgba).is_none(),
        "a buffer that is too short for the dimensions should be rejected"
    );
}

#[test]
fn upload_helper_rejects_zero_dimensions() {
    assert!(
        preview_render_image(0, 1, &[]).is_none(),
        "a zero width should be rejected"
    );
    assert!(
        preview_render_image(1, 0, &[]).is_none(),
        "a zero height should be rejected"
    );
}
