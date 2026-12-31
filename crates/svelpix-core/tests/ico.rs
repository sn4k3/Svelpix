use std::{borrow::Cow, sync::atomic::AtomicBool};

use svelpix_codecs::lossless::{
    Metadata,
    ico::{self, Icon, Picture},
    png,
};
use svelpix_codecs::resize::{Samples, from8, to8};
use svelpix_core::{
    ExportFormat, ExportOptions, ExportOutcome, Exported, ImageFormat, OptimizationPolicy,
    OptimizeOutcome, ReasonCode, ResourceLimits, export, formats, inspect, optimize, validate,
};

const BUDGET: u64 = 128 << 20;

fn rgba(width: u32, height: u32) -> Samples {
    let data = (0..height)
        .flat_map(|y| {
            (0..width).flat_map(move |x| {
                let alpha = if x < width / 2 { 127 } else { 255 };
                [70 + (y % 3) as u8, 70, 70, alpha].map(from8)
            })
        })
        .collect();
    Samples {
        width,
        height,
        channels: 4,
        alpha: true,
        data,
    }
}

fn directory(edge: u16) -> [u8; 8] {
    let edge = edge as u8;
    [edge, edge, 0, 0, 1, 0, 32, 0]
}

fn packed(entries: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let entries: Vec<_> = entries
        .iter()
        .map(|(edge, data)| (directory(*edge), Cow::Borrowed(data.as_slice())))
        .collect();
    ico::pack(&entries).expect("fixture")
}

fn png_source(width: u32, height: u32, metadata: &Metadata) -> Vec<u8> {
    png::encode(&rgba(width, height), 8, 0, metadata, None).expect("source PNG")
}

fn create(data: &[u8], policy: &OptimizationPolicy) -> ExportOutcome {
    export(
        data,
        &ExportOptions::conversion(ExportFormat::Ico),
        policy,
        &AtomicBool::new(false),
    )
    .outcome
}

fn created(data: &[u8], policy: &OptimizationPolicy) -> Exported {
    match create(data, policy) {
        ExportOutcome::Exported(copy) => copy,
        other => panic!("expected an icon: {other:?}"),
    }
}

fn dib(edge: u32) -> Vec<u8> {
    ico::encode_dib(&rgba(edge, edge)).expect("fixture bitmap")
}

fn uncompressed_png(edge: u32) -> Vec<u8> {
    let pixels: Vec<_> = rgba(edge, edge).data.into_iter().map(to8).collect();
    let mut bytes = Vec::new();
    let mut encoder = ::png::Encoder::new(&mut bytes, edge, edge);
    encoder.set_color(::png::ColorType::Rgba);
    encoder.set_compression(::png::Compression::NoCompression);
    let mut writer = encoder.write_header().expect("PNG header");
    writer.write_image_data(&pixels).expect("PNG pixels");
    writer.finish().expect("finish PNG");
    bytes
}

#[test]
fn mixed_icon_keeps_entry_order_directory_fields_and_pixels() {
    let mut large = dib(256);
    large[24..28].copy_from_slice(&3780u32.to_le_bytes());
    large[28..32].copy_from_slice(&3780u32.to_le_bytes());
    let small = dib(16);
    let rgba_png = uncompressed_png(48);
    let source = packed(&[(48, rgba_png), (256, large), (16, small.clone())]);
    let policy = OptimizationPolicy {
        strip_metadata: false,
        ..Default::default()
    };
    let cancel = AtomicBool::new(false);
    assert_eq!(
        inspect(&source, &policy.limits).dimensions,
        Some((256, 256))
    );
    let OptimizeOutcome::Optimized(copy) = optimize(&source, &policy, &cancel).outcome else {
        panic!("large DIB should shrink");
    };
    let old = Icon::parse(&source).expect("original");
    let new = Icon::parse(&copy.bytes).expect("copy");
    assert_eq!(new.entries().len(), 3);
    for (a, b) in old.entries().iter().zip(new.entries()) {
        assert_eq!(a.fields, b.fields);
        assert_eq!(
            a.picture.samples(BUDGET).expect("source entry"),
            b.picture.samples(BUDGET).expect("optimized entry")
        );
    }
    for entry in &new.entries()[..2] {
        assert!(matches!(entry.picture, Picture::Png(_)));
        assert_eq!(&entry.data[24..26], &[8, 6]);
    }
    assert!(new.entries()[0].data.len() < old.entries()[0].data.len());
    assert_eq!(new.entries()[2].data, small);
    let validation = validate(&source, &copy.bytes, &policy);
    assert!(validation.passed, "{validation:?}");
    assert_eq!(validation.pixel_exact, Some(true));
    let mut changed = copy.bytes.clone();
    changed[6 + 4] ^= 1;
    assert_eq!(
        validate(&source, &changed, &policy).reason,
        Some(ReasonCode::MetadataIntegrityFailed)
    );
}

