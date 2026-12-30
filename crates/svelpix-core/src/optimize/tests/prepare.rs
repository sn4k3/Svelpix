//! Opt-in metadata removal and SDR output. Synthetic files only.
use super::*;
use svelpix_container::gainmap::fixture;
use svelpix_container::jpeg::SegmentKind;
use svelpix_container::motion::fixture as motion_fixture;

fn app(marker: u8, payload: &[u8]) -> Vec<u8> {
    let n = u16::try_from(payload.len() + 2).expect("segment length");
    [&[255, marker][..], &n.to_be_bytes(), payload].concat()
}

/// EXIF (orientation 6) followed by XMP, IPTC, a comment and an ICC profile.
fn tagged_photo() -> Vec<u8> {
    let base = source_jpeg(100);
    let exif_end = JpegInventory::parse(&base).expect("JPEG").segments[0]
        .range
        .end;
    let icc = with_icc(&base[..2], &svelpix_codecs::color::test_profiles::srgb());
    [
        &base[..exif_end],
        &app(
            0xE1,
            b"http://ns.adobe.com/xap/1.0/\0<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"/>",
        ),
        &app(0xED, b"Photoshop 3.0\08BIM\x04\x04\0\0\0\0\0\0"),
        &app(0xFE, b"GPS 38.7N 9.1W"),
        &icc[2..],
        &base[exif_end..],
    ]
    .concat()
}

fn policy(strip: bool, discard: bool) -> OptimizationPolicy {
    OptimizationPolicy {
        strip_metadata: strip,
        discard_hdr: discard,
        ..Default::default()
    }
}

fn kinds(data: &[u8]) -> Vec<SegmentKind> {
    let inv = JpegInventory::parse(data).expect("JPEG");
    inv.segments
        .iter()
        .filter(|s| s.kind.is_metadata())
        .map(|s| s.kind)
        .collect()
}

fn run_with(data: &[u8], p: &OptimizationPolicy) -> OptimizeOutcome {
    optimize(data, p, &AtomicBool::new(false)).outcome
}

#[test]
fn removing_metadata_keeps_only_colour_and_orientation() {
    let src = tagged_photo();
    let out = optimized(run_with(&src, &policy(true, false)));
    let inv = JpegInventory::parse(&out.bytes).expect("JPEG");
    let found = kinds(&out.bytes);
    assert!(
        found.iter().all(|k| matches!(
            k,
            SegmentKind::Exif | SegmentKind::Jfif | SegmentKind::Icc { .. } | SegmentKind::Comment
        )),
        "{found:?}"
    );
    let comments: Vec<_> = inv
        .segments
        .iter()
        .filter(|s| s.kind == SegmentKind::Comment)
        .map(|s| &out.bytes[s.payload.clone()])
        .collect();
    assert_eq!(comments.len(), 1, "only the optimization marker");
    assert!(!out.bytes.windows(3).any(|w| w == b"GPS"));
    let exif = inv
        .segments
        .iter()
        .find(|s| s.kind == SegmentKind::Exif)
        .expect("orientation kept");
    assert_eq!(
        svelpix_container::exif::orientation(&out.bytes[exif.payload.start + 6..exif.payload.end]),
        Some(6)
    );
    assert_eq!(
        inv.icc_profile(&out.bytes),
        JpegInventory::parse(&src).expect("JPEG").icc_profile(&src)
    );
    assert!(out.original_bytes == src.len() as u64);
    let ids: Vec<_> = out.validation.checks.iter().map(|c| c.id).collect();
    assert!(ids.contains(&"metadata_removed") && ids.contains(&"retained_metadata_byte_exact"));

    // Off by default: everything stays byte for byte.
    let kept = optimized(run_default(&src));
    let end = JpegInventory::parse(&src)
        .expect("JPEG")
        .metadata_prefix_end();
    assert_eq!(src[..end], kept.bytes[..end]);
}

