use std::sync::atomic::AtomicBool;

use jxl_codec::{
    Animation, AnimationFrame, Channels, Color, ColorEncoding, EncodeOptions, Image, Metadata,
    MetadataKind, Quality, Samples,
};
use svelpix_codecs::lossless::jxl::Jxl;
use svelpix_core::{
    ImageFormat, MinSavings, OptimizationPolicy, OptimizeOutcome, Profile, ReasonCode,
    inspect::inspect_for_optimization, optimize, validate,
};

const SIG: &[u8] = b"\0\0\0\x0cJXL \r\n\x87\n";
const EXIF: &[u8] =
    b"MM\0*\0\0\0\x08\0\x02\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\x01\x0f\0\x02\0\0\0\x04Cam\0\0\0\0\0";

fn pixels() -> Vec<u16> {
    (0u16..96)
        .flat_map(|y| {
            (0u16..96).flat_map(move |x| {
                let v = 257 * ((x + 2 * y + x * y / 16) % 256);
                [
                    v,
                    v / 2 + x,
                    v / 3 + y,
                    if x == 0 { 0 } else { x * 613 + y },
                ]
            })
        })
        .collect()
}

fn encode(
    pixels: &[u16],
    quality: Quality,
    metadata: &[Metadata],
    compress_metadata: bool,
) -> Vec<u8> {
    let image = Image::new(96, 96, Channels::Rgba, Samples::U16(pixels));
    jxl_codec::encode(
        &image,
        &EncodeOptions {
            quality,
            effort: 1,
            metadata,
            compress_metadata,
            ..Default::default()
        },
    )
    .expect("fixture")
}

fn framed(kind: &[u8; 4], bytes: &[u8]) -> Vec<u8> {
    [&((bytes.len() + 8) as u32).to_be_bytes()[..], kind, bytes].concat()
}

fn codestream(data: &[u8]) -> Vec<u8> {
    let Some(mut boxes) = data.strip_prefix(SIG) else {
        return data.to_vec();
    };
    let mut stream = Vec::new();
    while !boxes.is_empty() {
        let size = u32::from_be_bytes(boxes[..4].try_into().expect("size")) as usize;
        let (raw, tail) = boxes.split_at(if size == 0 { boxes.len() } else { size });
        match &raw[4..8] {
            b"jxlc" => stream.extend_from_slice(&raw[8..]),
            b"jxlp" => stream.extend_from_slice(&raw[12..]),
            _ => {}
        }
        boxes = tail;
    }
    assert!(stream.starts_with(b"\xff\x0a"));
    stream
}

fn container(encoder_output: &[u8], auxiliary: &[&[u8]]) -> Vec<u8> {
    let stream = codestream(encoder_output);
    let mut result = SIG.to_vec();
    result.extend(framed(b"ftyp", b"jxl \0\0\0\0jxl "));
    if let Some(level) = encoder_output
        .windows(9)
        .find(|w| w[..8] == *b"\0\0\0\x09jxll")
    {
        result.extend(level);
    }
    let (a, b) = stream.split_at(stream.len() / 2);
    result.extend(framed(b"jxlp", &[&[0, 0, 0, 0][..], a].concat()));
    for raw in auxiliary {
        result.extend_from_slice(raw);
    }
    result.extend(framed(b"jxlp", &[&[128, 0, 0, 1][..], b].concat()));
    result
}

fn policy() -> OptimizationPolicy {
    OptimizationPolicy {
        profile: Profile::MaximumCompression,
        min_savings: MinSavings {
            bytes: 0,
            percent: 0.0,
        },
        ..OptimizationPolicy::default()
    }
}

fn accept(input: &[u8], policy: &OptimizationPolicy) -> svelpix_core::Optimized {
    let outcome = optimize(input, policy, &AtomicBool::new(false)).outcome;
    let OptimizeOutcome::Optimized(output) = outcome else {
        panic!("{outcome:?}")
    };
    assert!(validate(input, &output.bytes, policy).passed);
    output
}

#[test]
fn jxl_policy_effort_reaches_libjxl() {
    let encoded = encode(&pixels(), Quality::Lossless, &[], false);
    let padding = framed(b"free", &[0; 65536]);
    let data = container(&encoded, &[&padding]);
    let source = Jxl::parse(&data).expect("JPEG XL fixture");
    let cancel = AtomicBool::new(false);
    let raster = source
        .decode(128 << 20, &cancel, true, true)
        .expect("decode");
    let mut policy = policy();
    policy.profile = Profile::Lossless;
    policy.codecs.jxl_effort = Some(5);
    let output = accept(&data, &policy);
    let expected = source
        .encode_with_effort(&raster, None, None, false, &cancel, Some(5))
        .expect("effort 5");
    let default = source
        .encode(&raster, None, None, false, &cancel)
        .expect("default effort");
    assert_ne!(expected, default);
    assert_eq!(output.bytes, expected);
}

