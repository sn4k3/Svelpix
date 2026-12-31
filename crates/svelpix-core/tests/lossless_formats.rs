use std::borrow::Cow;
use std::sync::atomic::AtomicBool;

use svelpix_codecs::lossless::{
    gif::Gif,
    png::{Apng, Png},
};
use svelpix_core::{
    CheckStatus, FormatSet, ImageFormat, MinSavings, OptimizationPolicy, OptimizeOutcome, Profile,
    ReasonCode, inspect::inspect_for_optimization, optimize, validate,
};

fn policy() -> OptimizationPolicy {
    OptimizationPolicy {
        profile: Profile::MaximumCompression,
        min_savings: MinSavings {
            bytes: 0,
            percent: 0.0,
        },
        ..Default::default()
    }
}

fn run(source: &[u8], policy: &OptimizationPolicy) -> OptimizeOutcome {
    optimize(source, policy, &AtomicBool::new(false)).outcome
}

fn chunk(kind: &[u8; 4], bytes: &[u8]) -> Vec<u8> {
    let mut chunk = (bytes.len() as u32).to_be_bytes().to_vec();
    chunk.extend_from_slice(kind);
    chunk.extend_from_slice(bytes);
    chunk.extend_from_slice(&crc32fast::hash(&chunk[4..]).to_be_bytes());
    chunk
}

fn png_fixture() -> Vec<u8> {
    let mut data = Vec::new();
    let mut encoder = png::Encoder::new(&mut data, 32, 24);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Sixteen);
    encoder.set_compression(png::Compression::NoCompression);
    encoder
        .add_ztxt_chunk("Compressed".into(), "some text".into())
        .expect("zTXt");
    encoder
        .add_itxt_chunk("International".into(), "olá".into())
        .expect("iTXt");
    let mut writer = encoder.write_header().expect("PNG header");
    // Include nonzero low bytes and RGB samples underneath transparent pixels.
    let pixels = [0x12, 0x34, 0x45, 0x67, 0x89, 0xab, 0x00, 0x00].repeat(32 * 24);
    writer.write_image_data(&pixels).expect("PNG pixels");
    writer.finish().expect("PNG end");
    let chunks = [
        chunk(b"gAMA", &45_455_u32.to_be_bytes()),
        chunk(b"sBIT", &[16, 16, 16, 16]),
        chunk(b"pHYs", &[0, 0, 0, 96, 0, 0, 0, 96, 0]),
        chunk(b"tEXt", b"Comment\0a remark"),
        chunk(b"tIME", &[7, 234, 12, 20, 1, 2, 3]),
        chunk(b"vpAg", b"opaque bytes"),
    ]
    .concat();
    data.splice(33..33, chunks);
    data
}

#[test]
fn disabled_jpeg_skips_before_parsing() {
    let source = b"\xff\xd8\xff";
    let mut policy = policy();
    assert_eq!(
        inspect_for_optimization(source, &policy).capability.reason,
        Some(ReasonCode::InvalidContainer)
    );
    policy.formats.set(ImageFormat::Jpeg, false);
    assert_eq!(
        inspect_for_optimization(source, &policy).capability.reason,
        Some(ReasonCode::FormatDisabled)
    );
    assert!(
        matches!(run(source, &policy), OptimizeOutcome::Skipped(s) if s.reason == ReasonCode::FormatDisabled)
    );
    assert_eq!(
        validate(source, source, &policy).reason,
        Some(ReasonCode::FormatDisabled)
    );
}

#[test]
fn disabled_formats_take_priority_over_support_and_parsing() {
    let mut icon = vec![0, 0, 1, 0, 1, 0];
    icon.extend([0; 16]);
    let signatures: [&[u8]; 14] = [
        b"\x89PNG\r\n\x1a\n",
        b"RIFF\0\0\0\0WEBP",
        b"\0\0\0\0ftypavif",
        b"\0\0\0\0ftypheic",
        b"\xff\x0a",
        b"II*\0",
        b"GIF89a",
        b"BM",
        b"<svg/>",
        &icon,
        b"\0\0\x02\0\0\0\0\0\0\0\0\0\x01\0\x01\0\x18\0\x01\x02\x03",
        b"qoif",
        b"P6 1 1 255 abc",
        b"\xff\x4f\xff\x51",
    ];
    for (format, source) in ImageFormat::OPTIONAL.into_iter().zip(signatures) {
        let mut formats = FormatSet::default();
        formats.set(format, false);
        let policy = OptimizationPolicy {
            formats,
            ..policy()
        };
        let inspection = inspect_for_optimization(source, &policy);
        assert_eq!(inspection.format, format);
        assert_eq!(
            inspection.capability.reason,
            Some(ReasonCode::FormatDisabled)
        );
        assert!(
            matches!(run(source, &policy), OptimizeOutcome::Skipped(s) if s.reason == ReasonCode::FormatDisabled)
        );
        assert_eq!(
            validate(source, source, &policy).reason,
            Some(ReasonCode::FormatDisabled)
        );
    }
}

