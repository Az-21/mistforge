//! PNG round-trip, filename, collision, cancellation, and memory tests.

use std::fs::{self, File};
use std::io::BufReader;
use std::path::Path;

use super::{
    ExportError, ExportOutcome, PART_EXTENSION, destination_path, file_name, row_scratch_bytes,
    write_png,
};
use crate::algorithms::algorithm::AlgorithmIdentifier;
use crate::algorithms::cancel_token::CancelToken;
use crate::algorithms::parameters::ParameterSet;
use crate::algorithms::registry;
use crate::algorithms::render_request::PixelSize;
use crate::export::export_metadata::ExportMetadata;
use crate::export::export_rules::{ExportRequest, Resolution};
use crate::render::renderer::RenderedImage;

fn ridged_request(size: PixelSize) -> ExportRequest {
    let algorithm = registry::find(AlgorithmIdentifier::new("ridged-fractal"))
        .expect("the ridged fractal should be registered");
    let parameters = ParameterSet::with_defaults(algorithm.parameters());

    ExportRequest::for_tile(
        algorithm.identifier(),
        123_456_789,
        4,
        &parameters,
        Resolution::Custom(size),
    )
    .expect("a custom size should build an export request")
}

fn rendered_image(size: PixelSize) -> RenderedImage {
    let length = size
        .buffer_len()
        .expect("a small image should have a buffer");
    let mut rgba = vec![0u8; length];
    for (index, byte) in rgba.iter_mut().enumerate() {
        *byte = u8::try_from(index.wrapping_mul(7).wrapping_add(3).wrapping_rem(251)).unwrap_or(0);
    }

    RenderedImage { size, rgba }
}

fn expected_rgb(image: &RenderedImage) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(image.rgba.len().saturating_div(4).saturating_mul(3));
    for pixel in image.rgba.as_chunks::<4>().0 {
        rgb.push(pixel.first().copied().unwrap_or(0));
        rgb.push(pixel.get(1).copied().unwrap_or(0));
        rgb.push(pixel.get(2).copied().unwrap_or(0));
    }
    rgb
}

fn decode(path: &Path) -> (u32, u32, png::ColorType, Vec<u8>, String) {
    let decoder = png::Decoder::new(BufReader::new(
        File::open(path).expect("the exported PNG should open"),
    ));
    let mut reader = decoder.read_info().expect("the PNG header should parse");
    let width = reader.info().width;
    let height = reader.info().height;
    let color_type = reader.info().color_type;
    let metadata = reader
        .info()
        .utf8_text
        .iter()
        .find(|chunk| chunk.keyword == "mistforge")
        .and_then(|chunk| chunk.get_text().ok())
        .unwrap_or_default();
    let mut buffer = vec![
        0u8;
        reader
            .output_buffer_size()
            .expect("the decoded buffer should fit")
    ];
    reader
        .next_frame(&mut buffer)
        .expect("the PNG image data should decode");

    (width, height, color_type, buffer, metadata)
}

fn part_files(directory: &Path) -> Vec<String> {
    fs::read_dir(directory)
        .expect("the temporary directory should be readable")
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.ends_with(PART_EXTENSION))
        .collect()
}

fn read_header(path: &Path) -> (u32, u32, String) {
    let decoder = png::Decoder::new(BufReader::new(
        File::open(path).expect("the exported PNG should open"),
    ));
    let reader = decoder.read_info().expect("the PNG header should parse");
    let metadata = reader
        .info()
        .utf8_text
        .iter()
        .find(|chunk| chunk.keyword == "mistforge")
        .and_then(|chunk| chunk.get_text().ok())
        .unwrap_or_default();

    (reader.info().width, reader.info().height, metadata)
}

#[test]
fn png_round_trips_with_metadata_and_dropped_alpha() {
    let directory = tempfile::tempdir().expect("a temporary directory should be created");
    let size = PixelSize::new(64, 32);
    let request = ridged_request(size);
    let image = rendered_image(size);
    let metadata = ExportMetadata::new(&request);
    let cancel = CancelToken::new();

    let outcome = write_png(&request, &image, &metadata, directory.path(), &cancel)
        .expect("a valid export should write one PNG");
    let ExportOutcome::Written { path } = outcome else {
        panic!("an uncancelled export should claim a file");
    };

    let (width, height, color_type, decoded, payload) = decode(&path);
    assert_eq!((width, height), (64, 32));
    assert_eq!(
        color_type,
        png::ColorType::Rgb,
        "exported wallpapers should drop the alpha channel"
    );
    assert_eq!(decoded, expected_rgb(&image));
    assert_eq!(
        ExportMetadata::from_json(&payload).expect("embedded metadata should parse"),
        metadata
    );
    assert_eq!(part_files(directory.path()), Vec::<String>::new());
    assert_eq!(path, destination_path(directory.path(), &request));
}

#[test]
fn filenames_record_the_base_seed_and_zero_based_tile_index() {
    let request = ridged_request(PixelSize::new(640, 360));

    assert_eq!(
        file_name(&request),
        "mistforge-ridged-fractal-123456789-t4-640x360.png"
    );
}

