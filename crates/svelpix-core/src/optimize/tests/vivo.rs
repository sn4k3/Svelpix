//! Synthetic, no camera photos or real manifests in the test suite.
use super::*;
use svelpix_container::gainmap::fixture;
use svelpix_container::jpeg::SegmentKind;

fn marker(tag: u8, payload: &[u8]) -> Vec<u8> {
    let n = u16::try_from(payload.len() + 2).expect("segment length");
    [&[255, tag][..], &n.to_be_bytes(), payload].concat()
}

fn camera_file(signed: bool) -> Vec<u8> {
    camera_file_with(signed, &photo_album())
}

/// The short album of photo, scenery and portrait shots without blur data.
fn photo_album() -> Vec<u8> {
    let mut data = b"streamdataDEGS\0\x02".to_vec();
    for id in [1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12] {
        data.extend([0xfe, id]);
        data.resize(data.len() + if id <= 2 { 2 } else { 4 }, 0);
    }
    data.extend(b"DEGEstreaminfo\0\x06\0\x01\x06\0\0\0\x48streamcount\0\x01vivo");
    let json=br#"{"com.android.camera.joint.fullview.orientation":0,"com.android.camera.fisheye":-1,"com.android.camera.takenmodel":"vivo X200 Ultra","com.android.camera.watermarkVersion":null,"com.android.camera.camerafacing":"0","com.android.camera.moduleid":"photo","version":2200,"com.android.camera.project":"PD2454","com.android.camera.joint.fullview":false}"#;
    data.extend(json);
    data.extend((json.len() as u32).to_be_bytes());
    data.extend(b"cameralbum!\0\0\0\0\0\0\0\x1f\0\0\0\0\0\0\0\0\xff\xff\xff\xff\x1b\x2a\x39\x48\x57\x66\x75\x84\x93\xa2\xb1");
    data
}

/// Portrait blur album: seven length-described streams and their footer.
fn portrait_album() -> Vec<u8> {
    let original = source_jpeg(80);
    let mut degs = b"DEGS\0\x02".to_vec();
    degs.resize(72, 7);
    let streams: [(&[u8], Vec<u8>); 7] = [
        (&[0, 2, 0, 2, 5], b"IAC depth".repeat(40)),
        (&[0, 2, 0, 0x64, 0x0a], vec![1; 16]),
        (&[0, 6, 0, 1, 6], degs),
        (&[0, 2, 0, 0x13, 6], vec![3; 300]),
        (&[0, 2, 0, 0x15, 5], b"streamdataIAC".repeat(9)),
        (&[0, 2, 0, 1, 1], original.clone()),
        (&[0, 3, 0, 2, 1], original),
    ];
    let mut data = Vec::new();
    for (_, body) in &streams {
        data.extend(b"streamdata");
        data.extend(body);
    }
    for (kind, body) in &streams {
        data.extend(b"streaminfo");
        data.extend(*kind);
        data.extend((body.len() as u32).to_be_bytes());
    }
    data.extend(b"streamcount\0\x07\0\0\0\x02");
    data.resize(data.len() + 36, 0);
    data.extend(b"\0\0\x08\x9c\0\0\0\0\x1b\x2a\x39\x48\x57\x66\x75\x84\x93\xa2\xb2");
    data
}

/// Six QTI chunks whose first one declares the length of the whole record.
fn debug_chunks() -> Vec<u8> {
    let mut data = Vec::new();
    for n in 0..6 {
        let mut chunk = b"QTI Debug Metadata\0".to_vec();
        if n == 0 {
            chunk.extend(360037u32.to_le_bytes());
        }
        chunk.resize(if n == 5 { 32467 } else { 65533 }, 0);
        data.extend(marker(0xe4, &chunk));
    }
    data
}