/// Phones with Qualcomm chips write their camera debug data as APP4 chunks.
#[test]
fn qualcomm_debug_data_is_removed_by_default_and_kept_on_request() {
    let base = source_jpeg(100);
    let exif_end = JpegInventory::parse(&base).expect("JPEG").segments[0]
        .range
        .end;
    // Two chunks: a full one and the rest; the record starts with its
    // little-endian length, counting the identifier once.
    const ID: &[u8] = b"QTI Debug Metadata\0";
    let body = 70_000;
    let mut record = ((ID.len() + 4 + body) as u32).to_le_bytes().to_vec();
    record.extend((0..body).map(|i| (i % 251) as u8));
    let debug: Vec<u8> = record
        .chunks(65_533 - ID.len())
        .flat_map(|part| app(0xE4, &[ID, part].concat()))
        .collect();
    let src = [&base[..exif_end], &debug, &base[exif_end..]].concat();
    assert_eq!(
        inspect(&src, &Default::default()).capability.reason,
        None,
        "recognized, so the photo can be optimized"
    );

    // Removed by default; the EXIF segment stays byte for byte.
    let lean = optimized(run_default(&src));
    assert_eq!(kinds(&lean.bytes)[0], SegmentKind::Exif);
    assert_eq!(base[..exif_end], lean.bytes[..exif_end], "EXIF untouched");
    assert!(!kinds(&lean.bytes).contains(&SegmentKind::VendorDebug));
    assert!(!lean.bytes.windows(9).any(|w| w == b"QTI Debug"));
    let ids: Vec<_> = lean.validation.checks.iter().map(|c| c.id).collect();
    assert!(ids.contains(&"debug_data_removed") && !ids.contains(&"metadata_removed"));
    // Independent validation expects that removal, unless it was opted out.
    let validate = crate::validate::validate;
    assert!(validate(&src, &lean.bytes, &Default::default()).passed);

    // Opting out keeps it byte for byte.
    let keep = OptimizationPolicy {
        keep_debug_data: true,
        ..Default::default()
    };
    let kept = optimized(run_with(&src, &keep));
    let end = JpegInventory::parse(&src)
        .expect("JPEG")
        .metadata_prefix_end();
    assert_eq!(src[..end], kept.bytes[..end], "kept byte for byte");
    assert!(validate(&src, &kept.bytes, &keep).passed);
    assert_eq!(
        validate(&src, &lean.bytes, &keep).reason,
        Some(ReasonCode::MetadataIntegrityFailed)
    );

    // Removing metadata removes it even when keeping is asked for.
    let stripped = optimized(run_with(
        &src,
        &OptimizationPolicy {
            strip_metadata: true,
            ..keep
        },
    ));
    assert!(!kinds(&stripped.bytes).contains(&SegmentKind::VendorDebug));
    assert!(!stripped.bytes.windows(9).any(|w| w == b"QTI Debug"));

    // Without debug data the default changes nothing.
    let plain = optimized(run_default(&tagged_photo()));
    let ids: Vec<_> = plain.validation.checks.iter().map(|c| c.id).collect();
    assert!(ids.contains(&"metadata_prefix_byte_exact") && !ids.contains(&"debug_data_removed"));

    // A record whose declared length does not add up is still unknown
    // data, and the photo is still skipped.
    let mut other = src.clone();
    other[exif_end + 4 + ID.len()] ^= 1;
    assert_eq!(
        inspect(&other, &Default::default()).capability.reason,
        Some(ReasonCode::UnknownAuxiliaryData)
    );
}

/// Another optimizer's signature comment is a skip by default, even ahead
/// of structural problems it may have left behind.
#[test]
fn photos_optimized_by_other_tools_are_skipped_unless_included() {
    let base = source_jpeg(100);
    let exif_end = JpegInventory::parse(&base).expect("JPEG").segments[0]
        .range
        .end;
    let marked = [
        &base[..exif_end],
        &app(0xFE, b"Optimized by JPEGmini 3.18.32.25"),
        &base[exif_end..],
    ]
    .concat();
    let found = inspect(&marked, &Default::default()).capability;
    assert_eq!(found.reason, Some(ReasonCode::OptimizedByOtherTool));
    assert_eq!(
        found.detail.as_deref(),
        Some("already optimized by JPEGmini")
    );
    let include = OptimizationPolicy {
        include_externally_optimized: true,
        ..Default::default()
    };
    assert_eq!(
        inspect_for_optimization(&marked, &include)
            .capability
            .reason,
        None
    );
    // Same skip when the other tool also left unknown data behind.
    let mut damaged = marked.clone();
    damaged.extend_from_slice(b"tail");
    assert_eq!(
        inspect(&damaged, &Default::default()).capability.reason,
        Some(ReasonCode::OptimizedByOtherTool)
    );
    assert_eq!(
        inspect_for_optimization(&damaged, &include)
            .capability
            .reason,
        Some(ReasonCode::UnknownAuxiliaryData)
    );
}