#[test]
fn collisions_increment_a_numeric_suffix() {
    let directory = tempfile::tempdir().expect("a temporary directory should be created");
    let size = PixelSize::new(32, 16);
    let request = ridged_request(size);
    let image = rendered_image(size);
    let metadata = ExportMetadata::new(&request);
    let cancel = CancelToken::new();

    let first = write_png(&request, &image, &metadata, directory.path(), &cancel)
        .expect("the first export should write");
    let second = write_png(&request, &image, &metadata, directory.path(), &cancel)
        .expect("the second export should write a new name");

    let ExportOutcome::Written { path: first_path } = first else {
        panic!("the first export should claim a file");
    };
    let ExportOutcome::Written { path: second_path } = second else {
        panic!("the second export should claim a file");
    };
    assert_eq!(
        first_path.file_name().and_then(|name| name.to_str()),
        Some("mistforge-ridged-fractal-123456789-t4-32x16.png")
    );
    assert_eq!(
        second_path.file_name().and_then(|name| name.to_str()),
        Some("mistforge-ridged-fractal-123456789-t4-32x16-1.png")
    );
    assert!(first_path.is_file());
    assert!(second_path.is_file());
    assert_eq!(part_files(directory.path()), Vec::<String>::new());
}

#[test]
fn buffer_mismatches_leave_no_partial_files() {
    let directory = tempfile::tempdir().expect("a temporary directory should be created");
    let size = PixelSize::new(32, 16);
    let request = ridged_request(size);
    let image = RenderedImage {
        size,
        rgba: vec![0; 8],
    };
    let metadata = ExportMetadata::new(&request);
    let cancel = CancelToken::new();

    let result = write_png(&request, &image, &metadata, directory.path(), &cancel);

    assert!(matches!(result, Err(ExportError::BufferMismatch { .. })));
    assert!(
        directory
            .path()
            .read_dir()
            .expect("the directory should be readable")
            .next()
            .is_none(),
        "a rejected buffer should leave no file at all"
    );
}

#[test]
fn a_missing_directory_reports_the_path() {
    let request = ridged_request(PixelSize::new(32, 16));
    let image = rendered_image(request.render.size);
    let metadata = ExportMetadata::new(&request);
    let cancel = CancelToken::new();
    let directory = tempfile::tempdir().expect("a temporary directory should be created");
    let missing = directory.path().join("missing");

    let result = write_png(&request, &image, &metadata, &missing, &cancel);

    assert!(matches!(
        result,
        Err(ExportError::DirectoryUnavailable { path }) if path == missing
    ));
}

#[test]
fn cancellation_removes_the_part_file() {
    let directory = tempfile::tempdir().expect("a temporary directory should be created");
    let size = PixelSize::new(48, 24);
    let request = ridged_request(size);
    let image = rendered_image(size);
    let metadata = ExportMetadata::new(&request);
    let cancel = CancelToken::new();
    cancel.cancel();

    let outcome = write_png(&request, &image, &metadata, directory.path(), &cancel)
        .expect("cancellation is not an export failure");

    assert_eq!(outcome, ExportOutcome::Cancelled);
    assert_eq!(
        part_files(directory.path()),
        Vec::<String>::new(),
        "a cancelled export should remove its part file"
    );
    assert!(
        fs::read_dir(directory.path())
            .expect("the directory should be readable")
            .next()
            .is_none(),
        "a cancelled export should claim no final file"
    );
}

#[test]
fn a_4k_export_records_the_base_seed_and_tile_index() {
    let size = PixelSize::new(3840, 2160);
    let directory = tempfile::tempdir().expect("a temporary directory should be created");
    let request = ridged_request(size);
    let image = RenderedImage {
        size,
        rgba: vec![64; size.buffer_len().expect("a 4K image should fit a buffer")],
    };
    let metadata = ExportMetadata::new(&request);
    let cancel = CancelToken::new();

    let outcome = write_png(&request, &image, &metadata, directory.path(), &cancel)
        .expect("a 4K export should complete");
    let ExportOutcome::Written { path } = outcome else {
        panic!("a 4K export should claim a file");
    };
    let (width, height, payload) = read_header(&path);
    let restored = ExportMetadata::from_json(&payload).expect("4K metadata should parse");

    assert_eq!((width, height), (3840, 2160));
    assert_eq!(restored.base_seed_value(), Some(123_456_789));
    assert_eq!(restored.tile_index, 4);
    assert_eq!(restored.derived_seed(), Some(request.render.seed));
    assert_eq!(
        path.file_name().and_then(|name| name.to_str()),
        Some("mistforge-ridged-fractal-123456789-t4-3840x2160.png")
    );
    assert_eq!(part_files(directory.path()), Vec::<String>::new());
}

#[test]
fn the_largest_export_uses_one_rgba_buffer_and_one_row_scratch() {
    let size = PixelSize::new(8192, 8192);
    let buffer_bytes = size.buffer_len().expect("the size should fit a buffer");
    let scratch_bytes = row_scratch_bytes(size).expect("the width should fit a scratch row");
    assert_eq!(buffer_bytes, 268_435_456);
    assert_eq!(
        scratch_bytes, 24_576,
        "the encoder should add one RGB row, not a second full image"
    );

    let directory = tempfile::tempdir().expect("a temporary directory should be created");
    let request = ridged_request(size);
    let image = RenderedImage {
        size,
        rgba: vec![96; buffer_bytes],
    };
    let metadata = ExportMetadata::new(&request);
    let cancel = CancelToken::new();

    let outcome = write_png(&request, &image, &metadata, directory.path(), &cancel)
        .expect("an 8192 square export should complete");
    let ExportOutcome::Written { path } = outcome else {
        panic!("the largest export should not be cancelled");
    };
    let (width, height, payload) = read_header(&path);

    assert_eq!((width, height), (8192, 8192));
    assert!(
        payload.contains("\"width\":8192"),
        "the embedded metadata should record the full size"
    );
    assert_eq!(part_files(directory.path()), Vec::<String>::new());
    assert!(
        buffer_bytes.saturating_add(scratch_bytes) < 300_000_000,
        "the export should stay inside the recorded memory budget"
    );
}
