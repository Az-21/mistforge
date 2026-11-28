//! Builds GPUI preview images from rendered RGBA pixel buffers.
//!
//! The milestone 1 image format spike established that GPUI documents
//! [`RenderImage`] as BGRA after decoding, while `image::Frame` buffers hold
//! RGBA. [`preview_render_image`] therefore swaps the red and blue channels
//! before constructing the frame. This function is the only channel conversion
//! site for preview uploads. The encoded-bytes `Image` path is rejected because
//! it would PNG-encode every tile before display.

use gpui_kit::RenderImage;
use image::{Frame, RgbaImage};

/// Builds a GPUI preview image from an RGBA8 buffer and swaps it to BGRA.
///
/// Returns `None` when the buffer length does not match the expected
/// `width * height * 4` length or when either dimension is zero.
#[must_use]
pub fn preview_render_image(width: u32, height: u32, rgba: &[u8]) -> Option<RenderImage> {
    if width == 0 || height == 0 {
        return None;
    }

    let mut bgra = rgba.to_vec();
    for pixel in bgra.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }

    let image = RgbaImage::from_raw(width, height, bgra)?;
    Some(RenderImage::new([Frame::new(image)]))
}

#[cfg(test)]
mod tests;