#[test]
fn png_policy_level_reaches_oxipng() {
    let source = png_fixture();
    let mut policy = policy();
    policy.codecs.png_level = 0;
    let OptimizeOutcome::Optimized(output) = run(&source, &policy) else {
        panic!("PNG should optimize");
    };
    let png = || Png::parse(&source).expect("PNG fixture");
    let stamp = Png::parse(&output.bytes)
        .expect("output")
        .last_comment()
        .expect("optimization comment");
    assert!(stamp.starts_with("Optimized by "), "{stamp}");
    assert_eq!(
        output.bytes,
        png()
            .optimize_with_level(None, 0, Some(&stamp))
            .expect("level 0")
    );
    assert_ne!(
        output.bytes,
        png()
            .optimize_with_level(None, 2, Some(&stamp))
            .expect("default level")
    );
}

#[test]
fn png_preserves_full_depth_pixels_and_retained_chunks() {
    let source = png_fixture();
    for strip_metadata in [false, true] {
        let policy = OptimizationPolicy {
            strip_metadata,
            ..policy()
        };
        let OptimizeOutcome::Optimized(output) = run(&source, &policy) else {
            panic!("PNG should optimize");
        };
        let verified = validate(&source, &output.bytes, &policy);
        assert!(verified.passed, "{verified:?}");
        assert_eq!(verified.pixel_exact, Some(true));
        assert!(
            verified
                .report
                .checks
                .iter()
                .any(|c| c.id == "retained_chunks_byte_exact" && c.status == CheckStatus::Passed)
        );
        for kind in [b"gAMA", b"sBIT", b"pHYs", b"vpAg"] {
            assert!(output.bytes.windows(4).any(|window| window == kind));
        }
        for kind in [&b"zTXt"[..], b"iTXt", b"tIME", b"a remark"] {
            assert_eq!(
                output
                    .bytes
                    .windows(kind.len())
                    .any(|window| window == kind),
                !strip_metadata
            );
        }
        // The optimization comment is added even when metadata is stripped.
        let stamp = Png::parse(&output.bytes)
            .expect("PNG")
            .last_comment()
            .expect("optimization comment");
        assert!(
            verified
                .report
                .checks
                .iter()
                .any(|c| c.id == "optimization_comment"
                    && c.detail.as_deref() == Some(stamp.as_str()))
        );
        let at = output
            .bytes
            .windows(stamp.len())
            .position(|w| w == stamp.as_bytes())
            .expect("stamp text");
        let mut other = output.bytes.clone();
        other.splice(
            at - 16..at + stamp.len() + 4,
            chunk(b"tEXt", b"Comment\0Optimized by another tool"),
        );
        assert_eq!(
            validate(&source, &other, &policy).reason,
            Some(ReasonCode::MetadataIntegrityFailed)
        );
        let (info, samples) = Png::parse(&output.bytes)
            .expect("PNG")
            .decode(1 << 20)
            .expect("pixels");
        assert_eq!(info.bit_depth, png::BitDepth::Sixteen);
        assert_eq!(&samples[..8], &[0x12, 0x34, 0x45, 0x67, 0x89, 0xab, 0, 0]);

        let mut changed = output.bytes.clone();
        let gamma = changed.windows(4).position(|w| w == b"gAMA").expect("gAMA");
        changed.splice(
            gamma - 4..gamma + 12,
            chunk(b"gAMA", &50_000_u32.to_be_bytes()),
        );
        assert_eq!(
            validate(&source, &changed, &policy).reason,
            Some(ReasonCode::MetadataIntegrityFailed)
        );
    }
}

#[test]
fn png_strips_exif_except_display_orientation() {
    // IFD0 has Orientation and Make ("Cam").
    let mut exif = *b"MM\0*\0\0\0\x08\0\x02\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\x01\x0f\0\x02\0\0\0\x04Cam\0\0\0\0\0";
    for orientation in [6, 1, 0] {
        exif[19] = orientation;
        let raw = chunk(b"eXIf", &exif);
        let mut source = png_fixture();
        source.splice(33..33, raw.clone());
        for strip_metadata in [false, true] {
            let policy = OptimizationPolicy {
                strip_metadata,
                ..policy()
            };
            let OptimizeOutcome::Optimized(output) = run(&source, &policy) else {
                panic!("PNG should optimize");
            };
            assert!(validate(&source, &output.bytes, &policy).passed);
            if !strip_metadata {
                assert!(output.bytes.windows(raw.len()).any(|w| w == raw));
            } else if orientation == 6 {
                let minimal = svelpix_container::exif::orientation_only(6);
                let expected = chunk(b"eXIf", &minimal[6..]);
                assert!(output.bytes.windows(expected.len()).any(|w| w == expected));
                let mut changed = output.bytes.clone();
                changed.splice(33..33 + expected.len(), raw.clone());
                assert_eq!(
                    validate(&source, &changed, &policy).reason,
                    Some(ReasonCode::MetadataIntegrityFailed)
                );
            } else {
                assert!(!output.bytes.windows(4).any(|w| w == b"eXIf"));
            }
            if strip_metadata {
                assert!(!output.bytes.windows(4).any(|w| w == b"Cam\0"));
            }
        }
    }
}