fn camera_file_with(signed: bool, album: &[u8]) -> Vec<u8> {
    let base = source_jpeg(100);
    let exif = JpegInventory::parse(&base).expect("JPEG").segments[0]
        .range
        .clone();
    let mut iso = fixture::iso_body(false);
    iso[4] = 2;
    let map = fixture::with_iso(&fixture::gain_map(&source_jpeg(85), fixture::PARAMS), &iso);
    let dir = fixture::ultra_hdr(&base, &map, 0);
    let xmp = JpegInventory::parse(&dir).expect("JPEG").segments[0]
        .range
        .clone();
    let indexed = fixture::ultra_hdr_iso(&base, &map, false);
    let fields = JpegInventory::parse(&indexed).expect("JPEG").segments;
    let settings = marker(
        0xe6,
        b"hdrForward: 1;\nModuleId: photo; sceneMode: 0; cameraType: 1; zeissColor: nature;",
    );
    let icc = with_icc(&base[..2], &svelpix_codecs::color::test_profiles::srgb());
    let mut data = [
        &base[..exif.end],
        &settings,
        &dir[xmp],
        &indexed[2..fields[1].range.end],
        &icc[2..],
    ]
    .concat();
    data.extend(debug_chunks());
    if signed {
        let mut envelope = b"JP\0\x01\0\0\0\x01\0\0\x3e\x74jumb\0\0\0\x1ejumdc2pa\0\x11\0\x10\x80\0\0\xaa\0\x38\x9b\x71\x03c2pa\0".to_vec();
        envelope.resize(15996, 0);
        data.extend(marker(0xeb, &envelope));
    }
    data.extend_from_slice(&base[exif.end..]);
    let inv = JpegInventory::parse(&data).expect("JPEG");
    let origin = inv
        .segments
        .iter()
        .find(|s| s.kind == SegmentKind::Mpf)
        .expect("MPF index")
        .payload
        .start
        + 4;
    let entries = origin + 50;
    let short = (inv.eoi_end - settings.len() - 490) as u32;
    data[entries + 4..entries + 8].copy_from_slice(&short.to_be_bytes());
    data[entries + 24..entries + 28]
        .copy_from_slice(&((inv.eoi_end - origin) as u32).to_be_bytes());
    data.extend(map);
    data.extend(album);
    data
}

/// Rewrite the stale primary size so it is short by APP6 plus `gap` bytes.
fn with_primary_gap(mut data: Vec<u8>, gap: usize) -> Vec<u8> {
    let inv = JpegInventory::parse(&data).expect("JPEG");
    let settings = inv.segments[1].range.len();
    let mpf = inv
        .segments
        .iter()
        .find(|s| s.kind == SegmentKind::Mpf)
        .expect("MPF index");
    let entries = mpf.payload.start + 4 + 50;
    let short = (inv.eoi_end - settings - gap) as u32;
    data[entries + 4..entries + 8].copy_from_slice(&short.to_be_bytes());
    data
}

#[test]
fn stale_primary_size_accepts_the_observed_camera_range_only() {
    // Real shots are short by APP6 plus 462–513 bytes, varying per shot.
    for (gap, ok) in [
        (447, false),
        (448, true),
        (462, true),
        (477, true),
        (513, true),
        (528, true),
        (529, false),
    ] {
        let data = with_primary_gap(camera_file(false), gap);
        let inv = JpegInventory::parse(&data).expect("JPEG");
        assert_eq!(gainmap::parse(&data, &inv).is_ok(), ok, "gap {gap}");
    }
}

#[test]
fn repairs_index_and_preserves_every_camera_record_except_opted_out_manifest() {
    for signed in [true, false] {
        let data = camera_file(signed);
        let inv = JpegInventory::parse(&data).expect("JPEG");
        let before = gainmap::parse(&data, &inv).expect("Ultra HDR");
        assert!(before.stale_primary_size);
        if signed {
            assert!(
                matches!(run_default(&data), OptimizeOutcome::Skipped(s) if s.reason == ReasonCode::ContentCredentials)
            );
        }
        let policy = OptimizationPolicy {
            unsigned_copies: signed,
            ..Default::default()
        };
        let result = optimized(optimize(&data, &policy, &AtomicBool::new(false)).outcome);
        let out = JpegInventory::parse(&result.bytes).expect("JPEG");
        let after = gainmap::parse(&result.bytes, &out).expect("Ultra HDR");
        assert!(!after.stale_primary_size);
        assert!(after.credential.is_none());
        assert_eq!(&data[before.trailing], &result.bytes[after.trailing]);
        assert!(result.selected.hdr_score.is_some());
        assert_eq!(
            result
                .validation
                .checks
                .iter()
                .any(|c| c.id == "content_credentials_omitted"),
            signed
        );
        let mut expected = data[..inv.metadata_prefix_end()].to_vec();
        if let Some(range) = before.credential {
            expected.drain(range);
        }
        for r in gainmap::retarget_fields(&before.mpf) {
            expected[r.clone()].copy_from_slice(&result.bytes[r]);
        }
        let comment = out
            .segments
            .iter()
            .find(|s| s.range.start == expected.len())
            .expect("optimization marker");
        assert_eq!(comment.kind, SegmentKind::Comment);
        assert_eq!(comment.range.end, out.metadata_prefix_end());
        assert_eq!(
            &result.bytes[comment.payload.clone()],
            optimization_comment(policy.profile).as_bytes()
        );
        assert_eq!(expected, result.bytes[..comment.range.start]);
    }
}

