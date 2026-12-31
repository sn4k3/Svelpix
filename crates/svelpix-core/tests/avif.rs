use std::sync::atomic::AtomicBool;

use svelpix_codecs::lossless::{Metadata, avif::Avif, png::Png, webp::Webp};
use svelpix_codecs::{Samples, resize::from8, resize::to8};
use svelpix_core::{
    ExportFormat, ExportOptions, ExportOutcome, Exported, ImageFormat, MinSavings,
    OptimizationPolicy, OptimizeOutcome, Optimized, Profile, ReasonCode, ResizeRules, Skipped,
    export, inspect::inspect_for_optimization, optimize, validate,
};

fn fixture(orientation: u16, model: ravif::ColorModel, depth: ravif::BitDepth) -> Vec<u8> {
    let (w, h) = (64, 64);
    let pixels: Vec<_> = (0..w * h)
        .map(|i| {
            let v = ((i / w * 3 + i % w * 2) % 256) as u8;
            ravif::RGB8::new(v, v.saturating_add(12), v.saturating_sub(16))
        })
        .collect();
    let mut exif = *b"MM\0*\0\0\0\x08\0\x02\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\x01\x0f\0\x02\0\0\0\x04Cam\0\0\0\0\0";
    exif[19] = orientation as u8;
    ravif::Encoder::new()
        .with_quality(100.0)
        .with_internal_color_model(model)
        .with_speed(10)
        .with_num_threads(Some(1))
        .with_bit_depth(depth)
        .with_exif(exif.to_vec())
        .encode_rgb(ravif::Img::new(&pixels, w, h))
        .expect("encode AVIF")
        .avif_file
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

#[test]
fn avif_policy_speed_reaches_rav1e() {
    let data = fixture(1, ravif::ColorModel::YCbCr, ravif::BitDepth::Eight);
    let source = Avif::parse(&data).expect("AVIF fixture");
    let raster = source.decode().expect("decode");
    let mut policy = policy();
    // Its search starts at the highest quality.
    policy.profile = Profile::MaximumQuality;
    policy.codecs.avif_speed = 10;
    let result = optimize(&data, &policy, &AtomicBool::new(false));
    let evaluated = match result.outcome {
        OptimizeOutcome::Optimized(output) => output.evaluated,
        OptimizeOutcome::Skipped(skip) => skip.evaluated,
    };
    let best_quality = source
        .encode_with_speed(&raster, 1, None, 10)
        .expect("speed 10");
    let default = source.encode(&raster, 1, None).expect("default speed");
    assert_ne!(best_quality.len(), default.len());
    assert_eq!(evaluated[0].bytes, best_quality.len() as u64);
}

#[test]
fn avif_stops_when_no_passing_quality_can_save_enough() {
    let data = fixture(1, ravif::ColorModel::YCbCr, ravif::BitDepth::Eight);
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
fn avif_scores_and_rebuilds_metadata() {
    for (orientation, depth, bits) in [
        (6, ravif::BitDepth::Eight, 8),
        (1, ravif::BitDepth::Ten, 10),
    ] {
        let data = fixture(orientation, ravif::ColorModel::YCbCr, depth);
        let source = Avif::parse(&data).expect("fixture AVIF");
        assert_eq!(source.dimensions, (64, 64));
        for strip_metadata in [false, true] {
            let policy = OptimizationPolicy {
                strip_metadata,
                ..policy()
            };
            let result = optimize(&data, &policy, &AtomicBool::new(false));
            let OptimizeOutcome::Optimized(output) = result.outcome else {
                panic!("{:?}", result.outcome);
            };
            assert!(!output.selected.candidate.is_lossless());
            assert!(output.selected.score >= policy.profile.min_ssimulacra2());
            assert!(output.evaluated.len() <= policy.profile.candidate_budget());
            assert!(validate(&data, &output.bytes, &policy).passed);
            let candidate = Avif::parse(&output.bytes).expect("rebuilt iloc");
            let independent =
                av1oxide::avif::parse_info(&output.bytes).expect("independent iloc parse");
            assert_eq!(independent.bit_depth.bits(), bits);
            assert_eq!(
                candidate.exif_tiff().is_some(),
                !strip_metadata || orientation == 6
            );
            assert_eq!(
                output.bytes.windows(4).any(|w| w == b"Cam\0"),
                !strip_metadata
            );
            if strip_metadata && orientation == 6 {
                let minimal = svelpix_container::exif::orientation_only(6);
                assert!(
                    output
                        .bytes
                        .windows(minimal.len() - 6)
                        .any(|w| w == &minimal[6..])
                );
            }
            if !strip_metadata {
                assert!(source.metadata_equal(&candidate, None));
            }
        }
    }
}

// Build an idat container around an encoder-generated AV1 sample. This
// exercises relative offsets independently of ravif's mdat layout.
fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    [&((8 + body.len()) as u32).to_be_bytes()[..], kind, body].concat()
}

fn find_box<'a>(mut data: &'a [u8], kind: &[u8; 4]) -> &'a [u8] {
    while !data.is_empty() {
        let size = u32::from_be_bytes(data[..4].try_into().expect("size")) as usize;
        let (raw, next) = data.split_at(size);
        if &raw[4..8] == kind {
            return raw;
        }
        data = next;
    }
    panic!("fixture box {kind:?}");
}