#[test]
fn png_rejects_incomplete_animation_truncation_and_crc_errors_before_decoding() {
    let source = png_fixture();
    let mut animated = source.clone();
    animated.splice(33..33, chunk(b"acTL", &[0, 0, 0, 1, 0, 0, 0, 0]));
    assert!(
        matches!(run(&animated, &policy()), OptimizeOutcome::Skipped(s)
        if s.reason == ReasonCode::InvalidContainer)
    );
    let mut corrupt = source.clone();
    let idat = corrupt.windows(4).position(|w| w == b"IDAT").expect("IDAT");
    corrupt[idat + 4] ^= 0x20;
    for bad in [&source[..source.len() - 3], &corrupt] {
        assert!(matches!(run(bad, &policy()), OptimizeOutcome::Skipped(s)
            if s.reason == ReasonCode::InvalidContainer));
    }
    let length = u32::from_be_bytes(corrupt[idat - 4..idat].try_into().expect("length")) as usize;
    let crc = idat + 4 + length;
    let checksum = crc32fast::hash(&corrupt[idat..crc]).to_be_bytes();
    corrupt[crc..crc + 4].copy_from_slice(&checksum);
    assert!(
        matches!(run(&corrupt, &policy()), OptimizeOutcome::Skipped(s) if s.reason == ReasonCode::DecodeFailed)
    );
    let mut policy = policy();
    policy.limits.max_pixels = 100;
    assert!(
        matches!(run(&source, &policy), OptimizeOutcome::Skipped(s) if s.reason == ReasonCode::ResourceLimit)
    );
}

fn stored_zlib(bytes: &[u8]) -> Vec<u8> {
    let len = u16::try_from(bytes.len()).expect("one stored deflate block");
    let mut result = vec![0x78, 0x01, 1];
    result.extend(len.to_le_bytes());
    result.extend((!len).to_le_bytes());
    result.extend(bytes);
    let (a, b) = bytes.iter().fold((1_u32, 0_u32), |(a, b), &byte| {
        let a = (a + u32::from(byte)) % 65521;
        (a, (b + a) % 65521)
    });
    result.extend(((b << 16) | a).to_be_bytes());
    result
}

fn apng_stream(
    width: usize,
    height: usize,
    pixel: u8,
    indexed: bool,
    interlaced: bool,
    short: bool,
) -> Vec<u8> {
    let mut filtered = Vec::new();
    let passes: &[(usize, usize, usize, usize)] = if interlaced {
        &[
            (0, 0, 8, 8),
            (4, 0, 8, 8),
            (0, 4, 4, 8),
            (2, 0, 4, 4),
            (0, 2, 2, 4),
            (1, 0, 2, 2),
            (0, 1, 1, 2),
        ]
    } else {
        &[(0, 0, 1, 1)]
    };
    for &(x, y, dx, dy) in passes {
        let columns = width.saturating_sub(x).div_ceil(dx);
        if columns == 0 {
            continue;
        }
        let mut row = vec![0];
        if indexed {
            row.extend(std::iter::repeat_n(
                if pixel == 0 { 0 } else { 0xff },
                columns.div_ceil(8),
            ));
        } else {
            for _ in 0..columns {
                row.extend([0x12, pixel, 0x45, 0x67, 0x89, 0xab, 0, 0]);
            }
        }
        for _ in (y..height).step_by(dy) {
            filtered.extend_from_slice(&row);
        }
    }
    if short {
        filtered.pop();
    }
    stored_zlib(&filtered)
}

fn apng_fixture(hidden: bool, indexed: bool, interlaced: bool, pixel: u8, short: bool) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = vec![0, 0, 0, 32, 0, 0, 0, 24];
    header.extend(if indexed { [1, 3, 0, 0] } else { [16, 6, 0, 0] });
    header.push(u8::from(interlaced));
    bytes.extend(chunk(b"IHDR", &header));
    if indexed {
        bytes.extend(chunk(b"PLTE", &[1, 2, 3, 4, 5, 6]));
        bytes.extend(chunk(b"tRNS", &[0, 255]));
    }
    bytes.extend(chunk(b"tEXt", b"Comment\0a remark"));
    bytes.extend(chunk(
        b"acTL",
        &[0, 0, 0, if hidden { 2 } else { 3 }, 0, 0, 0, 3],
    ));
    let mut sequence = 0u32;
    for (index, [w, h, x, y]) in [[32_u32, 24, 0, 0], [17, 13, 2, 4], [19, 10, 3, 0]]
        .into_iter()
        .enumerate()
    {
        if index != 0 || !hidden {
            let mut control = sequence.to_be_bytes().to_vec();
            for value in [w, h, x, y] {
                control.extend(value.to_be_bytes());
            }
            control.extend([
                0,
                (index as u8 + 1) * 3,
                0,
                0,
                index as u8,
                u8::from(index == 1),
            ]);
            bytes.extend(chunk(b"fcTL", &control));
            sequence += 1;
        }
        let stream = apng_stream(
            w as usize,
            h as usize,
            if index == 1 { pixel } else { 0 },
            indexed,
            interlaced,
            short && index == 2,
        );
        if index == 0 {
            bytes.extend(chunk(b"IDAT", &stream));
        } else {
            for segment in stream.chunks(stream.len().div_ceil(8)) {
                let mut payload = sequence.to_be_bytes().to_vec();
                payload.extend(segment);
                bytes.extend(chunk(b"fdAT", &payload));
                sequence += 1;
            }
        }
    }
    bytes.extend(chunk(b"IEND", &[]));
    bytes
}