#[test]
fn exact_lossless_samples_and_fragmented_metadata() {
    let encoded = encode(&pixels(), Quality::Lossless, &[], false);
    let cancel = AtomicBool::new(false);
    let exif = framed(b"Exif", &[&[0; 4][..], EXIF].concat());
    let xml = framed(b"xml ", b"test XMP");
    let source = container(&encoded, &[&exif, &xml]);
    let input = Jxl::parse(&source)
        .expect("source")
        .decode(128 << 20, &cancel, true, true)
        .expect("decode");
    for strip_metadata in [false, true] {
        let policy = OptimizationPolicy {
            strip_metadata,
            profile: Profile::Lossless,
            ..policy()
        };
        let output = accept(&source, &policy);
        assert!(output.selected.pixel_exact);
        assert!(output.selected.candidate.is_lossless());
        let target = Jxl::parse(&output.bytes).expect("rebuilt");
        let decoded = target
            .decode(128 << 20, &cancel, true, false)
            .expect("decode");
        assert_eq!(decoded.depth, 16);
        assert_eq!(input.samples, decoded.samples);
        assert_eq!(
            target
                .tiff_orientation(svelpix_container::exif::orientation)
                .expect("EXIF"),
            Some(6)
        );
        assert_eq!(
            output.bytes.windows(exif.len()).any(|w| w == exif),
            !strip_metadata
        );
        assert_eq!(
            output.bytes.windows(xml.len()).any(|w| w == xml),
            !strip_metadata
        );
        if strip_metadata {
            let only = svelpix_container::exif::orientation_only(6);
            let minimal = framed(b"Exif", &[&[0; 4][..], &only[6..]].concat());
            assert!(output.bytes.windows(minimal.len()).any(|w| w == minimal));
        }
    }
}

#[test]
fn jxl_stops_when_no_passing_quality_can_save_enough() {
    let data = encode(&pixels(), Quality::Distance(0.35), &[], false);
    let policy = OptimizationPolicy {
        min_savings: MinSavings {
            bytes: 0,
            percent: 99.9,
        },
        ..policy()
    };
    let result = optimize(&data, &policy, &AtomicBool::new(false));
    let OptimizeOutcome::Skipped(skip) = result.outcome else {
        panic!("{:?}", result.outcome);
    };
    assert_eq!(skip.reason, ReasonCode::InsufficientSavings);
    // The first failure ends the search: only larger outputs could follow.
    let failed = skip.evaluated.iter().filter(|c| !c.passed).count();
    assert_eq!(failed, 1, "{:?}", skip.evaluated);
}

#[test]
fn scored_mode_preserves_alpha_and_lossless_profile_skips_vardct() {
    let source = encode(&pixels(), Quality::Distance(0.35), &[], false);
    let lossless = OptimizationPolicy {
        profile: Profile::Lossless,
        ..policy()
    };
    let outcome = optimize(&source, &lossless, &AtomicBool::new(false)).outcome;
    assert!(
        matches!(outcome, OptimizeOutcome::Skipped(s) if s.reason == ReasonCode::UnsupportedOperation && s.detail.contains("scored profile"))
    );
    let out = accept(&source, &policy());
    assert!(!out.selected.candidate.is_lossless());
    assert!(out.selected.score >= policy().profile.min_ssimulacra2());
    assert!(out.evaluated.len() <= policy().profile.candidate_budget());
    let cancel = AtomicBool::new(false);
    let a = Jxl::parse(&source)
        .expect("source")
        .decode(128 << 20, &cancel, false, true)
        .expect("decode");
    let b = Jxl::parse(&out.bytes)
        .expect("output")
        .decode(128 << 20, &cancel, false, false)
        .expect("decode");
    assert!(a.alpha_equal(&b));
}