#[test]
fn avif_idat_xmp_is_preserved_and_stripped() {
    let source = fixture(6, ravif::ColorModel::YCbCr, ravif::BitDepth::Eight);
    let meta = &find_box(&source, b"meta")[12..];
    let iloc = find_box(meta, b"iloc");
    // ravif writes the primary item's single 32-bit file extent last.
    let extent = iloc.last_chunk::<8>().expect("extent");
    let offset = u32::from_be_bytes(extent[..4].try_into().expect("offset")) as usize;
    let length = u32::from_be_bytes(extent[4..].try_into().expect("length")) as usize;
    let sample = &source[offset..offset + length];
    let xmp = b"<rdf:RDF>fixture XMP</rdf:RDF>";
    let mut loc = b"\x01\0\0\0\x44\0\0\x02".to_vec();
    for (id, offset, length) in [(1u16, 0, sample.len()), (2, sample.len(), xmp.len())] {
        loc.extend(id.to_be_bytes());
        loc.extend(b"\0\x01\0\0\0\x01");
        loc.extend((offset as u32).to_be_bytes());
        loc.extend((length as u32).to_be_bytes());
    }
    let mut info = b"\0\0\0\0\0\x02".to_vec();
    info.extend(boxed(b"infe", b"\x02\0\0\0\0\x01\0\0av01\0"));
    info.extend(boxed(
        b"infe",
        b"\x02\0\0\0\0\x02\0\0mime\0application/rdf+xml\0\0",
    ));
    let mut rebuilt = vec![0; 4];
    rebuilt.extend(find_box(meta, b"hdlr"));
    rebuilt.extend(boxed(b"pitm", b"\0\0\0\0\0\x01"));
    rebuilt.extend(boxed(b"iinf", &info));
    rebuilt.extend(boxed(b"iloc", &loc));
    rebuilt.extend(find_box(meta, b"iprp"));
    rebuilt.extend(boxed(
        b"iref",
        &[&[0; 4][..], &boxed(b"cdsc", b"\0\x02\0\x01\0\x01")].concat(),
    ));
    rebuilt.extend(boxed(b"idat", &[sample, xmp].concat()));
    let data = [find_box(&source, b"ftyp"), &boxed(b"meta", &rebuilt)].concat();
    assert_eq!(
        av1oxide::avif::parse_info(&data)
            .expect("fixture")
            .xmp
            .as_deref(),
        Some(xmp.as_slice())
    );

    for strip_metadata in [false, true] {
        let policy = OptimizationPolicy {
            strip_metadata,
            ..policy()
        };
        let outcome = optimize(&data, &policy, &AtomicBool::new(false)).outcome;
        let OptimizeOutcome::Optimized(output) = outcome else {
            panic!("{outcome:?}");
        };
        let independent =
            av1oxide::avif::parse_info(&output.bytes).expect("rebuilt relative offsets");
        assert_eq!(
            independent.xmp.as_deref(),
            (!strip_metadata).then_some(xmp.as_slice())
        );
        assert!(validate(&data, &output.bytes, &policy).passed);
    }
}

