use std::sync::atomic::AtomicBool;
use svelpix_codecs::lossless::{tiff::Tiff, webp::Webp};
use svelpix_core::{
    ImageFormat, MinSavings, OptimizationPolicy, OptimizeOutcome, Profile, ReasonCode, inspect,
    optimize, validate,
};

fn policy() -> OptimizationPolicy {
    OptimizationPolicy {
        profile: Profile::MaximumCompression,
        min_savings: MinSavings {
            bytes: 1,
            percent: 0.,
        },
        ..Default::default()
    }
}

fn run(data: &[u8], policy: &OptimizationPolicy) -> OptimizeOutcome {
    optimize(data, policy, &AtomicBool::new(false)).outcome
}

fn accepted(data: &[u8], policy: &OptimizationPolicy) -> svelpix_core::Optimized {
    let output = match run(data, policy) {
        OptimizeOutcome::Optimized(o) => o,
        OptimizeOutcome::Skipped(s) => panic!("{s:?}"),
    };
    assert!(output.bytes.len() < data.len());
    let result = validate(data, &output.bytes, policy);
    assert!(result.passed, "{result:?}");
    output
}

fn skipped(data: &[u8], policy: &OptimizationPolicy, reason: ReasonCode) {
    let result = run(data, policy);
    assert!(
        matches!(&result,OptimizeOutcome::Skipped(s) if s.reason==reason),
        "{result:?}"
    );
}

fn chunk(tag: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut bytes = tag.to_vec();
    bytes.extend((body.len() as u32).to_le_bytes());
    bytes.extend(body);
    if body.len() % 2 == 1 {
        bytes.push(0)
    }
    bytes
}
fn finish_riff(data: &mut [u8]) {
    let len = data.len() - 8;
    data[4..8].copy_from_slice(&(len as u32).to_le_bytes());
}
fn webp_fixture(lossless: bool) -> Vec<u8> {
    let mut pixels = Vec::new();
    for y in 0..128 {
        for x in 0..128 {
            let v = ((x * 7 + y * 13 + x * y / 9) % 256) as u8;
            pixels.extend([v, v, v, if x == 0 { 0 } else { (x * 3 + y) as u8 }]);
        }
    }
    let mut config = webp::WebPConfig::new().expect("config");
    config.quality = 100.;
    config.lossless = i32::from(lossless);
    config.exact = 1;
    config.method = 0;
    let encoded = webp::Encoder::from_rgba(&pixels, 128, 128)
        .encode_advanced(&config)
        .expect("encode");
    let mut bytes = b"RIFF\0\0\0\0WEBP".to_vec();
    bytes.extend(chunk(
        b"VP8X",
        &[
            if lossless { 60 } else { 28 },
            0,
            0,
            0,
            127,
            0,
            0,
            127,
            0,
            0,
        ],
    ));
    if lossless {
        bytes.extend(chunk(b"ICCP", b"opaque profile"));
    }
    let start = if &encoded[12..16] == b"VP8X" { 30 } else { 12 };
    bytes.extend(&encoded[start..]);
    bytes.extend(chunk(b"EXIF", b"Exif\0\0orientation"));
    bytes.extend(chunk(b"XMP ", b"packet!"));
    finish_riff(&mut bytes);
    bytes
}

#[test]
fn webp_exact_and_metadata() {
    let source = webp_fixture(true);
    let pixels = Webp::parse(&source)
        .expect("parse")
        .decode()
        .expect("decode");
    assert_eq!(&pixels[512..516], &[13, 13, 13, 0]);
    for strip_metadata in [false, true] {
        let policy = OptimizationPolicy {
            strip_metadata,
            ..policy()
        };
        let output = accepted(&source, &policy);
        assert!(output.selected.candidate.is_lossless());
        assert_eq!(
            Webp::parse(&output.bytes)
                .expect("parse")
                .decode()
                .expect("decode"),
            pixels
        );
        for (tag, body) in [
            (b"ICCP", &b"opaque profile"[..]),
            (b"EXIF", b"Exif\0\0orientation"),
            (b"XMP ", b"packet!"),
        ] {
            let raw = chunk(tag, body);
            assert_eq!(
                output.bytes.windows(raw.len()).any(|w| w == raw),
                !strip_metadata || tag == b"ICCP"
            );
        }
        assert_eq!(output.bytes[20], if strip_metadata { 48 } else { 60 });
        if !strip_metadata {
            let mut changed = output.bytes.clone();
            changed[38] ^= 1;
            assert_eq!(
                validate(&source, &changed, &policy).reason,
                Some(ReasonCode::MetadataIntegrityFailed)
            );
        }
    }
}