#[test]
fn unsigned_opt_in_never_waives_integrity_checks() {
    let mut data = camera_file(true);
    let inv = JpegInventory::parse(&data).expect("JPEG");
    let hdr = gainmap::parse(&data, &inv).expect("Ultra HDR");
    let policy = OptimizationPolicy {
        unsigned_copies: true,
        ..Default::default()
    };
    let offsets = [
        inv.segments[1].payload.start,
        inv.segments[6].payload.start + 19,
        inv.segments[8].payload.start,
        hdr.credential.expect("APP11").start + 28,
        hdr.mpf.entries + 4,
        hdr.mpf.entries + 20,
        hdr.mpf.entries + 24,
        hdr.gain_map.start + 36,
        hdr.gain_map.end - 1,
        hdr.gain_map.end + 16,
        data.len() - 43,
        data.len() - 1,
    ];
    for pos in offsets {
        data[pos] ^= 1;
        assert!(
            !inspect_for_optimization(&data, &policy)
                .capability
                .optimize_same_format,
            "byte {pos}"
        );
        data[pos] ^= 1;
    }
    data.push(0);
    assert!(
        !inspect_for_optimization(&data, &policy)
            .capability
            .optimize_same_format
    );
}

#[test]
fn portrait_blur_album_is_preserved_and_validated() {
    let data = camera_file_with(false, &portrait_album());
    let inv = JpegInventory::parse(&data).expect("JPEG");
    let before = gainmap::parse(&data, &inv).expect("portrait album");
    let result = optimized(run_default(&data));
    let out = JpegInventory::parse(&result.bytes).expect("JPEG");
    let after = gainmap::parse(&result.bytes, &out).expect("Ultra HDR");
    let album = before.gain_map.end..data.len();
    assert_eq!(
        &data[album],
        &result.bytes[after.gain_map.end..],
        "album kept byte for byte"
    );

    // A size, kind, stream marker, embedded image or footer that does not
    // add up is unknown trailing data again.
    let tail = portrait_album();
    let info = tail.len() - 72 - 7 * 19;
    let first_original = tail
        .windows(14)
        .position(|w| w == b"streamdata\xff\xd8\xff\xe1")
        .expect("original");
    let offsets = [
        0,
        first_original + 10,
        info,
        info + 12,
        info + 18,
        info + 5 * 19 + 18,
        tail.len() - 1,
        tail.len() - 20,
    ];
    for pos in offsets {
        let mut bad = tail.clone();
        bad[pos] ^= 1;
        let data = camera_file_with(false, &bad);
        let inv = JpegInventory::parse(&data).expect("JPEG");
        assert!(gainmap::parse(&data, &inv).is_err(), "byte {pos}");
    }
    let mut longer = tail;
    longer.insert(info, 0);
    let data = camera_file_with(false, &longer);
    let inv = JpegInventory::parse(&data).expect("JPEG");
    assert!(gainmap::parse(&data, &inv).is_err());
}