#[test]
fn removes_location_from_embedded_png_and_validates_the_copy() {
    let mut png = ico::encode_png(&rgba(48, 48), 2, [0; 9]).expect("fixture PNG");
    let mut text = b"tEXtGPSLatitude\0".to_vec();
    text.resize(4096, b'x');
    let mut chunk = ((text.len() - 4) as u32).to_be_bytes().to_vec();
    chunk.extend_from_slice(&text);
    chunk.extend_from_slice(&crc32fast::hash(&text).to_be_bytes());
    png.splice(33..33, chunk);
    let source = packed(&[(48, png)]);
    let policy = OptimizationPolicy {
        strip_location: true,
        strip_metadata: false,
        ..Default::default()
    };
    let OptimizeOutcome::Optimized(copy) =
        optimize(&source, &policy, &AtomicBool::new(false)).outcome
    else {
        panic!("location cleanup should be a savings");
    };
    assert!(!copy.bytes.windows(11).any(|w| w == b"GPSLatitude"));
    let result = validate(&source, &copy.bytes, &policy);
    assert!(result.passed, "{result:?}");
}

#[test]
fn mismatched_and_mask_stays_byte_exact() {
    let mut mismatch = dib(256);
    let and_start = 40 + 256 * 256 * 4;
    mismatch[and_start] = 0x80; // A partially opaque pixel has a transparent legacy mask.
    let source = packed(&[(256, mismatch.clone()), (256, dib(256))]);
    let OptimizeOutcome::Optimized(copy) = optimize(
        &source,
        &OptimizationPolicy::default(),
        &AtomicBool::new(false),
    )
    .outcome
    else {
        panic!("the second DIB should shrink");
    };
    let icon = Icon::parse(&copy.bytes).expect("parse output icon");
    assert_eq!(icon.entries()[0].data, mismatch);
    assert!(matches!(icon.entries()[1].picture, Picture::Png(_)));
}

#[test]
fn create_centers_transparent_picture_and_keeps_all_selected_sizes() {
    let data = png_source(1000, 600, &Metadata::default());
    assert!(ExportFormat::Ico.supported());
    assert!(!ExportFormat::Auto.outputs().contains(&ExportFormat::Ico));
    let copy = created(&data, &OptimizationPolicy::default());
    assert_eq!((copy.width, copy.height), (256, 256));
    let icon = Icon::parse(&copy.bytes).expect("parse output icon");
    let sizes = [256, 128, 64, 48, 32, 24, 16];
    assert_eq!(icon.entries().len(), sizes.len());
    for (entry, edge) in icon.entries().iter().zip(sizes) {
        assert_eq!(entry.picture.dimensions(), (edge, edge));
        if edge == 256 {
            assert!(matches!(entry.picture, Picture::Png(_)));
            assert_eq!(&entry.data[24..26], &[8, 6]);
        } else {
            assert!(matches!(entry.picture, Picture::Dib(_)));
        }
        let samples = entry.picture.samples(BUDGET).expect("decode icon entry");
        let alpha = |x, y| samples.data[((y * edge + x) * 4 + 3) as usize];
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(edge - 1, edge - 1), 0);
        assert_eq!(alpha(edge / 4, edge / 2), from8(127));
        assert_eq!(alpha(edge * 3 / 4, edge / 2), u16::MAX);
    }
    let preview = formats::preview(
        ImageFormat::Ico,
        &copy.bytes,
        &ResourceLimits::default(),
        &AtomicBool::new(false),
    )
    .expect("preview icon");
    assert_eq!((preview.samples.width, preview.samples.height), (256, 256));
}