#[test]
fn avif_refuses_unsupported_items_hdr_and_corruption() {
    let source = fixture(6, ravif::ColorModel::YCbCr, ravif::BitDepth::Eight);
    let find = |tag: &[u8]| {
        source
            .windows(tag.len())
            .position(|w| w == tag)
            .expect("fixture tag")
    };
    let mut policy = policy();
    for (offset, replacement, expected) in [
        (8, b"avis", ReasonCode::UnsupportedOperation),
        (find(b"av01"), b"grid", ReasonCode::UnsupportedOperation),
        (find(b"av01"), b"tmap", ReasonCode::UnsupportedHdrVariant),
        (find(b"pixi"), b"zzzz", ReasonCode::UnknownAuxiliaryData),
    ] {
        let mut malformed = source.clone();
        malformed[offset..offset + 4].copy_from_slice(replacement);
        assert_eq!(
            inspect_for_optimization(&malformed, &policy)
                .capability
                .reason,
            Some(expected)
        );
    }
    let mut hdr = fixture(6, ravif::ColorModel::RGB, ravif::BitDepth::Eight);
    let offset = hdr.windows(4).position(|w| w == b"nclx").expect("nclx");
    hdr[offset + 6..offset + 8].copy_from_slice(&16u16.to_be_bytes());
    assert_eq!(
        inspect_for_optimization(&hdr, &policy).capability.reason,
        Some(ReasonCode::UnsupportedHdrVariant)
    );
    let truncated = &source[..source.len() - 1];
    assert_eq!(
        inspect_for_optimization(truncated, &policy)
            .capability
            .reason,
        Some(ReasonCode::InvalidContainer)
    );
    for len in 0..source.len() {
        assert!(
            !inspect_for_optimization(&source[..len], &policy)
                .capability
                .optimize_same_format
        );
    }
    let mut limited = policy;
    limited.limits.max_pixels = 64;
    assert_eq!(
        inspect_for_optimization(&source, &limited)
            .capability
            .reason,
        Some(ReasonCode::ResourceLimit)
    );
    limited = policy;
    limited.limits.memory_budget_bytes = 16 << 20;
    assert_eq!(
        inspect_for_optimization(&source, &limited)
            .capability
            .reason,
        Some(ReasonCode::ResourceLimit)
    );
    policy.profile = Profile::Lossless;
    assert_eq!(
        inspect_for_optimization(&source, &policy).capability.reason,
        Some(ReasonCode::UnsupportedOperation)
    );
    policy.formats.set(ImageFormat::Avif, false);
    assert_eq!(
        inspect_for_optimization(&source, &policy).capability.reason,
        Some(ReasonCode::FormatDisabled)
    );
}

/// A smooth picture whose alpha follows `alpha(x, y)`; `channels` is 2 for
/// grayscale with alpha and 4 for colour.
fn see_through(
    width: u32,
    height: u32,
    channels: usize,
    alpha: impl Fn(u32, u32) -> u8,
) -> Samples {
    let data = (0..width * height)
        .flat_map(|i| {
            let (x, y) = (i % width, i / width);
            let v = ((x * 2 + y) % 200 + 20) as u8;
            let colour = [v, v / 2 + 60, 230 - v];
            let mut pixel: Vec<u16> = colour[..channels - 1].iter().copied().map(from8).collect();
            pixel.push(from8(alpha(x, y)));
            pixel
        })
        .collect();
    Samples {
        width,
        height,
        channels,
        alpha: true,
        data,
    }
}

fn png(samples: &Samples, depth: u32, metadata: &Metadata) -> Vec<u8> {
    svelpix_codecs::lossless::png::encode(samples, depth, 0, metadata, None).expect("PNG fixture")
}

fn convert(data: &[u8], options: &ExportOptions) -> Result<Exported, Skipped> {
    let policy = OptimizationPolicy::default();
    match export(data, options, &policy, &AtomicBool::new(false)).outcome {
        ExportOutcome::Exported(e) => Ok(e),
        ExportOutcome::Skipped(s) => Err(s),
    }
}

fn to(format: ExportFormat) -> ExportOptions {
    ExportOptions {
        min_score: 70.0,
        ..ExportOptions::conversion(format)
    }
}

