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
}