#[test]
fn creation_never_upscales_and_conversion_from_ico_is_refused() {
    let policy = OptimizationPolicy::default();
    let data = png_source(40, 40, &Metadata::default());
    let copy = created(&data, &policy);
    let icon = Icon::parse(&copy.bytes).expect("parse output icon");
    assert_eq!(
        icon.entries()
            .iter()
            .map(|e| e.picture.dimensions().0)
            .collect::<Vec<_>>(),
        [32, 24, 16]
    );
    assert!(matches!(
        create(&png_source(15, 15, &Metadata::default()), &policy),
        ExportOutcome::Skipped(s) if s.reason == ReasonCode::UnsupportedOperation
    ));
    for target in [ExportFormat::Png, ExportFormat::Auto] {
        let outcome = export(
            &copy.bytes,
            &ExportOptions::conversion(target),
            &policy,
            &AtomicBool::new(false),
        )
        .outcome;
        assert!(
            matches!(outcome, ExportOutcome::Skipped(s) if s.reason == ReasonCode::MultipleImagesUnsupported)
        );
    }
}

#[test]
fn exif_requires_explicit_stripping() {
    let metadata = Metadata {
        exif: Some(svelpix_container::exif::orientation_only(6)[6..].to_vec()),
        ..Metadata::default()
    };
    let data = png_source(40, 20, &metadata);
    assert!(
        matches!(create(&data, &OptimizationPolicy { strip_metadata: false, ..Default::default() }),
        ExportOutcome::Skipped(s) if s.reason == ReasonCode::UnsupportedMetadataLayout)
    );
    let copy = created(
        &data,
        &OptimizationPolicy {
            strip_metadata: true,
            ..Default::default()
        },
    );
    let icon = Icon::parse(&copy.bytes).expect("parse output icon");
    let pixels = icon.entries()[0]
        .picture
        .samples(BUDGET)
        .expect("decode first entry");
    let alpha = |x: usize, y: usize| pixels.data[(y * 32 + x) * 4 + 3];
    assert_eq!(alpha(0, 16), 0);
    assert_eq!(alpha(16, 0), from8(127));
    assert_eq!(alpha(16, 31), u16::MAX);
}

#[test]
fn linear_icc_is_rendered_to_srgb_without_changing_alpha() {
    use svelpix_codecs::color::test_profiles::{gamma_curve, gray_profile};

    let metadata = Metadata {
        icc: Some(gray_profile(&gamma_curve(1.0))),
        ..Metadata::default()
    };
    let samples = Samples {
        width: 16,
        height: 16,
        channels: 2,
        alpha: true,
        data: [from8(128), from8(127)].repeat(16 * 16),
    };
    let png = png::encode(&samples, 8, 0, &metadata, None).expect("encode grayscale PNG");
    let copy = created(&png, &OptimizationPolicy::default());
    let icon = Icon::parse(&copy.bytes).expect("parse output icon");
    let back = icon.entries()[0]
        .picture
        .samples(BUDGET)
        .expect("decode first entry");
    assert!(
        back.data
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| *p == [from8(188), from8(188), from8(188), from8(127)])
    );
}

#[test]
fn animation_is_refused() {
    let mut bytes = Vec::new();
    {
        let mut writer =
            gif::Encoder::new(&mut bytes, 16, 16, &[0, 0, 0, 255, 255, 255]).expect("GIF writer");
        for color in [0, 1] {
            writer
                .write_frame(&gif::Frame {
                    width: 16,
                    height: 16,
                    delay: 10,
                    buffer: Cow::Owned(vec![color; 256]),
                    ..gif::Frame::default()
                })
                .expect("GIF frame");
        }
    }
    assert!(matches!(create(&bytes, &OptimizationPolicy::default()),
        ExportOutcome::Skipped(s) if s.reason == ReasonCode::MultipleImagesUnsupported));
}