fn to_avif(data: &[u8]) -> Exported {
    convert(data, &to(ExportFormat::Avif)).unwrap_or_else(|s| panic!("{s:?}"))
}

/// The alpha of a PNG or WebP copy, as 8-bit values.
fn alpha_of(data: &[u8]) -> Vec<u8> {
    let samples = match svelpix_core::sniff_format(data) {
        ImageFormat::Png => {
            Png::parse(data)
                .expect("PNG")
                .samples(64 << 20)
                .expect("decode")
                .0
        }
        ImageFormat::Webp => Webp::parse(data).expect("WebP").samples().expect("decode"),
        other => panic!("{other:?}"),
    };
    assert!(samples.alpha);
    samples.alpha().map(to8).collect()
}

fn has_check(exported: &Exported, id: &str) -> bool {
    exported.validation.checks.iter().any(|c| c.id == id)
}

/// Noise, a gradient, hard edges and a soft edge.
fn alphas() -> [fn(u32, u32) -> u8; 4] {
    [
        |x, y| (x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503)).rotate_left(13) as u8,
        |x, y| (x * 3 + y) as u8,
        |x, y| if (x / 7 + y / 5) % 2 == 0 { 0 } else { 255 },
        |x, y| (x * x + y * y).saturating_sub(300).min(255) as u8,
    ]
}

#[test]
fn converting_to_avif_keeps_every_alpha_value() {
    for (index, alpha) in alphas().into_iter().enumerate() {
        for (width, height, channels) in [(64, 48, 4), (67, 41, 2)] {
            let source = see_through(width, height, channels, alpha);
            let expected: Vec<u8> = source.alpha().map(to8).collect();
            let original = png(&source, 8, &Metadata::default());
            let copy = to_avif(&original);
            assert!(copy.validation.all_required_passed());
            assert!(has_check(&copy, "transparency_exact"));

            let avif = Avif::parse(&copy.bytes).expect("parse");
            assert!(avif.has_alpha(), "pattern {index}, {channels} channels");
            let raster = avif.decode().expect("decode");
            let plane = raster.alpha().expect("alpha plane");
            assert_eq!(plane.depth, 10);
            assert_eq!(plane.samples.len(), expected.len());
            let back: Vec<u8> = plane.to16().map(to8).collect();
            assert_eq!(back, expected, "pattern {index}, {channels} channels");

            // And the same values come back out of the AVIF.
            for format in [ExportFormat::Png, ExportFormat::Webp] {
                let again = convert(&copy.bytes, &to(format));
                let again = again.unwrap_or_else(|s| panic!("{format:?}: {s:?}"));
                assert_eq!(alpha_of(&again.bytes), expected, "{format:?}");
            }
        }
    }
}

#[test]
fn small_and_odd_transparent_images_convert() {
    // The quality metric needs 8 pixels a side; smaller planes are covered
    // by the codec tests.
    for (width, height) in [(8, 8), (9, 17), (33, 11)] {
        let source = see_through(width, height, 4, |x, y| (x * 40 + y * 9 + 1) as u8);
        let original = png(&source, 8, &Metadata::default());
        let copy = to_avif(&original);
        let raster = Avif::parse(&copy.bytes)
            .expect("parse")
            .decode()
            .expect("decode");
        let back: Vec<u8> = raster.alpha().expect("alpha").to16().map(to8).collect();
        assert_eq!(back, source.alpha().map(to8).collect::<Vec<_>>());
    }
}

/// Review 8: a quarter turn swaps the sides of the alpha plane too.
#[test]
fn rotated_transparent_images_convert() {
    let source = see_through(24, 16, 4, |x, y| (x * 10 + y) as u8);
    for orientation in 5..=8u8 {
        // One Orientation tag.
        let exif = [
            b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".as_slice(),
            &[orientation, 0, 0, 0, 0, 0, 0, 0],
        ]
        .concat();
        let metadata = Metadata {
            exif: Some(exif),
            ..Default::default()
        };
        let original = png(&source, 8, &metadata);
        let copy = to_avif(&original);
        assert_eq!((copy.width, copy.height), (16, 24), "{orientation}");
        let webp = convert(&original, &to(ExportFormat::Webp)).expect("WebP");
        let raster = Avif::parse(&copy.bytes)
            .expect("parse")
            .decode()
            .expect("decode");
        let plane = raster.alpha().expect("alpha");
        let back: Vec<u8> = plane.to16().map(to8).collect();
        assert_eq!(back, alpha_of(&webp.bytes), "{orientation}");
    }
}