#[test]
fn removing_metadata_keeps_the_camera_layout_and_discarding_hdr_drops_it() {
    let data = camera_file_with(true, &portrait_album());
    let inv = JpegInventory::parse(&data).expect("JPEG");
    let before = gainmap::parse(&data, &inv).expect("Ultra HDR");
    let strip = OptimizationPolicy {
        strip_metadata: true,
        ..Default::default()
    };
    // The credential keeps its own opt-in.
    assert!(matches!(
        optimize(&data, &strip, &AtomicBool::new(false)).outcome,
        OptimizeOutcome::Skipped(s) if s.reason == ReasonCode::ContentCredentials
    ));
    let strip = OptimizationPolicy {
        unsigned_copies: true,
        ..strip
    };
    let result = optimized(optimize(&data, &strip, &AtomicBool::new(false)).outcome);
    let out = JpegInventory::parse(&result.bytes).expect("JPEG");
    let after = gainmap::parse(&result.bytes, &out).expect("camera layout kept");
    assert!(after.credential.is_none() && !after.stale_primary_size);
    assert_eq!(
        &data[before.trailing.clone()],
        &result.bytes[after.trailing]
    );
    assert!(out.segments[0].range.len() < 40, "minimal EXIF");
    assert!(
        result
            .validation
            .checks
            .iter()
            .any(|c| c.id == "content_credentials_omitted")
    );

    // SDR output needs the credential opt-in like any recompression.
    let discard = OptimizationPolicy {
        discard_hdr: true,
        ..Default::default()
    };
    assert!(matches!(
        optimize(&data, &discard, &AtomicBool::new(false)).outcome,
        OptimizeOutcome::Skipped(s) if s.reason == ReasonCode::ContentCredentials
    ));
    let discard = OptimizationPolicy {
        unsigned_copies: true,
        ..discard
    };
    let result = optimized(optimize(&data, &discard, &AtomicBool::new(false)).outcome);
    let out = JpegInventory::parse(&result.bytes).expect("JPEG");
    assert!(out.trailing.is_empty());
    assert!(
        out.segments
            .iter()
            .all(|s| !matches!(s.kind, SegmentKind::UnknownApp | SegmentKind::Mpf))
    );
    assert!(!inspect(&result.bytes, &Default::default()).hdr_detected);
}

/// A photo without a gain map (such as the 200 MP mode): EXIF, settings, ICC
/// and the QTI chunks, then `extra` segments, the image and `album`.
fn sdr_file(extra: &[u8], album: &[u8]) -> Vec<u8> {
    sdr_file_with(&debug_chunks(), extra, album)
}

fn sdr_file_with(chunks: &[u8], extra: &[u8], album: &[u8]) -> Vec<u8> {
    let settings = b"niceRunStatus: 2; hdrForward: 0;\nModuleId: scenery;sceneMode: SCENE_RESULT_NICEHDR;cameraType: Tele3P5x; zeissColor: bright;";
    sdr_file_from(settings, chunks, extra, album)
}

fn sdr_file_from(settings: &[u8], chunks: &[u8], extra: &[u8], album: &[u8]) -> Vec<u8> {
    let base = source_jpeg(100);
    let inv = JpegInventory::parse(&base).expect("JPEG");
    let exif = inv.segments[0].range.clone();
    let icc = with_icc(&base[..2], &svelpix_codecs::color::test_profiles::srgb());
    [
        &base[..exif.end],
        &marker(0xe6, settings),
        &icc[2..],
        chunks,
        extra,
        // The camera writes no JFIF header; the test encoder does.
        &base[inv.metadata_prefix_end()..],
        album,
    ]
    .concat()
}

fn reason(data: &[u8]) -> Option<ReasonCode> {
    inspect(data, &Default::default()).capability.reason
}

