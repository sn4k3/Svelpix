use std::borrow::Cow;
use std::sync::atomic::AtomicBool;

use svelpix_codecs::lossless::png::Png;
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
    let signatures: [&[u8]; 7] = [
        b"\x89PNG\r\n\x1a\n",
        b"RIFF\0\0\0\0WEBP",
        b"\0\0\0\0ftypavif",
        b"\0\0\0\0ftypheic",
        b"\xff\x0a",
        b"II*\0",
        b"GIF89a",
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
    assert_eq!(
        output.bytes,
        png().optimize_with_level(None, 0).expect("level 0")
    );
    assert_ne!(output.bytes, png().optimize(None).expect("default level"));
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
        for kind in [b"tEXt", b"zTXt", b"iTXt", b"tIME"] {
            assert_eq!(
                output.bytes.windows(4).any(|window| window == kind),
                !strip_metadata
            );
        }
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
fn png_rejects_animation_truncation_and_crc_errors_before_decoding() {
    let source = png_fixture();
    let mut animated = source.clone();
    animated.splice(33..33, chunk(b"acTL", &[0, 0, 0, 1, 0, 0, 0, 0]));
    assert!(
        matches!(run(&animated, &policy()), OptimizeOutcome::Skipped(s)
        if s.reason == ReasonCode::UnsupportedOperation && s.detail == "animated PNG")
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

fn gif_fixture() -> Vec<u8> {
    let mut data = b"GIF89a\x10\0\x10\0\x80\x01\0\0\0\0\xff\xff\xff".to_vec();
    data.extend_from_slice(b"\x21\xff\x0bNETSCAPE2.0\x03\x01\x03\0\0");
    for (delay, disposal, left, flags) in [(7, 4, 0, 0), (11, 12, 2, 0xc0)] {
        data.extend_from_slice(&[0x21, 0xf9, 4, disposal | 1, delay, 0, 0, 0]);
        data.extend_from_slice(&[0x2c, left, 0, 1, 0, 8, 0, 8, 0, flags]);
        if flags & 0x80 != 0 {
            data.extend_from_slice(&[0xff, 0, 0, 0, 0xff, 0]);
        }
        let mut frame = gif::Frame {
            width: 8,
            height: 8,
            buffer: Cow::Owned([0, 0, 1, 1].repeat(16)),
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
    assert!(
        matches!(run(&output.bytes, &policy()), OptimizeOutcome::Skipped(s) if s.reason == ReasonCode::InsufficientSavings)
    );
}

#[test]
fn gif_refuses_extensions_and_corruption() {
    let source = gif_fixture();
    for extension in [
        &b"\x21\xfe\x01x\0"[..],
        b"\x21\xff\x0bXMP DataXMP\0",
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