#[test]
fn opaque_alpha_writes_no_alpha_item() {
    let source = see_through(64, 48, 4, |_, _| 255);
    let copy = to_avif(&png(&source, 8, &Metadata::default()));
    let avif = Avif::parse(&copy.bytes).expect("parse");
    assert!(!avif.has_alpha());
    assert!(!has_check(&copy, "transparency_exact"));
}

#[test]
fn sixteen_bit_alpha_must_reduce_exactly_to_eight_bits() {
    let mut source = see_through(64, 48, 4, |x, _| (x * 4) as u8);
    // Stored at 16 bits, every value is still an 8-bit one.
    to_avif(&png(&source, 16, &Metadata::default()));
    source.data[3] += 1;
    let skipped = convert(
        &png(&source, 16, &Metadata::default()),
        &to(ExportFormat::Avif),
    )
    .expect_err("alpha that needs 16 bits");
    assert_eq!(skipped.reason, ReasonCode::ConversionAlphaUnsupported);
}

#[test]
fn transparency_is_resized_and_composited_like_other_formats() {
    let source = see_through(96, 64, 4, |x, _| if x < 48 { 0 } else { 200 });
    let original = png(&source, 8, &Metadata::default());
    let half = ExportOptions {
        rules: ResizeRules {
            long_edge: 48,
            ..Default::default()
        },
        ..to(ExportFormat::Avif)
    };
    let small = convert(&original, &half).expect("resized copy");
    assert_eq!((small.width, small.height), (48, 32));
    assert!(Avif::parse(&small.bytes).expect("parse").has_alpha());

    let copy = to_avif(&original);
    let skipped = convert(&copy.bytes, &to(ExportFormat::Jpeg)).expect_err("no background");
    assert_eq!(skipped.reason, ReasonCode::ConversionAlphaUnsupported);
    let flat = ExportOptions {
        background: Some([255; 3]),
        ..to(ExportFormat::Jpeg)
    };
    let jpeg = convert(&copy.bytes, &flat).expect("composited");
    let pixels = svelpix_codecs::decode_jpeg(&jpeg.bytes)
        .expect("JPEG")
        .pixels;
    assert!(pixels[..3].iter().all(|&v| v > 245), "{:?}", &pixels[..3]);

    // Its own format cannot resize the alpha plane.
    let resize = ExportOptions {
        rules: half.rules,
        ..ExportOptions::with_rules(half.rules, 70.0)
    };
    let skipped = convert(&copy.bytes, &resize).expect_err("own-format resize");
    assert_eq!(skipped.reason, ReasonCode::UnsupportedOperation);
    assert!(skipped.detail.contains("transparency"), "{skipped:?}");
}

#[test]
fn auto_offers_avif_for_transparency() {
    assert!(ExportFormat::Avif.supports_alpha());
    let source = see_through(96, 64, 4, |x, y| (x * 2 + y) as u8);
    let original = png(&source, 8, &Metadata::default());
    let copy = convert(&original, &to(ExportFormat::Auto)).expect("auto");
    let detail = copy
        .validation
        .checks
        .iter()
        .find(|c| c.id == "auto_format")
        .and_then(|c| c.detail.clone())
        .expect("auto check");
    assert!(detail.contains("avif "), "{detail}");
    assert!(!detail.contains("avif skipped"), "{detail}");
    assert!(matches!(
        copy.format,
        Some(ExportFormat::Avif | ExportFormat::Webp | ExportFormat::Png | ExportFormat::Jxl)
    ));
}

#[test]
fn a_memory_budget_stops_a_transparent_conversion() {
    let source = see_through(256, 256, 4, |x, _| x as u8);
    let original = png(&source, 8, &Metadata::default());
    let mut policy = OptimizationPolicy::default();
    policy.limits.memory_budget_bytes = 4 << 20;
    let outcome = export(
        &original,
        &to(ExportFormat::Avif),
        &policy,
        &AtomicBool::new(false),
    )
    .outcome;
    let ExportOutcome::Skipped(skipped) = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(skipped.reason, ReasonCode::ResourceLimit);
}

