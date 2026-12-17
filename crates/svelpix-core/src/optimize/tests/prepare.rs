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
    assert!(!again.hdr_detected && again.capability.optimize_same_format);
    assert!(
        out.validation
            .checks
            .iter()
            .any(|c| c.id == "hdr_discarded")
    );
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