#[test]
fn webp_strips_exif_except_display_orientation() {
    let source = webp_fixture(true);
    let exif = source.windows(4).position(|w| w == b"EXIF").expect("EXIF");
    let end = exif + chunk(b"EXIF", b"Exif\0\0orientation").len();
    let mut tiff = *b"MM\0*\0\0\0\x08\0\x02\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\x01\x0f\0\x02\0\0\0\x04Cam\0\0\0\0\0";
    for (orientation, prefix) in [(6, true), (6, false), (1, false)] {
        tiff[19] = orientation;
        let mut payload = if prefix {
            b"Exif\0\0".to_vec()
        } else {
            Vec::new()
        };
        payload.extend_from_slice(&tiff);
        let raw = chunk(b"EXIF", &payload);
        let mut source = source.clone();
        source.splice(exif..end, raw.clone());
        finish_riff(&mut source);
        let original = accepted(&source, &policy());
        assert!(original.bytes.windows(raw.len()).any(|w| w == raw));

        let strip = OptimizationPolicy {
            strip_metadata: true,
            ..policy()
        };
        let output = accepted(&source, &strip);
        assert!(
            !output
                .bytes
                .windows(4)
                .any(|w| w == b"Cam\0" || w == b"XMP ")
        );
        if orientation == 6 {
            let minimal = svelpix_container::exif::orientation_only(6);
            let expected = chunk(b"EXIF", &minimal[6..]);
            assert_eq!(output.bytes[20], 56);
            let start = output
                .bytes
                .windows(expected.len())
                .position(|w| w == expected)
                .expect("one-tag EXIF");
            let mut changed = output.bytes.clone();
            changed.splice(start..start + expected.len(), raw);
            finish_riff(&mut changed);
            assert_eq!(
                validate(&source, &changed, &strip).reason,
                Some(ReasonCode::MetadataIntegrityFailed)
            );
        } else {
            assert_eq!(output.bytes[20], 48);
            assert!(!output.bytes.windows(4).any(|w| w == b"EXIF"));
        }
    }
}

#[test]
fn vp8_uses_scored_profile_and_preserves_alpha() {
    let source = webp_fixture(false);
    skipped(
        &source,
        &OptimizationPolicy {
            profile: Profile::Lossless,
            ..policy()
        },
        ReasonCode::UnsupportedOperation,
    );
    let policy = policy();
    let output = accepted(&source, &policy);
    assert!(!output.selected.candidate.is_lossless());
    assert!(
        output.selected.score.expect("score")
            >= policy.profile.min_ssimulacra2().expect("threshold")
    );
    assert!(output.evaluated.len() <= policy.profile.candidate_budget());
    let alpha = |data: &[u8]| {
        Webp::parse(data)
            .expect("parse")
            .decode()
            .expect("decode")
            .into_iter()
            .skip(3)
            .step_by(4)
            .collect::<Vec<_>>()
    };
    assert_eq!(alpha(&source), alpha(&output.bytes));
    let mut bad_icc = source;
    bad_icc[20] |= 32;
    bad_icc.splice(30..30, chunk(b"ICCP", b"bad profile"));
    finish_riff(&mut bad_icc);
    skipped(&bad_icc, &policy, ReasonCode::UnsupportedColorProfile);
}

#[test]
fn webp_rejects_animation_unknown_chunks_and_corrupt_streams() {
    let original = webp_fixture(true);
    for (tag, reason) in [
        (b"ANIM", ReasonCode::UnsupportedOperation),
        (b"ANMF", ReasonCode::UnsupportedOperation),
        (b"abcd", ReasonCode::UnknownAuxiliaryData),
    ] {
        let mut data = original.clone();
        data.extend(chunk(tag, b"opaque"));
        finish_riff(&mut data);
        skipped(&data, &policy(), reason);
    }
    skipped(
        &original[..original.len() - 1],
        &policy(),
        ReasonCode::InvalidContainer,
    );
    let mut corrupt = original;
    let index = corrupt
        .windows(4)
        .position(|w| w == b"VP8L")
        .expect("image");
    corrupt[index + 8] = 0;
    skipped(&corrupt, &policy(), ReasonCode::InvalidContainer);
}