fn png_chunk_at(bytes: &[u8], kind: &[u8; 4], occurrence: usize) -> usize {
    let mut at = 8;
    let mut matches = 0;
    loop {
        let len = u32::from_be_bytes(bytes[at..at + 4].try_into().expect("chunk length"));
        if &bytes[at + 4..at + 8] == kind {
            if matches == occurrence {
                return at;
            }
            matches += 1;
        }
        at += len as usize + 12;
    }
}

fn change_png_chunk(
    bytes: &mut Vec<u8>,
    kind: &[u8; 4],
    occurrence: usize,
    edit: impl FnOnce(&mut Vec<u8>),
) {
    let at = png_chunk_at(bytes, kind, occurrence);
    let len = u32::from_be_bytes(bytes[at..at + 4].try_into().expect("length")) as usize;
    let mut payload = bytes[at + 8..at + 8 + len].to_vec();
    edit(&mut payload);
    bytes.splice(at..at + 12 + len, chunk(kind, &payload));
}

#[test]
fn apng_optimization_keeps_default_image_frame_controls_and_samples() {
    for (hidden, indexed, interlaced) in [
        (false, false, false),
        (true, false, false),
        (true, true, true),
        (false, false, true),
    ] {
        let source = apng_fixture(hidden, indexed, interlaced, 1, false);
        let original = Apng::parse(&source).expect("APNG");
        assert!(Png::parse(&source).is_err());
        assert_eq!(original.frames, if hidden { 2 } else { 3 });
        assert_eq!(original.plays, 3);
        for strip_metadata in [false, true] {
            let policy = OptimizationPolicy {
                strip_metadata,
                ..policy()
            };
            let OptimizeOutcome::Optimized(output) = run(&source, &policy) else {
                panic!("{:?}", run(&source, &policy));
            };
            assert!(output.selected.pixel_exact);
            let copy = Apng::parse(&output.bytes).expect("APNG copy");
            assert!(copy.last_comment().is_some());
            assert_eq!(
                copy.comments().iter().any(|text| text == "a remark"),
                !strip_metadata
            );
            assert_eq!(
                output
                    .bytes
                    .windows(4)
                    .filter(|tag| *tag == b"fdAT")
                    .count(),
                2
            );
            assert!(validate(&source, &output.bytes, &policy).passed);
            assert!(
                matches!(run(&output.bytes, &policy), OptimizeOutcome::Skipped(s) if s.reason == ReasonCode::AlreadyOptimized)
            );
        }
    }
}

#[test]
fn apng_rejects_invalid_structure_and_corrupt_frame_data() {
    let source = apng_fixture(false, false, false, 1, false);
    let edits: [(&[u8; 4], usize, usize, u8); 9] = [
        (b"acTL", 0, 3, 0),
        (b"acTL", 0, 3, 4),
        (b"fcTL", 0, 3, 1),
        (b"fcTL", 0, 7, 31),
        (b"fcTL", 1, 15, 32),
        (b"fcTL", 1, 7, 0),
        (b"fcTL", 1, 24, 3),
        (b"fcTL", 1, 25, 2),
        (b"fdAT", 1, 3, 0),
    ];
    for (tag, occurrence, byte, value) in edits {
        let mut bad = source.clone();
        change_png_chunk(&mut bad, tag, occurrence, |payload| payload[byte] = value);
        assert!(
            matches!(
                Apng::parse(&bad),
                Err(svelpix_codecs::lossless::Error::Invalid(_))
            ),
            "{tag:?} {byte}"
        );
    }
    for (tag, occurrence, size) in [(b"acTL", 0, 7), (b"fcTL", 1, 25), (b"fdAT", 0, 3)] {
        let mut bad = source.clone();
        change_png_chunk(&mut bad, tag, occurrence, |payload| payload.truncate(size));
        assert!(Apng::parse(&bad).is_err());
    }
    let mut duplicate = source.clone();
    let actl = png_chunk_at(&duplicate, b"acTL", 0);
    duplicate.splice(actl..actl, source[actl..actl + 20].iter().copied());
    assert!(Apng::parse(&duplicate).is_err());
    let mut split = source.clone();
    let at = png_chunk_at(&split, b"fdAT", 1);
    split.splice(at..at, chunk(b"tEXt", b"Comment\0split"));
    assert!(matches!(
        Apng::parse(&split),
        Err(svelpix_codecs::lossless::Error::Layout(_))
    ));
    let short = apng_fixture(false, false, false, 1, true);
    assert!(
        matches!(run(&short, &policy()), OptimizeOutcome::Skipped(s) if s.reason == ReasonCode::DecodeFailed)
    );
}

#[test]
fn apng_validation_checks_timing_offsets_and_transparent_samples() {
    let original = apng_fixture(true, false, false, 1, false);
    let policy = policy();
    let OptimizeOutcome::Optimized(output) = run(&original, &policy) else {
        panic!("APNG optimization")
    };
    for (field, value) in [(15, 4), (21, 17)] {
        let mut changed = output.bytes.clone();
        change_png_chunk(&mut changed, b"fcTL", 0, |control| control[field] = value);
        assert!(!validate(&original, &changed, &policy).passed);
    }
    assert!(
        !validate(
            &apng_fixture(true, false, false, 2, false),
            &output.bytes,
            &policy
        )
        .passed
    );
    let mut changed_default = original.clone();
    change_png_chunk(&mut changed_default, b"IDAT", 0, |stream| {
        *stream = apng_stream(32, 24, 2, false, false, false);
    });
    assert!(!validate(&changed_default, &output.bytes, &policy).passed);
}