#[test]
fn photo_without_gain_map_keeps_its_records_and_follows_the_debug_data_setting() {
    let data = sdr_file(&[], &photo_album());
    let inv = JpegInventory::parse(&data).expect("JPEG");
    let found = inspect(&data, &Default::default());
    assert!(!found.hdr_detected && !found.motion_detected);
    let max = OptimizationPolicy {
        profile: Profile::MaximumCompression,
        ..Default::default()
    };
    let keep = OptimizationPolicy {
        keep_debug_data: true,
        ..Default::default()
    };
    let lean = sdr_file_with(&[], &[], &photo_album());
    for policy in [OptimizationPolicy::default(), max, keep] {
        // Only the debug data goes; everything else stays byte for byte.
        let kept = if policy.keep_debug_data { &data } else { &lean };
        let result = optimized(optimize(&data, &policy, &AtomicBool::new(false)).outcome);
        let out = JpegInventory::parse(&result.bytes).expect("JPEG");
        let lead = JpegInventory::parse(kept)
            .expect("JPEG")
            .metadata_prefix_end();
        assert_eq!(kept[..lead], result.bytes[..lead]);
        assert_eq!(
            data[inv.trailing.clone()],
            result.bytes[out.trailing.clone()]
        );
        let removed = result
            .validation
            .checks
            .iter()
            .any(|c| c.id == "debug_data_removed");
        assert_eq!(removed, !policy.keep_debug_data);
        assert_eq!(reason(&result.bytes), Some(ReasonCode::AlreadyOptimized));

        // The independent validation notices a lost or changed album.
        let check = |copy: &[u8]| crate::validate::validate(&data, copy, &policy);
        assert!(check(&result.bytes).passed);
        assert_eq!(
            check(&result.bytes[..out.eoi_end]).reason,
            Some(ReasonCode::MetadataIntegrityFailed)
        );
        let mut changed = result.bytes.clone();
        changed[out.trailing.start + 20] ^= 1;
        assert_eq!(
            check(&changed).reason,
            Some(ReasonCode::MetadataIntegrityFailed)
        );
    }
}

#[test]
fn anything_but_the_complete_layout_without_gain_map_is_skipped() {
    let album = photo_album();
    let mut data = sdr_file(&[], &album);
    assert_eq!(reason(&data), None);
    let inv = JpegInventory::parse(&data).expect("JPEG");
    for pos in [
        inv.segments[1].payload.start,
        inv.segments[1].payload.end - 1,
        inv.segments[3].payload.start,
        inv.segments[3].payload.start + 19,
        inv.segments[8].payload.start,
        inv.trailing.start,
        inv.trailing.start + 16,
        inv.trailing.start + 120,
        data.len() - 43,
        data.len() - 1,
    ] {
        data[pos] ^= 1;
        assert_eq!(
            reason(&data),
            Some(ReasonCode::UnknownAuxiliaryData),
            "byte {pos}"
        );
        data[pos] ^= 1;
    }
    data.push(0);
    assert_eq!(reason(&sdr_file_with(&[], &[], &album)), None);
    let chunks = debug_chunks();
    let xmp = marker(0xe1, b"http://ns.adobe.com/xap/1.0/\0<x:xmpmeta/>");
    for bad in [
        data,
        // Some of the debug chunks: the first five, or the last one.
        sdr_file_with(&chunks[..5 * 65537], &[], &album),
        sdr_file_with(&chunks[5 * 65537..], &[], &album),
        sdr_file(&[], &portrait_album()),
        sdr_file(&marker(0xe9, b"private"), &album),
        sdr_file(&marker(0xeb, b"JP\0\x01"), &album),
        sdr_file(&debug_chunks(), &album),
        sdr_file(&xmp, &album),
    ] {
        assert_eq!(reason(&bad), Some(ReasonCode::UnknownAuxiliaryData));
    }
    // The album alone, without the camera records, is still unknown data.
    let plain = [source_jpeg(100), album].concat();
    assert_eq!(reason(&plain), Some(ReasonCode::UnknownAuxiliaryData));
}

#[test]
fn removing_metadata_without_gain_map_drops_records_and_album() {
    let strip = OptimizationPolicy {
        strip_metadata: true,
        ..Default::default()
    };
    let data = sdr_file(&[], &photo_album());
    let result = optimized(optimize(&data, &strip, &AtomicBool::new(false)).outcome);
    let out = JpegInventory::parse(&result.bytes).expect("JPEG");
    assert!(out.trailing.is_empty());
    assert!(
        out.segments
            .iter()
            .all(|s| !matches!(s.kind, SegmentKind::UnknownApp | SegmentKind::VendorDebug))
    );
    assert!(!result.bytes.windows(4).any(|w| w == b"vivo"));
}