// Build classic TIFF directly so test inputs are independent of the writer.
fn tiff_fixture(big: bool, tiled: bool, photo: u16, depth: u16, channels: u16) -> Vec<u8> {
    let short = |n: u16| {
        if big {
            n.to_be_bytes()
        } else {
            n.to_le_bytes()
        }
    };
    let long = |n: u32| {
        if big {
            n.to_be_bytes()
        } else {
            n.to_le_bytes()
        }
    };
    let mut data = if big {
        b"MM\0*\0\0\0\x08".to_vec()
    } else {
        b"II*\0\x08\0\0\0".to_vec()
    };
    let mut tags = vec![
        (256, 4, 1, 32),
        (257, 4, 1, 32),
        (258, 3, channels as u32, depth as u32),
        (259, 3, 1, 1),
        (262, 3, 1, photo as u32),
        (274, 3, 1, 6),
        (277, 3, 1, channels as u32),
        (700, 1, 8, 0),
        (33723, 7, 8, 0),
        (34377, 7, 8, 0),
        (34675, 7, 8, 0),
        (34665, 4, 1, 0),
        (34853, 4, 1, 0),
    ];
    let size = 32 * 32 * u32::from(channels) * u32::from(depth) / 8;
    if tiled {
        tags.extend([
            (322, 4, 1, 16),
            (323, 4, 1, 16),
            (324, 4, 4, 0),
            (325, 4, 4, 0),
        ])
    } else {
        tags.extend([(273, 4, 1, 0), (278, 4, 1, 32), (279, 4, 1, size)])
    }
    if photo == 3 {
        tags.push((320, 3, 768, 0))
    }
    if channels == 4 {
        tags.push((338, 3, 1, 2))
    }
    tags.sort_unstable();
    data.extend(short(tags.len() as u16));
    let mut extra = Vec::new();
    let base = 8 + 6 + 12 * tags.len() as u32;
    let pixels = 4096;
    for (tag, kind, count, value) in tags {
        data.extend(short(tag));
        data.extend(short(kind));
        data.extend(long(count));
        let offset = base + extra.len() as u32;
        match tag {
            700 | 33723 | 34377 | 34675 => {
                data.extend(long(offset));
                extra.extend(match tag {
                    700 => b"xmpdata\0",
                    33723 => b"iptc!!!\0",
                    34377 => b"photosh\0",
                    _ => b"profile\0",
                });
            }
            34665 | 34853 => {
                data.extend(long(offset));
                extra.extend(short(1));
                extra.extend(short(if tag == 34665 { 36867 } else { 18 }));
                extra.extend(short(2));
                extra.extend(long(8));
                extra.extend(long(offset + 18));
                extra.extend(long(0));
                extra.extend(if tag == 34665 {
                    b"example\0"
                } else {
                    b"gpsdata\0"
                });
            }
            258 if count > 1 => {
                data.extend(long(offset));
                for _ in 0..count {
                    extra.extend(short(depth));
                }
            }
            320 => {
                data.extend(long(offset));
                for i in 0..768 {
                    extra.extend(short(i));
                }
            }
            273 => data.extend(long(pixels)),
            324 | 325 => {
                data.extend(long(offset));
                for i in 0..4 {
                    extra.extend(long(if tag == 324 {
                        pixels + i * size / 4
                    } else {
                        size / 4
                    }));
                }
            }
            _ if kind == 3 => {
                data.extend(short(value as u16));
                data.extend([0; 2]);
            }
            _ => data.extend(long(value)),
        }
    }
    data.extend(long(0));
    data.extend(extra);
    data.resize(pixels as usize, 0);
    for i in 0..size / (u32::from(depth) / 8) {
        if depth == 8 {
            data.push(i as u8)
        } else {
            data.extend(short((i * 37) as u16))
        }
    }
    data
}

fn little_long(bytes: &[u8]) -> usize {
    u32::from_le_bytes(bytes[..4].try_into().expect("long")) as usize
}
fn entry(data: &[u8], tag: u16) -> usize {
    let start = little_long(&data[4..]) + 2;
    start
        + 12 * data[start..]
            .as_chunks::<12>()
            .0
            .iter()
            .position(|e| e[..2] == tag.to_le_bytes())
            .expect("tag")
}