#[test]
fn apng_canvas_work_limit_precedes_frame_decode() {
    let mut large = apng_fixture(true, false, false, 1, false);
    change_png_chunk(&mut large, b"IHDR", 0, |header| {
        header[..4].copy_from_slice(&24_000_u32.to_be_bytes());
        header[4..8].copy_from_slice(&24_000_u32.to_be_bytes());
    });
    let mut policy = policy();
    policy.limits.max_pixels = u64::MAX;
    policy.limits.memory_budget_bytes = u64::MAX;
    assert!(
        matches!(run(&large, &policy), OptimizeOutcome::Skipped(s) if s.reason == ReasonCode::ResourceLimit)
    );
}

#[test]
fn apng_hidden_default_and_animation_resizing_are_refused() {
    use svelpix_core::{ExportFormat, ExportOptions, ExportOutcome, export};
    let source = apng_fixture(true, false, false, 1, false);
    for options in [
        ExportOptions::conversion(ExportFormat::Png),
        ExportOptions::conversion(ExportFormat::Gif),
        ExportOptions::conversion(ExportFormat::Webp),
        ExportOptions::conversion(ExportFormat::Auto),
        ExportOptions::default(),
    ] {
        let result = export(&source, &options, &policy(), &AtomicBool::new(false));
        assert!(
            matches!(&result.outcome, ExportOutcome::Skipped(s) if s.reason == ReasonCode::UnsupportedOperation),
            "{result:?}"
        );
    }
}

fn convert_apng(
    source: &[u8],
    options: &svelpix_core::ExportOptions,
    cancel: bool,
) -> svelpix_core::ExportOutcome {
    svelpix_core::export(source, options, &policy(), &AtomicBool::new(cancel)).outcome
}

#[test]
fn apng_cumulative_rounding_and_loop_limits() {
    use svelpix_codecs::lossless::animation::WebpFrames;
    use svelpix_core::{ExportFormat, ExportOptions, ExportOutcome};
    let mut source = apng_fixture(false, true, true, 1, false);
    let convert = |bytes: &[u8], format| {
        let options = ExportOptions {
            lossless: true,
            ..ExportOptions::conversion(format)
        };
        let outcome = convert_apng(bytes, &options, false);
        let ExportOutcome::Exported(copy) = outcome else {
            panic!("{outcome:?}")
        };
        assert!(
            copy.validation
                .checks
                .iter()
                .any(|c| c.id == "decoded_pixels_exact")
        );
        copy.bytes
    };
    for (i, (num, den)) in [(1u16, 30u16), (1, 24), (3, 0)].into_iter().enumerate() {
        change_png_chunk(&mut source, b"fcTL", i, |d| {
            d[20..22].copy_from_slice(&num.to_be_bytes());
            d[22..24].copy_from_slice(&den.to_be_bytes());
        });
    }
    let webp = convert(&source, ExportFormat::Webp);
    let webp_reader = WebpFrames::new(&webp, 1 << 20).expect("WebP");
    assert_eq!(
        webp_reader.plays,
        svelpix_codecs::lossless::animation::Plays::Times(3)
    );
    let webp_times = webp_reader
        .map(|f| f.expect("frame").duration)
        .collect::<Vec<_>>();
    assert_eq!(webp_times, [33, 42, 30]);
    let gif = convert(&source, ExportFormat::Gif);
    let gif = Gif::parse(&gif).expect("GIF");
    assert_eq!(gif.play_count().expect("plays"), 3);
    let gif_times = gif
        .canvases(1 << 20)
        .expect("canvases")
        .map(|f| f.expect("frame").duration)
        .collect::<Vec<_>>();
    assert_eq!(gif_times, [30, 50, 30]);
    let exact = 1000.0 / 30.0 + 1000.0 / 24.0 + 30.0;
    assert!((f64::from(webp_times.iter().sum::<u32>()) - exact).abs() < 1.0);
    assert!((f64::from(gif_times.iter().sum::<u32>()) - exact).abs() < 10.0);

    for (i, num) in [10u16, 11, 0].into_iter().enumerate() {
        change_png_chunk(&mut source, b"fcTL", i, |d| {
            d[20..22].copy_from_slice(&num.to_be_bytes());
            d[22..24].copy_from_slice(&1000u16.to_be_bytes());
        });
    }
    change_png_chunk(&mut source, b"acTL", 0, |d| d[4..].fill(0));
    let webp = convert(&source, ExportFormat::Webp);
    let frames = WebpFrames::new(&webp, 1 << 20).expect("WebP");
    assert_eq!(
        frames.plays,
        svelpix_codecs::lossless::animation::Plays::Forever
    );
    assert_eq!(
        frames
            .map(|f| f.expect("frame").duration)
            .collect::<Vec<_>>(),
        [10, 11, 0]
    );
    let gif = convert(&source, ExportFormat::Gif);
    let gif = Gif::parse(&gif).expect("GIF");
    assert_eq!(gif.play_count().expect("plays"), 0);
    assert_eq!(
        gif.canvases(1 << 20)
            .expect("GIF frames")
            .map(|f| f.expect("frame").duration)
            .collect::<Vec<_>>(),
        [10, 20, 0],
    );

    change_png_chunk(&mut source, b"acTL", 0, |d| {
        d[4..].copy_from_slice(&65_536u32.to_be_bytes())
    });
    let gif = convert(&source, ExportFormat::Gif);
    assert_eq!(
        Gif::parse(&gif).expect("GIF").play_count().expect("plays"),
        65_536
    );
    for (count, target) in [(65_536u32, ExportFormat::Webp), (65_537, ExportFormat::Gif)] {
        change_png_chunk(&mut source, b"acTL", 0, |d| {
            d[4..].copy_from_slice(&count.to_be_bytes())
        });
        let result = convert_apng(&source, &ExportOptions::conversion(target), false);
        assert!(
            matches!(result, ExportOutcome::Skipped(s) if s.reason == ReasonCode::UnsupportedOperation)
        );
    }
}

