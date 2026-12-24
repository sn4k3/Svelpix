use std::sync::atomic::AtomicBool;

use svelpix_codecs::lossless::avif::Avif;
use svelpix_core::{
    ImageFormat, MinSavings, OptimizationPolicy, OptimizeOutcome, Profile, ReasonCode,
    inspect::inspect_for_optimization, optimize, validate,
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