fn optimized(data: &[u8], policy: &OptimizationPolicy) -> Optimized {
    match optimize(data, policy, &AtomicBool::new(false)).outcome {
        OptimizeOutcome::Optimized(output) => output,
        OptimizeOutcome::Skipped(skip) => panic!("{skip:?}"),
    }
}

/// An AVIF with alpha from a writer other than Svelpix's.
fn ravif_fixture() -> Vec<u8> {
    let (w, h) = (96, 64);
    let pixels: Vec<_> = (0..w * h)
        .map(|i| {
            let (x, y) = (i % w, i / w);
            let v = ((x * 2 + y * 3) % 220) as u8;
            ravif::RGBA8::new(v, v.saturating_add(20), 200 - v / 2, (x * 3 + y) as u8)
        })
        .collect();
    ravif::Encoder::new()
        .with_quality(100.0)
        .with_alpha_quality(80.0)
        .with_speed(10)
        .with_num_threads(Some(1))
        .with_bit_depth(ravif::BitDepth::Ten)
        .with_alpha_color_mode(ravif::AlphaColorMode::UnassociatedDirty)
        .encode_rgba(ravif::Img::new(&pixels, w, h))
        .expect("encode AVIF")
        .avif_file
}

#[test]
fn optimizing_keeps_the_alpha_bytes() {
    let data = ravif_fixture();
    let source = Avif::parse(&data).expect("ravif output");
    assert!(source.has_alpha());
    let output = optimized(&data, &policy());
    let candidate = Avif::parse(&output.bytes).expect("rebuilt");
    assert_eq!(candidate.alpha_data(), source.alpha_data());
    assert_eq!(
        candidate.decode().expect("decode").alpha(),
        source.decode().expect("decode").alpha()
    );
    assert!(validate(&data, &output.bytes, &policy()).passed);
    assert!(
        output
            .validation
            .checks
            .iter()
            .any(|c| c.id == "transparency_exact")
    );

    // A changed alpha byte never passes validation.
    let alpha = candidate.alpha_data().expect("alpha");
    let at = alpha.as_ptr() as usize - output.bytes.as_ptr() as usize + alpha.len() - 1;
    let mut damaged = output.bytes.clone();
    damaged[at] ^= 1;
    assert!(!validate(&data, &damaged, &policy()).passed);
}

#[test]
fn optimizing_own_copies_with_metadata_keeps_the_alpha() {
    let metadata = Metadata {
        exif: Some(b"II*\0\x08\0\0\0\0\0\0\0\0\0".to_vec()),
        xmp: Some(b"<x:xmpmeta xmlns:x='adobe:ns:meta/'/>".to_vec()),
        ..Metadata::default()
    };
    for channels in [4, 2] {
        let source = see_through(96, 64, channels, |x, y| (x * 2 + y * 2) as u8);
        // A high target leaves the optimizer something to take away.
        let options = ExportOptions {
            min_score: 95.0,
            ..to(ExportFormat::Avif)
        };
        let original = convert(&png(&source, 8, &metadata), &options)
            .expect("convert")
            .bytes;
        let alpha = Avif::parse(&original)
            .expect("parse")
            .alpha_data()
            .map(<[u8]>::to_vec);
        assert!(alpha.is_some());
        for strip_metadata in [false, true] {
            let policy = OptimizationPolicy {
                strip_metadata,
                ..policy()
            };
            let output = optimized(&original, &policy);
            let candidate = Avif::parse(&output.bytes).expect("rebuilt");
            assert_eq!(candidate.alpha_data(), alpha.as_deref(), "{channels}");
            assert_eq!(candidate.xmp().is_some(), !strip_metadata);
            assert!(validate(&original, &output.bytes, &policy).passed);
        }
    }
}

#[test]
fn transparent_avif_needs_a_scored_profile() {
    let data = ravif_fixture();
    let policy = OptimizationPolicy {
        profile: Profile::Lossless,
        ..policy()
    };
    assert_eq!(
        inspect_for_optimization(&data, &policy).capability.reason,
        Some(ReasonCode::UnsupportedOperation)
    );
}