fn ultra_hdr() -> Vec<u8> {
    let base = source_jpeg(100);
    fixture::ultra_hdr(
        &base,
        &fixture::gain_map(&source_jpeg(85), fixture::PARAMS),
        0,
    )
}

fn ultra_hdr_with_short_index() -> (Vec<u8>, gainmap::UltraHdr) {
    let mut base = tagged_photo();
    let xmp = JpegInventory::parse(&base)
        .expect("JPEG")
        .segments
        .into_iter()
        .find(|s| s.kind == SegmentKind::Xmp)
        .expect("standalone XMP");
    // The gain-map fixture supplies the single XMP packet for the primary.
    base.drain(xmp.range);
    let base = fixture::with_iso(&base, &[0; 4]);
    let map = fixture::with_iso(
        &fixture::gain_map(&source_jpeg(85), fixture::PARAMS),
        &fixture::iso_body(false),
    );
    let mut data = fixture::ultra_hdr_with_zero_map_padding(&base, &map);
    let inv = JpegInventory::parse(&data).expect("JPEG");
    let hdr = gainmap::parse(&data, &inv).expect("valid with explicit zero map padding");
    let short = u32::try_from(inv.eoi_end - 13).expect("small fixture");
    data[hdr.mpf.entries + 4..hdr.mpf.entries + 8].copy_from_slice(&short.to_le_bytes());
    (data, hdr)
}

#[test]
fn short_primary_index_can_be_repaired_or_discarded() {
    let (src, before) = ultra_hdr_with_short_index();
    let src_inv = JpegInventory::parse(&src).expect("JPEG");
    assert!(
        gainmap::parse(&src, &src_inv)
            .expect("HDR")
            .stale_primary_size
    );

    let kept = optimized(run_with(&src, &policy(false, false)));
    let inv = JpegInventory::parse(&kept.bytes).expect("JPEG");
    let after = gainmap::parse(&kept.bytes, &inv).expect("valid Ultra HDR output");
    assert!(!after.stale_primary_size);
    assert_eq!(after.gain_map, inv.eoi_end..kept.bytes.len());
    assert_eq!(src[before.gain_map], kept.bytes[after.gain_map]);

    let sdr = optimized(run_with(&src, &policy(false, true)));
    let inv = JpegInventory::parse(&sdr.bytes).expect("JPEG");
    assert!(inv.trailing.is_empty());
    assert!(!inspect(&sdr.bytes, &Default::default()).hdr_detected);
    assert_eq!(inv.icc_profile(&sdr.bytes), src_inv.icc_profile(&src));
    for kind in [SegmentKind::Exif, SegmentKind::Iptc, SegmentKind::Comment] {
        let original = src_inv
            .segments
            .iter()
            .find(|s| s.kind == kind)
            .expect("source tag");
        let payload = &src[original.payload.clone()];
        assert!(
            inv.segments
                .iter()
                .any(|s| { s.kind == kind && &sdr.bytes[s.payload.clone()] == payload }),
            "{kind:?} must survive byte for byte"
        );
        if kind == SegmentKind::Exif {
            assert_eq!(svelpix_container::exif::orientation(&payload[6..]), Some(6));
        }
    }
}

#[test]
fn short_primary_index_does_not_allow_inconsistent_gain_maps() {
    let (src, hdr) = ultra_hdr_with_short_index();
    let edit_entry = |offset, value: usize| {
        let mut data = src.clone();
        let at = hdr.mpf.entries + offset;
        data[at..at + 4]
            .copy_from_slice(&u32::try_from(value).expect("small fixture").to_le_bytes());
        data
    };
    let mut padded = src.clone();
    let attr = b"Item:Padding=\"0\"";
    let at = padded
        .windows(attr.len())
        .position(|w| w == attr)
        .expect("map padding");
    padded[at + attr.len() - 2] = b'1';
    let mut trailing = src.clone();
    trailing.push(0);

    for (name, data) in [
        (
            "bad MPF offset",
            edit_entry(24, hdr.gain_map.start - hdr.mpf.base + 1),
        ),
        ("bad MPF length", edit_entry(20, hdr.gain_map.len() - 1)),
        (
            "overstated primary size",
            edit_entry(4, hdr.gain_map.start + 1),
        ),
        ("nonzero map padding", padded),
        ("extra trailing data", trailing),
    ] {
        for discard in [false, true] {
            assert!(
                matches!(run_with(&data, &policy(false, discard)),
                    OptimizeOutcome::Skipped(s) if s.reason == ReasonCode::UnsupportedHdrVariant),
                "{name}, discard HDR: {discard}"
            );
        }
    }
}

