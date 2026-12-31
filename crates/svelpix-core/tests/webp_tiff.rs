use std::sync::atomic::AtomicBool;
use svelpix_codecs::lossless::{
    animation::WebpFrames,
    tiff::Tiff,
    webp::{AnimatedWebp, Webp},
};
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
fn webp_rejects_misplaced_animation_unknown_chunks_and_corrupt_streams() {
    let original = webp_fixture(true);
    for (tag, reason) in [
        (b"ANIM", ReasonCode::InvalidContainer),
        (b"ANMF", ReasonCode::InvalidContainer),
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

fn animated_webp_fixture(coding: [bool; 3], changed: bool) -> Vec<u8> {
    let mut result = b"RIFF\0\0\0\0WEBP".to_vec();
    result.extend(chunk(b"VP8X", &[30, 0, 0, 0, 127, 0, 0, 127, 0, 0]));
    result.extend(chunk(b"ANIM", &[0, 0, 0, 0, 2, 0]));
    for (index, lossless) in coding.into_iter().enumerate() {
        let edge = if index == 0 { 128 } else { 96 };
        let mut pixels = Vec::new();
        for y in 0..edge {
            for x in 0..edge {
                let gray = ((x * 7 + y * 13 + x * y / 9) % 256) as u8;
                let gray = if changed && index == 1 {
                    255 - gray
                } else {
                    gray
                };
                let alpha = if x < 8 { 0 } else { (x * 3 + y) as u8 };
                pixels.extend([gray, gray, gray, alpha]);
            }
        }
        let mut config = webp::WebPConfig::new().expect("config");
        config.quality = 100.;
        config.lossless = i32::from(lossless);
        config.exact = 1;
        config.method = 0;
        let encoded = webp::Encoder::from_rgba(&pixels, edge, edge)
            .encode_advanced(&config)
            .expect("encode");
        let mut frame = vec![0; 16];
        frame[0] = index as u8 * 2;
        frame[3] = index as u8 * 3;
        frame[6] = (edge - 1) as u8;
        frame[9] = (edge - 1) as u8;
        frame[12] = 40 + index as u8 * 20;
        frame[15] = [2, 1, 0][index];
        let start = if &encoded[12..16] == b"VP8X" { 30 } else { 12 };
        frame.extend(&encoded[start..]);
        result.extend(chunk(b"ANMF", &frame));
    }
    result.extend(chunk(b"EXIF", b"Exif\0\0orientation"));
    result.extend(chunk(b"XMP ", b"packet"));
    finish_riff(&mut result);
    result
}

fn riff_chunk_at(bytes: &[u8], tag: &[u8; 4], occurrence: usize) -> usize {
    let mut at = 12;
    let mut matches = 0;
    loop {
        let len = little_long(&bytes[at + 4..]);
        if &bytes[at..at + 4] == tag {
            if matches == occurrence {
                return at;
            }
            matches += 1;
        }
        at += 8 + len + len % 2;
    }
}

#[test]
fn animated_webp_recompresses_exact_frames_and_keeps_lossy_frames_in_lossless_profile() {
    for coding in [[true; 3], [false, true, false]] {
        let source = animated_webp_fixture(coding, false);
        assert!(Webp::parse(&source).is_err());
        let frames = AnimatedWebp::parse(&source).expect("animation");
        let canvases = |bytes| {
            WebpFrames::new(bytes, 1 << 24)
                .expect("canvases")
                .collect::<Result<Vec<_>, _>>()
                .expect("canvases")
        };
        let lossless = OptimizationPolicy {
            profile: Profile::Lossless,
            strip_metadata: true,
            ..policy()
        };
        let copy = accepted(&source, &lossless);
        assert!(copy.selected.candidate.is_lossless());
        assert!(copy.selected.pixel_exact);
        assert_eq!(canvases(&source), canvases(&copy.bytes));
        assert_eq!(copy.bytes[20], 18);
        assert!(
            !copy
                .bytes
                .windows(4)
                .any(|tag| tag == b"EXIF" || tag == b"XMP ")
        );
        let back = AnimatedWebp::parse(&copy.bytes).expect("copy");
        for (frame, other) in frames.frames.iter().zip(&back.frames) {
            assert_eq!(
                frame.decode().expect("frame"),
                other.decode().expect("frame")
            );
            if !frame.lossless {
                assert!(frame.image_equal(other));
            }
        }
        let scored = accepted(&source, &policy());
        if coding.contains(&false) {
            assert!(scored.selected.score.is_some());
        } else {
            assert!(scored.selected.pixel_exact);
        }
    }
}

#[test]
fn animated_webp_search_scores_canvases_with_exact_alpha() {
    use svelpix_core::{Candidate, CustomProfile};
    let mut source = animated_webp_fixture([false; 3], false);
    let icc = svelpix_codecs::color::test_profiles::srgb();
    source[20] |= 32;
    source.splice(30..30, chunk(b"ICCP", &icc));
    finish_riff(&mut source);
    skipped(
        &source,
        &OptimizationPolicy {
            profile: Profile::Lossless,
            ..policy()
        },
        ReasonCode::UnsupportedOperation,
    );
    let profile = Profile::Custom(CustomProfile {
        adaptive: true,
        min_quality: 50,
        quality: 95,
        min_score: 80,
        ..CustomProfile::default()
    });
    let policy = OptimizationPolicy {
        profile,
        ..policy()
    };
    let output = accepted(&source, &policy);
    assert!(matches!(
        output.selected.candidate,
        Candidate::WebpReencode { quality: 50..=95 }
    ));
    assert!(output.evaluated.len() <= profile.candidate_budget());
    assert!(output.selected.score.expect("canvas score") >= 80.);
    assert!(
        output
            .validation
            .checks
            .iter()
            .any(|c| c.id == "alpha_exact")
    );
    assert_eq!(
        validate(&source, &output.bytes, &policy).score,
        output.selected.score
    );
    assert_eq!(
        AnimatedWebp::parse(&output.bytes).expect("animation").icc,
        Some(icc.as_slice())
    );
    let resized = svelpix_core::export(
        &source,
        &svelpix_core::ExportOptions::default(),
        &policy,
        &AtomicBool::new(false),
    );
    assert!(
        matches!(resized.outcome, svelpix_core::ExportOutcome::Skipped(s) if s.reason == ReasonCode::UnsupportedOperation)
    );
}

#[test]
fn animated_webp_work_limits_precede_frame_decode() {
    let mut source = animated_webp_fixture([false; 3], false);
    let mut policy = policy();
    policy.limits.max_pixels = u64::MAX;
    policy.limits.memory_budget_bytes = u64::MAX;
    for edge in [8000_u32, 20000] {
        let size = (edge - 1).to_le_bytes();
        source[24..27].copy_from_slice(&size[..3]);
        source[27..30].copy_from_slice(&size[..3]);
        skipped(&source, &policy, ReasonCode::ResourceLimit);
    }
}

#[test]
fn animated_webp_validation_rejects_changed_duration_loop_and_pixels() {
    let source = animated_webp_fixture([true; 3], false);
    let output = accepted(&source, &policy());
    for (tag, offset) in [(b"ANIM", 4), (b"ANMF", 12)] {
        let mut edited = output.bytes.clone();
        let at = riff_chunk_at(&edited, tag, 0);
        edited[at + 8 + offset] ^= 1;
        assert!(!validate(&source, &edited, &policy()).passed);
    }
    let changed = animated_webp_fixture([true; 3], true);
    assert!(!validate(&changed, &output.bytes, &policy()).passed);
}

#[test]
fn animated_webp_rejects_malformed_riff_and_frames() {
    let source = animated_webp_fixture([true; 3], false);
    let anim = riff_chunk_at(&source, b"ANIM", 0);
    let first = riff_chunk_at(&source, b"ANMF", 0);
    let second = riff_chunk_at(&source, b"ANMF", 1);
    for (at, value, reason) in [
        (20, 28, ReasonCode::InvalidContainer),
        (20, 14, ReasonCode::InvalidContainer),
        (21, 1, ReasonCode::InvalidContainer),
        (anim, b'Z', ReasonCode::UnknownAuxiliaryData),
        (anim + 4, 5, ReasonCode::InvalidContainer),
        (first + 8 + 6, 126, ReasonCode::InvalidContainer),
        (first + 8 + 15, 128, ReasonCode::InvalidContainer),
        (second + 8, 24, ReasonCode::InvalidContainer),
        (second + 24, b'Z', ReasonCode::UnknownAuxiliaryData),
    ] {
        let mut bad = source.clone();
        bad[at] = value;
        skipped(&bad, &policy(), reason);
    }
    let mut duplicate = source.clone();
    duplicate.splice(anim..anim, source[anim..anim + 14].iter().copied());
    finish_riff(&mut duplicate);
    skipped(&duplicate, &policy(), ReasonCode::InvalidContainer);
    let mut trailing = source;
    trailing.push(0);
    skipped(&trailing, &policy(), ReasonCode::InvalidContainer);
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
    if matches!(channels, 2 | 4) {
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
            258 if count == 2 => {
                data.extend(short(depth));
                data.extend(short(depth));
            }
            258 if count > 2 => {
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
fn tiff_optimization_roundtrips_grayscale_alpha() {
    for big in [false, true] {
        for depth in [8, 16] {
            let source = tiff_fixture(big, false, 1, depth, 2);
            let input = Tiff::parse(&source).expect("grayscale-alpha TIFF");
            let output = accepted(&source, &policy());
            let copy = Tiff::parse(&output.bytes).expect("optimized TIFF");
            let (before, before_depth) = input.samples(1 << 20).expect("input samples");
            let (after, after_depth) = copy.samples(1 << 20).expect("output samples");
            assert!(after.alpha);
            assert_eq!(after.channels, 2);
            assert_eq!(
                (before_depth, after_depth),
                (u32::from(depth), u32::from(depth))
            );
            assert_eq!(before.data, after.data);
            assert!(input.metadata_equal(&copy, false));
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
    skipped(&pages, &policy(), ReasonCode::UnsupportedMetadataLayout);
    // BigTIFF with no directory, or with 4-byte offsets.
    skipped(b"II+\0\x08\0\0\0", &policy(), ReasonCode::InvalidContainer);
    skipped(
        b"II+\0\x04\0\0\0\x10\0\0\0\0\0\0\0",
        &policy(),
        ReasonCode::UnsupportedMetadataLayout,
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

/// A 32×32 8-bit grey BigTIFF: LONG8 strip offset and size, inline XMP,
/// an out-of-line ICC profile and an EXIF directory whose pointer is LONG8
/// (16) or IFD8 (18).
fn bigtiff_fixture(big_endian: bool, pointer: u16) -> Vec<u8> {
    let short = |n: u16| {
        if big_endian {
            n.to_be_bytes()
        } else {
            n.to_le_bytes()
        }
    };
    let long = |n: u32| {
        if big_endian {
            n.to_be_bytes()
        } else {
            n.to_le_bytes()
        }
    };
    let long8 = |n: u64| {
        if big_endian {
            n.to_be_bytes()
        } else {
            n.to_le_bytes()
        }
    };
    let entry = |out: &mut Vec<u8>, tag: u16, kind: u16, count: u64, value: &[u8]| {
        out.extend(short(tag));
        out.extend(short(kind));
        out.extend(long8(count));
        let mut field = value.to_vec();
        field.resize(8, 0);
        out.extend(field);
    };
    let pixels: u64 = 4096;
    let (icc, child, date) = (272u64, 284u64, 320u64);
    let mut data = if big_endian {
        b"MM\0+".to_vec()
    } else {
        b"II+\0".to_vec()
    };
    data.extend(short(8));
    data.extend(short(0));
    data.extend(long8(16));
    data.extend(long8(12));
    for (tag, kind, count, value) in [
        (256, 4, 1, long(32).to_vec()),
        (257, 4, 1, long(32).to_vec()),
        (258, 3, 1, short(8).to_vec()),
        (259, 3, 1, short(1).to_vec()),
        (262, 3, 1, short(1).to_vec()),
        (273, 16, 1, long8(pixels).to_vec()),
        (277, 3, 1, short(1).to_vec()),
        (278, 4, 1, long(32).to_vec()),
        (279, 16, 1, long8(1024).to_vec()),
        (700, 1, 8, b"xmpdata\0".to_vec()),
        (34665, pointer, 1, long8(child).to_vec()),
        (34675, 7, 12, long8(icc).to_vec()),
    ] {
        entry(&mut data, tag, kind, count, &value);
    }
    data.extend(long8(0));
    assert_eq!(data.len() as u64, icc);
    data.extend(b"profileICC!!");
    data.extend(long8(1));
    entry(&mut data, 36867, 2, 20, &long8(date));
    data.extend(long8(0));
    assert_eq!(data.len() as u64, date);
    data.extend(b"2026:12:22 10:00:00\0");
    data.resize(pixels as usize, 0);
    data.extend((0..1024u32).map(|i| (i / 32 * 7 + i % 32) as u8));
    data
}

#[test]
fn bigtiff_stays_bigtiff_with_its_metadata() {
    for big_endian in [false, true] {
        for pointer in [16, 18] {
            let source = bigtiff_fixture(big_endian, pointer);
            assert_eq!(inspect(&source, &policy().limits).format, ImageFormat::Tiff);
            let output = accepted(&source, &policy());
            assert_eq!(&source[..8], &output.bytes[..8]);
            let a = Tiff::parse(&source).expect("source BigTIFF");
            let b = Tiff::parse(&output.bytes).expect("optimized BigTIFF");
            assert_eq!(
                a.decode(1 << 20).expect("source"),
                b.decode(1 << 20).expect("copy")
            );
            assert!(a.metadata_equal(&b, false));
            for bytes in [&b"profileICC!!"[..], b"xmpdata", b"2026:12:22 10:00:00"] {
                assert!(output.bytes.windows(bytes.len()).any(|w| w == bytes));
            }
            let date = output
                .bytes
                .windows(4)
                .position(|w| w == b"2026")
                .expect("EXIF date");
            let mut changed = output.bytes.clone();
            changed[date] ^= 1;
            assert_eq!(
                validate(&source, &changed, &policy()).reason,
                Some(ReasonCode::MetadataIntegrityFailed)
            );
        }
    }
}

#[test]
fn bigtiff_converts_and_refuses_unsafe_values() {
    use svelpix_core::{ExportFormat, ExportOptions, ExportOutcome, export};
    let source = bigtiff_fixture(false, 18);
    let options = ExportOptions {
        min_score: 70.0,
        ..ExportOptions::conversion(ExportFormat::Png)
    };
    match export(&source, &options, &policy(), &AtomicBool::new(false)).outcome {
        ExportOutcome::Exported(png) => assert!(png.bytes.starts_with(b"\x89PNG")),
        ExportOutcome::Skipped(s) => panic!("{s:?}"),
    }
    // A LONG8 value of an unknown tag may be a pointer.
    let mut unknown = source.clone();
    let xmp = 16 + 8 + 9 * 20;
    unknown[xmp..xmp + 2].copy_from_slice(&60000u16.to_le_bytes());
    unknown[xmp + 2..xmp + 4].copy_from_slice(&16u16.to_le_bytes());
    unknown[xmp + 4..xmp + 12].copy_from_slice(&1u64.to_le_bytes());
    skipped(&unknown, &policy(), ReasonCode::UnsupportedMetadataLayout);
    // Counts beyond 32 bits are refused before any allocation.
    let mut huge = source.clone();
    huge[xmp + 4..xmp + 12].copy_from_slice(&(u64::from(u32::MAX) + 1).to_le_bytes());
    skipped(&huge, &policy(), ReasonCode::UnsupportedMetadataLayout);
    // A strip pointing past the end of the file.
    let mut strip = source;
    let offset = 16 + 8 + 5 * 20 + 12;
    strip[offset..offset + 8].copy_from_slice(&u64::MAX.to_le_bytes());
    skipped(&strip, &policy(), ReasonCode::InvalidContainer);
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