#[test]
fn tiff_roundtrips_samples_directories_and_endianness() {
    for big in [false, true] {
        for tiled in [false, true] {
            for (photo, depth, channels) in
                [(1, 8, 1), (0, 16, 1), (2, 8, 3), (2, 16, 4), (3, 8, 1)]
            {
                let source = tiff_fixture(big, tiled, photo, depth, channels);
                let output = accepted(&source, &policy());
                let a = Tiff::parse(&source).expect("parse");
                let b = Tiff::parse(&output.bytes).expect("output");
                assert_eq!(&source[..4], &output.bytes[..4]);
                assert_eq!(
                    a.decode(1 << 20).expect("source"),
                    b.decode(1 << 20).expect("copy")
                );
                assert!(a.metadata_equal(&b, false));
                if !big {
                    for tag in [34665, 34853] {
                        let pointer = |d: &[u8]| little_long(&d[entry(d, tag) + 8..]);
                        assert_ne!(pointer(&source), pointer(&output.bytes));
                        let value = little_long(&output.bytes[pointer(&output.bytes) + 10..]);
                        let mut changed = output.bytes.clone();
                        changed[value] ^= 1;
                        assert_eq!(
                            validate(&source, &changed, &policy()).reason,
                            Some(ReasonCode::MetadataIntegrityFailed)
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn tiff_strips_private_metadata_and_keeps_orientation_and_icc() {
    let strip = OptimizationPolicy {
        strip_metadata: true,
        ..policy()
    };
    for orientation in [1, 6] {
        let mut source = tiff_fixture(false, true, 2, 8, 3);
        let offset = entry(&source, 274) + 8;
        source[offset] = orientation;
        let original = accepted(&source, &policy());
        let stripped = accepted(&source, &strip);
        let data = &stripped.bytes;
        assert_eq!(data[entry(data, 274) + 8], orientation);
        assert!(data.windows(8).any(|w| w == b"profile\0"));
        for bytes in [
            b"example\0",
            b"gpsdata\0",
            b"xmpdata\0",
            b"iptc!!!\0",
            b"photosh\0",
        ] {
            assert!(original.bytes.windows(8).any(|w| w == bytes));
            assert!(!data.windows(8).any(|w| w == bytes));
        }
        assert_eq!(
            validate(&source, &original.bytes, &strip).reason,
            Some(ReasonCode::MetadataIntegrityFailed)
        );
        let mut changed = data.clone();
        changed[entry(data, 274) + 8] ^= 1;
        assert_eq!(
            validate(&source, &changed, &strip).reason,
            Some(ReasonCode::MetadataIntegrityFailed)
        );
    }
}

#[test]
fn tiff_refuses_unsafe_layouts_and_malformed_inputs() {
    let source = tiff_fixture(false, false, 1, 8, 1);
    let exif = entry(&source, 34665);
    let child = little_long(&source[exif + 8..]);
    for (where_, tag) in [(child + 2, 37500u16), (exif, 330), (exif, 60000)] {
        let mut data = source.clone();
        data[where_..where_ + 2].copy_from_slice(&tag.to_le_bytes());
        skipped(&data, &policy(), ReasonCode::UnsupportedMetadataLayout);
    }
    let mut jpeg = source.clone();
    jpeg[entry(&source, 259) + 8] = 7;
    skipped(&jpeg, &policy(), ReasonCode::UnsupportedMetadataLayout);
    let mut dng = source.clone();
    dng[exif..exif + 2].copy_from_slice(&50706u16.to_le_bytes());
    skipped(&dng, &policy(), ReasonCode::UnsupportedOperation);
    let mut pages = source.clone();
    pages[10 + 12 * usize::from(source[8])] = 8;
    skipped(&pages, &policy(), ReasonCode::UnsupportedOperation);
    skipped(
        b"II+\0\x08\0\0\0",
        &policy(),
        ReasonCode::UnsupportedOperation,
    );
    skipped(
        &source[..source.len() - 1],
        &policy(),
        ReasonCode::InvalidContainer,
    );
    let mut bad = source;
    bad[exif + 8..exif + 12].fill(255);
    skipped(&bad, &policy(), ReasonCode::InvalidContainer);
}

#[test]
fn switches_and_limits_precede_decode() {
    for (format, data) in [
        (ImageFormat::Webp, webp_fixture(false)),
        (ImageFormat::Tiff, tiff_fixture(true, true, 2, 16, 4)),
    ] {
        let mut policy = policy();
        policy.limits.max_pixels = 16;
        assert_eq!(
            inspect(&data, &policy.limits).capability.reason,
            Some(ReasonCode::ResourceLimit)
        );
        policy.formats.set(format, false);
        skipped(&data, &policy, ReasonCode::FormatDisabled);
    }
}