#[test]
fn discarding_hdr_writes_a_plain_sdr_jpeg() {
    let src = ultra_hdr();
    assert!(inspect(&src, &Default::default()).hdr_detected);
    let result = optimize(&src, &policy(false, true), &AtomicBool::new(false));
    assert!(result.inspection.hdr_detected, "reports the source");
    let out = optimized(result.outcome);
    let inv = JpegInventory::parse(&out.bytes).expect("JPEG");
    assert!(inv.trailing.is_empty());
    let found = kinds(&out.bytes);
    assert!(
        !found.iter().any(|k| matches!(
            k,
            SegmentKind::Mpf | SegmentKind::IsoGainMap | SegmentKind::Xmp
        )),
        "{found:?}"
    );
    assert!(found.contains(&SegmentKind::Exif), "other metadata kept");
    let again = inspect(&out.bytes, &Default::default());
    // A plain JPEG that passes every rule; only its own comment stops a rerun.
    assert!(!again.hdr_detected);
    assert_eq!(
        again.capability.reason,
        Some(crate::ReasonCode::AlreadyOptimized)
    );
    assert!(
        out.validation
            .checks
            .iter()
            .any(|c| c.id == "hdr_discarded")
    );
}

/// Gain-map metadata kept by another tool after it dropped the map itself
/// (seen after JPEGmini): only an explicit discard turns it into plain SDR.
#[test]
fn discarding_hdr_drops_metadata_whose_gain_map_is_already_gone() {
    let full = ultra_hdr();
    let primary_end = JpegInventory::parse(&full).expect("JPEG").eoi_end;
    let src = full[..primary_end].to_vec();
    assert!(inspect(&src, &Default::default()).hdr_detected);

    let kept = optimize(&src, &policy(false, false), &AtomicBool::new(false));
    assert!(
        matches!(
            kept.outcome,
            OptimizeOutcome::Skipped(Skipped {
                reason: ReasonCode::UnsupportedHdrVariant,
                ..
            })
        ),
        "without discarding it is still skipped"
    );

    let out = optimized(optimize(&src, &policy(false, true), &AtomicBool::new(false)).outcome);
    let found = kinds(&out.bytes);
    assert!(
        !found.iter().any(|k| matches!(
            k,
            SegmentKind::Mpf | SegmentKind::IsoGainMap | SegmentKind::Xmp
        )),
        "{found:?}"
    );
    assert!(!inspect(&out.bytes, &Default::default()).hdr_detected);
}

#[test]
fn removing_metadata_from_hdr_keeps_a_valid_gain_map() {
    let src = ultra_hdr();
    let before = gainmap::parse(&src, &JpegInventory::parse(&src).expect("JPEG")).expect("HDR");
    let out = optimized(run_with(&src, &policy(true, false)));
    let inv = JpegInventory::parse(&out.bytes).expect("JPEG");
    let after = gainmap::parse(&out.bytes, &inv).expect("still Ultra HDR");
    assert_eq!(
        &src[before.gain_map.clone()],
        &out.bytes[after.gain_map.clone()]
    );
    assert!(!after.stale_primary_size);
    let exif = inv
        .segments
        .iter()
        .find(|s| s.kind == SegmentKind::Exif)
        .expect("minimal EXIF");
    assert!(exif.range.len() < 40);
}

#[test]
fn hdr_motion_photos_are_not_split() {
    let base = source_jpeg(100);
    let map = fixture::gain_map(&source_jpeg(85), fixture::PARAMS);
    let src = fixture::ultra_hdr_motion(&base, &map, 0, &motion_fixture::mp4());
    assert!(
        inspect(&src, &Default::default())
            .capability
            .optimize_same_format
    );
    assert!(matches!(
        run_with(&src, &policy(false, true)),
        OptimizeOutcome::Skipped(s) if s.reason == ReasonCode::UnsupportedOperation
    ));
    let copy = optimized(run_default(&src));
    let discard = OptimizationPolicy {
        reoptimize_copies: true,
        ..policy(false, true)
    };
    assert!(matches!(
        run_with(&copy.bytes, &discard),
        OptimizeOutcome::Skipped(s) if s.reason == ReasonCode::AlreadyOptimized
    ));
}