fn apng_16bit(exact: bool) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend(chunk(b"IHDR", &[0, 0, 0, 16, 0, 0, 0, 16, 16, 6, 0, 0, 0]));
    bytes.extend(chunk(b"acTL", &[0, 0, 0, 2, 0, 0, 0, 1]));
    for (index, r) in [30u8, 120].into_iter().enumerate() {
        let mut control = Vec::new();
        for v in [index as u32, 16, 16, 0, 0] {
            control.extend(v.to_be_bytes());
        }
        control.extend([0, 4, 0, 100, 0, 0]);
        bytes.extend(chunk(b"fcTL", &control));
        let filtered = [
            &[0][..],
            &[r, r + u8::from(!exact), 45, 45, 70, 70, 255, 255].repeat(16),
        ]
        .concat()
        .repeat(16);
        let mut stream = stored_zlib(&filtered);
        if index == 0 {
            bytes.extend(chunk(b"IDAT", &stream));
        } else {
            stream.splice(..0, 2u32.to_be_bytes());
            bytes.extend(chunk(b"fdAT", &stream));
        }
    }
    bytes.extend(chunk(b"IEND", &[]));
    bytes
}

#[test]
fn apng_16bit_requires_reversible_reduction_for_lossless_conversion() {
    use svelpix_core::{ExportFormat, ExportOptions, ExportOutcome};
    for format in [ExportFormat::Webp, ExportFormat::Gif] {
        let lossless = ExportOptions {
            lossless: true,
            ..ExportOptions::conversion(format)
        };
        let exact = convert_apng(&apng_16bit(true), &lossless, false);
        assert!(
            matches!(exact, ExportOutcome::Exported(e) if e.validation.checks.iter().any(|c| c.id == "decoded_pixels_exact"))
        );
        let inexact = apng_16bit(false);
        let skipped = convert_apng(&inexact, &lossless, false);
        assert!(
            matches!(skipped, ExportOutcome::Skipped(s) if s.reason == ReasonCode::QualityThresholdNotMet)
        );
        let scored = convert_apng(&inexact, &ExportOptions::conversion(format), false);
        assert!(
            matches!(scored, ExportOutcome::Exported(e) if e.validation.checks.iter().any(|c| c.id == "perceptual_fidelity"))
        );
    }
}

#[test]
fn apng_conversion_keeps_geometry_and_obeys_cancellation() {
    use svelpix_core::{ExportFormat, ExportOptions, ExportOutcome};
    let source = apng_fixture(false, true, false, 1, false);
    for options in [
        ExportOptions::default(),
        ExportOptions::conversion(ExportFormat::Avif),
        ExportOptions {
            max_width: 8,
            ..ExportOptions::conversion(ExportFormat::Webp)
        },
        ExportOptions {
            background: Some([255; 3]),
            ..ExportOptions::conversion(ExportFormat::Png)
        },
    ] {
        let skipped = convert_apng(&source, &options, false);
        assert!(
            matches!(skipped, ExportOutcome::Skipped(s) if s.reason == ReasonCode::UnsupportedOperation)
        );
    }
    let mut hdr = source.clone();
    let idat = png_chunk_at(&hdr, b"IDAT", 0);
    hdr.splice(idat..idat, chunk(b"cICP", &[9, 16, 0, 1]));
    let skipped = convert_apng(&hdr, &ExportOptions::conversion(ExportFormat::Webp), false);
    assert!(
        matches!(skipped, ExportOutcome::Skipped(s) if s.reason == ReasonCode::UnsupportedHdrVariant)
    );

    let stopped = convert_apng(
        &source,
        &ExportOptions::conversion(ExportFormat::Auto),
        true,
    );
    assert!(matches!(stopped, ExportOutcome::Skipped(s) if s.reason == ReasonCode::Cancelled));
    let options = ExportOptions::conversion(ExportFormat::Auto);
    let auto = convert_apng(&source, &options, false);
    let ExportOutcome::Exported(auto) = auto else {
        panic!("{auto:?}")
    };
    for format in [ExportFormat::Gif, ExportFormat::Webp] {
        let output = convert_apng(&source, &ExportOptions::conversion(format), false);
        let ExportOutcome::Exported(output) = output else {
            panic!("{output:?}")
        };
        assert!(auto.output_bytes <= output.output_bytes);
    }
}