#[test]
fn unsupported_boxes_credentials_animation_hdr_and_resource_limits() {
    let samples = pixels();
    let encoded = encode(&samples, Quality::Lossless, &[], false);
    let bare = codestream(&encoded);
    for (tag, reason) in [
        (b"jbrd", ReasonCode::UnsupportedOperation),
        (b"zzzz", ReasonCode::UnknownAuxiliaryData),
        (b"jumb", ReasonCode::ContentCredentials),
    ] {
        let boxed = container(&encoded, &[&framed(tag, b"fixture")]);
        assert_eq!(
            inspect_for_optimization(&boxed, &policy())
                .capability
                .reason,
            Some(reason)
        );
    }
    let signed = container(&encoded, &[&framed(b"jumb", b"fixture")]);
    let unsigned = OptimizationPolicy {
        unsigned_copies: true,
        ..policy()
    };
    let out = accept(&signed, &unsigned);
    assert!(!Jxl::parse(&out.bytes).expect("unsigned copy").credentials);
    assert!(
        out.validation
            .checks
            .iter()
            .any(|check| check.id == "content_credentials_omitted")
    );

    let image = Image::new(96, 96, Channels::Rgba, Samples::U16(&samples));
    let frame = AnimationFrame {
        image,
        duration: 1,
        name: "",
    };
    let animation = jxl_codec::encode_animation(
        &[frame, frame],
        &Animation {
            tps_numerator: 1,
            tps_denominator: 1,
            loops: 0,
        },
        &EncodeOptions::default(),
    )
    .expect("animation");
    assert_eq!(
        inspect_for_optimization(&animation, &policy())
            .capability
            .reason,
        Some(ReasonCode::UnsupportedOperation)
    );
    let mut hdr = image;
    hdr.color = Color::Encoding(ColorEncoding::rec2100_pq());
    let hdr = jxl_codec::encode(&hdr, &EncodeOptions::default()).expect("HDR fixture");
    assert_eq!(
        inspect_for_optimization(&hdr, &policy()).capability.reason,
        Some(ReasonCode::UnsupportedHdrVariant)
    );

    let mut limited = policy();
    limited.limits.max_pixels = 64;
    assert_eq!(
        inspect_for_optimization(&bare, &limited).capability.reason,
        Some(ReasonCode::ResourceLimit)
    );
    limited.formats.set(ImageFormat::Jxl, false);
    assert_eq!(
        inspect_for_optimization(&bare, &limited).capability.reason,
        Some(ReasonCode::FormatDisabled)
    );
    let mut trailing = bare.clone();
    trailing.extend_from_slice(b"unknown trailer");
    let outcome = optimize(&trailing, &policy(), &AtomicBool::new(false)).outcome;
    assert!(
        matches!(outcome, OptimizeOutcome::Skipped(s) if s.reason == ReasonCode::UnknownAuxiliaryData)
    );
    let truncated = &bare[..bare.len() / 2];
    let outcome = optimize(truncated, &policy(), &AtomicBool::new(false)).outcome;
    assert!(
        matches!(outcome, OptimizeOutcome::Skipped(s) if matches!(s.reason, ReasonCode::DecodeFailed | ReasonCode::InvalidContainer))
    );
}

#[test]
fn bare_codestream_keeps_its_format_and_sdr_icc_survives_stripping() {
    let samples: Vec<_> = pixels().iter().map(|&v| (v >> 8) as u8).collect();
    let mut image = Image::new(96, 96, Channels::Rgba, Samples::U8(&samples));
    let options = EncodeOptions {
        quality: Quality::Lossless,
        effort: 1,
        ..Default::default()
    };
    let bare = jxl_codec::encode(&image, &options).expect("bare fixture");
    assert!(bare.starts_with(b"\xff\x0a"));
    let out = accept(&bare, &policy());
    assert!(out.bytes.starts_with(b"\xff\x0a"));

    image.color = Color::Encoding(ColorEncoding::display_p3());
    let p3 = jxl_codec::encode(&image, &options).expect("P3 fixture");
    let cancel = AtomicBool::new(false);
    let source = Jxl::parse(&p3).expect("P3 source");
    let raster = source
        .decode(128 << 20, &cancel, true, true)
        .expect("P3 decode");
    image.color = Color::Icc(&raster.rendered_icc);
    let metadata = [Metadata {
        kind: MetadataKind::Exif,
        data: EXIF.to_vec(),
    }];
    let tagged = jxl_codec::encode(
        &image,
        &EncodeOptions {
            metadata: &metadata,
            ..options
        },
    )
    .expect("ICC fixture");
    let policy = OptimizationPolicy {
        strip_metadata: true,
        ..policy()
    };
    let out = accept(&tagged, &policy);
    let icc = |data: &[u8]| {
        Jxl::parse(data)
            .expect("ICC container")
            .decode(128 << 20, &cancel, true, false)
            .expect("ICC decode")
            .original_icc
            .expect("embedded ICC")
    };
    assert_eq!(icc(&tagged), icc(&out.bytes));
}

#[test]
fn compressed_exif_and_xmp_are_preserved_or_stripped() {
    let metadata = [
        Metadata {
            kind: MetadataKind::Exif,
            data: EXIF.to_vec(),
        },
        Metadata {
            kind: MetadataKind::Xmp,
            data: b"test XMP".repeat(32),
        },
    ];
    let source = encode(&pixels(), Quality::Lossless, &metadata, true);
    for strip_metadata in [false, true] {
        let policy = OptimizationPolicy {
            strip_metadata,
            ..policy()
        };
        let output = accept(&source, &policy);
        let rebuilt = Jxl::parse(&output.bytes).expect("rebuilt");
        assert_eq!(
            rebuilt
                .tiff_orientation(svelpix_container::exif::orientation)
                .expect("EXIF"),
            Some(6)
        );
        assert_eq!(
            output.bytes.windows(4).any(|w| w == b"brob"),
            !strip_metadata
        );
    }
}