#[test]
fn stronger_comment_profile_takes_precedence_over_history() {
    let copy = optimized(run_default(&source_jpeg(100)));
    let cancel = AtomicBool::new(false);
    for (profile, duplicate) in [
        (Profile::Lossless, true),
        (Profile::MaximumQuality, true),
        (Profile::Balanced, true),
        (Profile::MaximumCompression, false),
    ] {
        let policy = OptimizationPolicy {
            profile,
            reoptimize_copies: true,
            ..Default::default()
        };
        let result = CopyOptimization::new(&copy.bytes, &policy, Some("maximum_compression"))
            .optimize(&cancel)
            .outcome;
        if duplicate {
            assert!(
                matches!(result, OptimizeOutcome::Skipped(s) if s.reason == ReasonCode::AlreadyOptimized)
            );
        } else {
            let out = optimized(result);
            assert!(matches!(run_with(&out.bytes, &policy),
                OptimizeOutcome::Skipped(s) if s.reason == ReasonCode::AlreadyOptimized));
        }
    }
}

#[test]
fn reoptimizing_an_hdr_copy_at_the_same_profile_keeps_the_primary_pixels() {
    let src = ultra_hdr();
    for omit_comment in [false, true] {
        let earlier = OptimizationPolicy {
            omit_comment,
            ..Default::default()
        };
        let copy = optimized(run_with(&src, &earlier));
        let discard = OptimizationPolicy {
            discard_hdr: true,
            reoptimize_copies: true,
            ..earlier
        };
        let history = omit_comment.then_some(earlier.profile.id());
        let cancel = AtomicBool::new(false);
        let out = optimized(
            CopyOptimization::new(&copy.bytes, &discard, history)
                .optimize(&cancel)
                .outcome,
        );
        assert!(out.selected.pixel_exact);
        assert!(
            decode_jpeg(&out.bytes).expect("SDR") == decode_jpeg(&copy.bytes).expect("HDR primary")
        );
        let inv = JpegInventory::parse(&out.bytes).expect("JPEG");
        assert!(inv.trailing.is_empty());
        assert!(!inspect(&out.bytes, &Default::default()).hdr_detected);
        assert_eq!(
            last_own_stamp(jpeg_comments(&out.bytes, &inv)).and_then(profile_text),
            (!omit_comment).then_some("balanced")
        );
        assert!(matches!(
            CopyOptimization::new(&out.bytes, &discard, history).optimize(&cancel).outcome,
            OptimizeOutcome::Skipped(s) if s.reason == ReasonCode::AlreadyOptimized
        ));
    }
}

#[test]
fn reoptimizing_to_strip_metadata_keeps_the_stronger_profile() {
    let copy = optimized(run_default(&tagged_photo()));
    let strip = OptimizationPolicy {
        profile: Profile::MaximumQuality,
        reoptimize_copies: true,
        min_savings: crate::MinSavings {
            percent: 0.0,
            bytes: 0,
        },
        ..policy(true, false)
    };
    let out = optimized(run_with(&copy.bytes, &strip));
    assert!(out.selected.pixel_exact);
    assert!(!kinds(&out.bytes).contains(&SegmentKind::Iptc));
    let inv = JpegInventory::parse(&out.bytes).expect("JPEG");
    let comments: Vec<_> = jpeg_comments(&out.bytes, &inv).collect();
    assert_eq!(comments.len(), 1);
    assert_eq!(profile_text(comments[0]), Some("balanced"));
    assert!(matches!(
        run_with(&out.bytes, &strip),
        OptimizeOutcome::Skipped(s) if s.reason == ReasonCode::AlreadyOptimized
    ));
}

#[test]
fn history_derived_stamp_keeps_the_history_comparison() {
    let copy = optimized(run_with(
        &tagged_photo(),
        &OptimizationPolicy {
            omit_comment: true,
            ..Default::default()
        },
    ));
    let strip = OptimizationPolicy {
        profile: Profile::Custom(crate::CustomProfile {
            min_score: 95,
            ..Default::default()
        }),
        reoptimize_copies: true,
        min_savings: crate::MinSavings {
            percent: 0.0,
            bytes: 0,
        },
        ..policy(true, false)
    };
    let cancel = AtomicBool::new(false);
    for history in ["balanced", "custom"] {
        let out = optimized(
            CopyOptimization::new(&copy.bytes, &strip, Some(history))
                .optimize(&cancel)
                .outcome,
        );
        assert!(out.selected.pixel_exact);
        let inv = JpegInventory::parse(&out.bytes).expect("JPEG");
        assert_eq!(
            last_own_stamp(jpeg_comments(&out.bytes, &inv)).and_then(profile_text),
            Some(history)
        );
        assert!(matches!(
            run_with(&out.bytes, &strip),
            OptimizeOutcome::Skipped(s) if s.reason == ReasonCode::AlreadyOptimized
        ));
    }
}