/// Some modes start the settings record with `shaking`, and other optimizers
/// drop the album. Both keep their records; the HDR layout stays as it was.
#[test]
fn photo_without_gain_map_may_lack_the_album_and_start_with_shaking() {
    const SHAKING: &[u8] = b"shaking: 0.0; highlight: false;\nModuleId: scenery;sceneMode: RemosaicNight;cameraType: Tele3P5x; zeissColor: bright;";
    let album = photo_album();
    let mini = marker(0xfe, b"Optimized by JPEGmini 3.18.32.25");
    let policy = OptimizationPolicy {
        include_externally_optimized: true,
        keep_debug_data: true,
        ..Default::default()
    };
    for data in [
        sdr_file_from(SHAKING, &debug_chunks(), &[], &album),
        sdr_file_from(SHAKING, &debug_chunks(), &mini, &[]),
        sdr_file(&mini, &[]),
        sdr_file_with(&[], &[], &[]),
    ] {
        let inv = JpegInventory::parse(&data).expect("JPEG");
        let result = optimized(optimize(&data, &policy, &AtomicBool::new(false)).outcome);
        let out = JpegInventory::parse(&result.bytes).expect("JPEG");
        let lead = inv.metadata_prefix_end();
        assert_eq!(data[..lead], result.bytes[..lead]);
        assert_eq!(data[inv.trailing.clone()], result.bytes[out.trailing]);
        assert!(crate::validate::validate(&data, &result.bytes, &policy).passed);
    }
    // Another optimizer's photo is still skipped unless it is included.
    assert_eq!(
        reason(&sdr_file(&mini, &[])),
        Some(ReasonCode::OptimizedByOtherTool)
    );
    // Neither a cut-off album nor another first field is accepted.
    let cut = &album[..album.len() - 1];
    assert_eq!(
        reason(&sdr_file(&[], cut)),
        Some(ReasonCode::UnknownAuxiliaryData)
    );
    let other = [b"other: 1; ", SHAKING].concat();
    assert_eq!(
        reason(&sdr_file_from(&other, &debug_chunks(), &[], &album)),
        Some(ReasonCode::UnknownAuxiliaryData)
    );
}

/// Without an album a resized JPEG keeps the camera settings. Other formats cannot,
/// so conversion needs the request to drop unrecognized metadata.
#[test]
fn converting_drops_the_camera_settings_only_on_request() {
    use crate::export::{ExportFormat, ExportOptions, ExportOutcome, ExportPreset, export};
    let data = sdr_file(&[], &[]);
    let run = |options: &ExportOptions| {
        export(&data, options, &Default::default(), &AtomicBool::new(false)).outcome
    };
    let strict = ExportOptions::conversion(ExportFormat::Png);
    assert!(
        matches!(run(&strict), ExportOutcome::Skipped(s) if s.reason == ReasonCode::UnknownAuxiliaryData)
    );
    let lenient = ExportOptions {
        drop_unknown_metadata: true,
        ..strict
    };
    assert!(matches!(run(&lenient), ExportOutcome::Exported(_)));

    let outcome = run(&ExportPreset::Web.options());
    let ExportOutcome::Exported(resized) = outcome else {
        panic!("resized copy expected, got {outcome:?}");
    };
    // Debug data follows its own setting; everything else is kept.
    let lean = sdr_file_with(&[], &[], &[]);
    let lead = JpegInventory::parse(&lean)
        .expect("JPEG")
        .metadata_prefix_end();
    assert_eq!(lean[..lead], resized.bytes[..lead]);
}

/// Neither a resized nor a converted copy can keep the album, so both skip.
#[test]
fn exports_never_drop_the_camera_album() {
    use crate::export::{ExportFormat, ExportOptions, ExportOutcome, ExportPreset, export};
    let data = sdr_file(&[], &photo_album());
    for base in [
        ExportPreset::Web.options(),
        ExportOptions::conversion(ExportFormat::Png),
        ExportOptions::conversion(ExportFormat::Webp),
    ] {
        for drop_unknown_metadata in [false, true] {
            let options = ExportOptions {
                drop_unknown_metadata,
                ..base
            };
            let result = export(
                &data,
                &options,
                &Default::default(),
                &AtomicBool::new(false),
            );
            assert!(
                matches!(&result.outcome, ExportOutcome::Skipped(s) if s.reason == ReasonCode::UnknownAuxiliaryData),
                "{:?} {:?}",
                base.format,
                result.outcome
            );
        }
    }
}