#[test]
fn legacy_dib_depths_decode_bottom_up_with_the_and_mask() {
    for (depth, palette) in [(1u16, 2usize), (4, 16), (8, 256), (24, 0)] {
        let mut bytes = vec![0; 40 + palette * 4];
        bytes[..4].copy_from_slice(&40u32.to_le_bytes());
        bytes[4..8].copy_from_slice(&2u32.to_le_bytes());
        bytes[8..12].copy_from_slice(&4u32.to_le_bytes());
        bytes[12] = 1;
        bytes[14..16].copy_from_slice(&depth.to_le_bytes());
        let red = [0, 0, 255];
        if palette != 0 {
            bytes[44..47].copy_from_slice(&red);
            let bottom = match depth {
                1 => [0x80, 0, 0, 0],
                4 => [0x10, 0, 0, 0],
                _ => [1, 0, 0, 0],
            };
            bytes.extend_from_slice(&bottom);
            bytes.extend_from_slice(&[0; 4]);
        } else {
            bytes.extend_from_slice(&[red.as_slice(), &[0; 5], &[0; 8]].concat());
        }
        bytes.extend_from_slice(&[0, 0, 0, 0, 0x40, 0, 0, 0]);
        let icon = packed(&[(2, bytes)]);
        let icon = Icon::parse(&icon).expect("parse legacy icon");
        let rgba = icon.entries()[0]
            .picture
            .samples(BUDGET)
            .expect("decode legacy DIB");
        assert_eq!(
            rgba.data.as_chunks::<4>().0,
            &[
                [0, 0, 0, u16::MAX],
                [0, 0, 0, 0],
                [u16::MAX, 0, 0, u16::MAX],
                [0, 0, 0, u16::MAX],
            ]
        );
    }
}

#[test]
fn unsafe_entry_locations_and_payloads_are_refused() {
    let source = packed(&[(16, dib(16)), (16, dib(16))]);
    let mut overlap = source.clone();
    overlap[34..38].copy_from_slice(&38u32.to_le_bytes());
    let mut past_end = source.clone();
    past_end[18..22].copy_from_slice(&u32::MAX.to_le_bytes());
    let mut trailing = source.clone();
    trailing.push(0);
    let mut gap = source.clone();
    let second = u32::from_le_bytes(gap[34..38].try_into().expect("second directory offset"));
    gap[18..22].copy_from_slice(&39u32.to_le_bytes());
    gap[34..38].copy_from_slice(&(second + 1).to_le_bytes());
    gap.insert(38, 1);
    let mut truncated = source.clone();
    truncated.pop();
    let mut top_down = source.clone();
    top_down[46..50].copy_from_slice(&(-32i32).to_le_bytes());
    let mut mismatched_size = source.clone();
    mismatched_size[6] = 32;
    let cases = [
        (overlap, ReasonCode::InvalidContainer),
        (past_end, ReasonCode::InvalidContainer),
        (trailing, ReasonCode::UnknownAuxiliaryData),
        (gap, ReasonCode::UnknownAuxiliaryData),
        (truncated, ReasonCode::InvalidContainer),
        (top_down, ReasonCode::InvalidContainer),
        (mismatched_size, ReasonCode::InvalidContainer),
    ];
    let policy = OptimizationPolicy::default();
    let cancel = AtomicBool::new(false);
    for (data, reason) in cases {
        assert_eq!(
            inspect(&data, &policy.limits).capability.reason,
            Some(reason)
        );
        assert!(
            matches!(optimize(&data, &policy, &cancel).outcome, OptimizeOutcome::Skipped(s) if s.reason == reason)
        );
        assert_eq!(
            formats::preview(ImageFormat::Ico, &data, &policy.limits, &cancel)
                .expect_err("preview refuses unsafe icon")
                .0,
            reason
        );
    }
}

#[test]
fn resource_limits_are_checked_before_decoding() {
    let source = packed(&[(16, dib(16))]);
    for limits in [
        ResourceLimits {
            max_pixels: 255,
            ..ResourceLimits::default()
        },
        ResourceLimits {
            max_file_bytes: source.len() as u64 - 1,
            ..ResourceLimits::default()
        },
        ResourceLimits {
            memory_budget_bytes: 4096,
            ..ResourceLimits::default()
        },
    ] {
        assert_eq!(
            inspect(&source, &limits).capability.reason,
            Some(ReasonCode::ResourceLimit)
        );
        assert_eq!(
            formats::preview(ImageFormat::Ico, &source, &limits, &AtomicBool::new(false))
                .expect_err("preview respects resource limits")
                .0,
            ReasonCode::ResourceLimit
        );
    }
    let oversized_png = png_source(1025, 1, &Metadata::default());
    let entries = [(
        [0, 1, 0, 0, 1, 0, 32, 0],
        Cow::Borrowed(oversized_png.as_slice()),
    )];
    let data = ico::pack(&entries).expect("pack oversized icon");
    assert_eq!(
        inspect(&data, &ResourceLimits::default()).capability.reason,
        Some(ReasonCode::ResourceLimit)
    );
}