/// Two noisy 32x32 frames whose index streams are stored in one-byte
/// sub-blocks, so recompression saves more than the added comment.
fn gif_fixture() -> Vec<u8> {
    let mut data = b"GIF89a\x40\0\x40\0\x80\x01\0\0\0\0\xff\xff\xff".to_vec();
    data.extend_from_slice(b"\x21\xff\x0bNETSCAPE2.0\x03\x01\x03\0\0");
    let mut seed = 0x2545_f491_u32;
    for (delay, disposal, left, flags) in [(7, 4, 0, 0), (11, 12, 2, 0xc0)] {
        data.extend_from_slice(&[0x21, 0xf9, 4, disposal | 1, delay, 0, 0, 0]);
        data.extend_from_slice(&[0x2c, left, 0, 1, 0, 32, 0, 32, 0, flags]);
        if flags & 0x80 != 0 {
            data.extend_from_slice(&[0xff, 0, 0, 0, 0xff, 0]);
        }
        let pixels = (0..32 * 32)
            .map(|_| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                (seed >> 16) as u8 & 1
            })
            .collect();
        let mut frame = gif::Frame {
            width: 32,
            height: 32,
            buffer: Cow::Owned(pixels),
            ..Default::default()
        };
        frame.make_lzw_pre_encoded();
        data.push(frame.buffer[0]);
        for &byte in &frame.buffer[1..] {
            data.extend_from_slice(&[1, byte]);
        }
        data.push(0);
    }
    data.push(0x3b);
    data
}

#[test]
fn gif_round_trip_preserves_frames_controls_and_palettes() {
    let source = gif_fixture();
    let OptimizeOutcome::Optimized(output) = run(&source, &policy()) else {
        panic!("GIF should optimize");
    };
    let verified = validate(&source, &output.bytes, &policy());
    assert!(verified.passed, "{verified:?}");
    assert_eq!(verified.pixel_exact, Some(true));
    let mut changed = output.bytes.clone();
    let control = changed
        .windows(3)
        .position(|w| w == [0x21, 0xf9, 4])
        .expect("GCE");
    changed[control + 4] += 1;
    assert!(!validate(&source, &changed, &policy()).passed);
    // The copy's own comment stops a rerun with a profile that is no stronger.
    assert!(
        matches!(run(&output.bytes, &policy()), OptimizeOutcome::Skipped(s) if s.reason == ReasonCode::AlreadyOptimized)
    );
    let unstamped = OptimizationPolicy {
        omit_comment: true,
        ..policy()
    };
    let OptimizeOutcome::Optimized(plain) = run(&source, &unstamped) else {
        panic!("GIF should optimize");
    };
    assert!(
        matches!(run(&plain.bytes, &policy()), OptimizeOutcome::Skipped(s) if s.reason == ReasonCode::InsufficientSavings)
    );
}

#[test]
fn gif_comments_are_kept_or_stripped_and_stamped() {
    let mut source = gif_fixture();
    source.splice(19..19, b"\x21\xfe\x08a remark\0".iter().copied());
    for strip_metadata in [false, true] {
        let policy = OptimizationPolicy {
            strip_metadata,
            ..policy()
        };
        let OptimizeOutcome::Optimized(output) = run(&source, &policy) else {
            panic!("GIF should optimize");
        };
        let verified = validate(&source, &output.bytes, &policy);
        assert!(verified.passed, "{verified:?}");
        let comments = Gif::parse(&output.bytes)
            .expect("GIF")
            .comments()
            .expect("comments");
        let (stamp, earlier) = comments.split_last().expect("optimization comment");
        assert!(stamp.starts_with(b"Optimized by "));
        let kept: &[Vec<u8>] = if strip_metadata {
            &[]
        } else {
            &[b"a remark".to_vec()]
        };
        assert_eq!(earlier, kept);

        let at = output
            .bytes
            .windows(stamp.len())
            .position(|w| w == stamp.as_slice())
            .expect("stamp text");
        let mut other = output.bytes.clone();
        other[at] = b'o';
        assert_eq!(
            validate(&source, &other, &policy).reason,
            Some(ReasonCode::MetadataIntegrityFailed)
        );
    }

    // GIF87a has no extensions, so its copies carry no comment.
    let mut old = gif_fixture();
    old[..6].copy_from_slice(b"GIF87a");
    let OptimizeOutcome::Optimized(output) = run(&old, &policy()) else {
        panic!("GIF87a should optimize");
    };
    assert!(validate(&old, &output.bytes, &policy()).passed);
    assert!(
        Gif::parse(&output.bytes)
            .expect("GIF87a")
            .comments()
            .expect("comments")
            .is_empty()
    );
}