/// The policy to use with `original` in place of `copy`.
fn from_original(copy: &[u8], original: &[u8], recorded: bool) -> Option<OptimizationPolicy> {
    let policy = OptimizationPolicy {
        reoptimize_copies: true,
        profile: Profile::MaximumCompression,
        ..Default::default()
    };
    CopyOptimization::new(copy, &policy, None).original_policy(
        original,
        recorded,
        &AtomicBool::new(false),
    )
}

#[test]
fn only_the_original_of_a_copy_replaces_it() {
    let photo = tagged_photo();
    let copy = optimized(run_with(&photo, &policy(false, false))).bytes;
    let plain = from_original(&copy, &photo, false).expect("original");
    assert!(!plain.strip_metadata && !plain.strip_location && !plain.discard_hdr);

    // The same metadata around another picture of the same size.
    let shifted = {
        let mut image = decode_jpeg(&photo).expect("decode");
        image.pixels.rotate_left(300);
        let other = encode_jpeg(
            &image,
            &JpegEncodeParams {
                quality: 100,
                sampling: ChromaSampling { h: 2, v: 2 },
                tables: QuantTables::AnnexK,
                progressive: false,
            },
        )
        .expect("encode");
        let tags = JpegInventory::parse(&photo).expect("JPEG");
        let start = JpegInventory::parse(&other)
            .expect("JPEG")
            .metadata_prefix_end();
        [&photo[..tags.metadata_prefix_end()], &other[start..]].concat()
    };
    assert!(from_original(&copy, &shifted, false).is_none());
    // Other metadata, such as a changed comment, means an edited file.
    let mut edited = photo.clone();
    let at = edited
        .windows(5)
        .position(|w| w == b"38.7N")
        .expect("comment");
    edited[at] = b'4';
    assert!(from_original(&copy, &edited, true).is_none());
    // Lossless copies have nothing to win back. Without a comment the
    // history tells how a copy was made.
    let unmarked = OptimizationPolicy {
        omit_comment: true,
        ..Default::default()
    };
    let copy = optimized(run_with(&photo, &unmarked)).bytes;
    for (made_with, used) in [("balanced", true), ("lossless", false)] {
        let work = CopyOptimization::new(&copy, &unmarked, Some(made_with));
        let found = work.original_policy(&photo, true, &AtomicBool::new(false));
        assert_eq!(found.is_some(), used, "{made_with}");
    }
    assert!(from_original(b"\xFF\xD8\xFF", &photo, true).is_none());
}

#[test]
fn an_original_does_not_bring_back_what_its_copy_had_removed() {
    let photo = tagged_photo();
    let copy = optimized(run_with(&photo, &policy(true, false))).bytes;
    let found = from_original(&copy, &photo, false).expect("original");
    assert!(found.strip_metadata);
    let again = optimized(run_with(&photo, &found)).bytes;
    assert!(!kinds(&again).contains(&SegmentKind::Xmp));
    assert!(!again.windows(5).any(|w| w == b"38.7N"));

    // Only the comment is gone: nothing else tells the two apart.
    let base = source_jpeg(100);
    let noted = [&base[..2], &app(0xFE, b"private note"), &base[2..]].concat();
    let copy = optimized(run_with(&base, &policy(false, false))).bytes;
    let found = from_original(&copy, &noted, false);
    assert!(found.is_none_or(|p| p.strip_metadata), "{found:?}");

    let hdr = ultra_hdr();
    let copy = optimized(run_with(&hdr, &policy(false, true))).bytes;
    let found = from_original(&copy, &hdr, false).expect("original");
    assert!(found.discard_hdr && !found.strip_metadata);
    let kept = optimized(run_with(&hdr, &policy(false, false))).bytes;
    let found = from_original(&kept, &hdr, false).expect("original");
    assert!(!found.discard_hdr);
}