#[test]
fn gif_xmp_is_kept_or_stripped() {
    const PACKET: &[u8] = b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"/>";
    let mut xmp = b"\x21\xff\x0bXMP DataXMP".to_vec();
    xmp.extend_from_slice(PACKET);
    xmp.push(1);
    xmp.extend((0..=255u8).rev());
    xmp.push(0);
    let mut source = gif_fixture();
    source.splice(19..19, xmp.iter().copied());
    for strip_metadata in [false, true] {
        let policy = OptimizationPolicy {
            strip_metadata,
            ..policy()
        };
        let OptimizeOutcome::Optimized(output) = run(&source, &policy) else {
            panic!("GIF with XMP should optimize");
        };
        assert!(validate(&source, &output.bytes, &policy).passed);
        let kept = Gif::parse(&output.bytes).expect("GIF").xmp().expect("xmp");
        assert_eq!(kept, (!strip_metadata).then_some(PACKET));
    }
    // A copy that lost the XMP does not pass when metadata is kept.
    let OptimizeOutcome::Optimized(stripped) = run(
        &source,
        &OptimizationPolicy {
            strip_metadata: true,
            ..policy()
        },
    ) else {
        panic!("GIF with XMP should optimize");
    };
    assert_eq!(
        validate(&source, &stripped.bytes, &policy()).reason,
        Some(ReasonCode::MetadataIntegrityFailed)
    );
}

#[test]
fn omit_comment_leaves_copies_unstamped() {
    let policy = OptimizationPolicy {
        omit_comment: true,
        ..policy()
    };
    let stamped = |bytes: &[u8]| bytes.windows(13).any(|w| w == b"Optimized by ");
    let jpeg = svelpix_codecs::encode_jpeg(
        &svelpix_codecs::synthetic::photo_like(256, 192),
        &svelpix_codecs::JpegEncodeParams {
            quality: 98,
            sampling: svelpix_codecs::ChromaSampling { h: 1, v: 1 },
            tables: svelpix_codecs::QuantTables::AnnexK,
            progressive: false,
        },
    )
    .expect("JPEG fixture");
    for source in [png_fixture(), gif_fixture(), jpeg] {
        for (policy, comment) in [(policy, false), (self::policy(), true)] {
            let OptimizeOutcome::Optimized(output) = run(&source, &policy) else {
                panic!("fixture should optimize");
            };
            assert_eq!(stamped(&output.bytes), comment);
            let verified = validate(&source, &output.bytes, &policy);
            assert!(verified.passed, "{verified:?}");
        }
    }
}
#[test]
fn png_stamp_skips_reruns_unless_the_profile_is_stronger() {
    let balanced = OptimizationPolicy {
        profile: Profile::Balanced,
        ..policy()
    };
    let OptimizeOutcome::Optimized(output) = run(&png_fixture(), &balanced) else {
        panic!("PNG should optimize");
    };
    for (profile, skipped) in [
        (Profile::Lossless, true),
        (Profile::Balanced, true),
        (Profile::MaximumCompression, false),
    ] {
        let policy = OptimizationPolicy {
            profile,
            ..balanced
        };
        let inspection = inspect_for_optimization(&output.bytes, &policy);
        assert_eq!(
            inspection.capability.reason == Some(ReasonCode::AlreadyOptimized),
            skipped,
            "{profile:?}: {inspection:?}"
        );
    }
}
#[test]
fn stamped_copies_are_stripped_once_when_reoptimizing() {
    let mut gif = gif_fixture();
    gif.splice(19..19, b"\x21\xfe\x08a remark\0".iter().copied());
    for source in [png_fixture(), gif] {
        let OptimizeOutcome::Optimized(copy) = run(&source, &policy()) else {
            panic!("source should optimize");
        };
        let already = |bytes: &[u8], policy: &OptimizationPolicy| matches!(run(bytes, policy), OptimizeOutcome::Skipped(s) if s.reason == ReasonCode::AlreadyOptimized);
        // A weaker profile, so only the metadata is a reason to run again.
        let mut strip = OptimizationPolicy {
            strip_metadata: true,
            profile: Profile::Balanced,
            ..policy()
        };
        assert!(already(&copy.bytes, &strip), "off by default");
        strip.reoptimize_copies = true;
        let OptimizeOutcome::Optimized(stripped) = run(&copy.bytes, &strip) else {
            panic!("metadata should be removed");
        };
        let has = |text: &[u8]| stripped.bytes.windows(text.len()).any(|w| w == text);
        assert!(!has(b"a remark"));
        assert!(has(b"profile=maximum_compression"));
        assert!(!has(b"profile=balanced"));
        assert!(already(&stripped.bytes, &strip));
    }
}

#[test]
fn gif_refuses_extensions_and_corruption() {
    let source = gif_fixture();
    for extension in [
        &b"\x21\xff\x0bXMP DataXMP\0"[..],
        b"\x21\x01\x0c\0\0\0\0\0\0\0\0\0\0\0\0\0",
    ] {
        let mut unsupported = source.clone();
        unsupported.splice(19..19, extension.iter().copied());
        assert!(
            matches!(run(&unsupported, &policy()), OptimizeOutcome::Skipped(s)
            if s.reason == ReasonCode::UnknownAuxiliaryData)
        );
    }
    let mut corrupt = source.clone();
    let descriptor = source.iter().position(|&b| b == 0x2c).expect("descriptor");
    corrupt[descriptor + 10] = 0xff;
    for bad in [&source[..source.len() - 3], &corrupt] {
        assert!(matches!(run(bad, &policy()), OptimizeOutcome::Skipped(s)
            if s.reason == ReasonCode::InvalidContainer));
    }
}
