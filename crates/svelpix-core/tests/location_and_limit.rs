//! `strip_location` and `max_bytes` through the public engine, in every
//! format this build can write.

use std::sync::atomic::AtomicBool;

use svelpix_codecs::{ChromaSampling, JpegEncodeParams, QuantTables, encode_jpeg, synthetic};
use svelpix_core::details::{describe, facts};
use svelpix_core::{
    ExportFormat, ExportOptions, ExportOutcome, ExportPreset, Exported, MIN_FITTED_SCORE,
    MinSavings, OptimizationPolicy, OptimizeOutcome, ReasonCode, Skipped, export, optimize,
    sniff_format,
};

/// EXIF with a camera, a rotation, a date and a position.
fn exif() -> Vec<u8> {
    let entry = |tag: u16, kind: u16, count: u32, value: u32| {
        [
            &tag.to_le_bytes()[..],
            &kind.to_le_bytes(),
            &count.to_le_bytes(),
            &value.to_le_bytes(),
        ]
        .concat()
    };
    // IFD0 at 8 (4 entries, ends at 62), its text at 62, EXIF at 70 (ends at
    // 88), the date at 88, GPS at 108 (4 entries, ends at 162), values at 162.
    let mut out = b"II*\0\x08\0\0\0".to_vec();
    out.extend(4u16.to_le_bytes());
    out.extend(entry(0x0110, 2, 8, 62));
    out.extend(entry(0x0112, 3, 1, 6));
    out.extend(entry(0x8769, 4, 1, 70));
    out.extend(entry(0x8825, 4, 1, 108));
    out.extend([0; 4]);
    out.extend(b"Camera1\0");
    out.extend(1u16.to_le_bytes());
    out.extend(entry(0x9003, 2, 20, 88));
    out.extend([0; 4]);
    out.extend(b"2026:07:14 18:30:05\0");
    out.extend(4u16.to_le_bytes());
    out.extend(entry(1, 2, 2, u32::from(b'N')));
    out.extend(entry(2, 5, 3, 162));
    out.extend(entry(3, 2, 2, u32::from(b'W')));
    out.extend(entry(4, 5, 3, 186));
    out.extend([0; 4]);
    for (n, d) in [(38u32, 1u32), (42, 1), (7, 1), (9, 1), (8, 1), (3, 1)] {
        out.extend(n.to_le_bytes());
        out.extend(d.to_le_bytes());
    }
    out
}

const XMP: &str = "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF \
    xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description \
    xmlns:photoshop=\"http://ns.adobe.com/photoshop/1.0/\" \
    xmlns:exif=\"http://ns.adobe.com/exif/1.0/\" \
    xmlns:dc=\"http://purl.org/dc/elements/1.1/\" photoshop:City=\"Lisboa\" \
    exif:GPSLatitude=\"38,42.1N\"><dc:rights>Someone</dc:rights>\
    </rdf:Description></rdf:RDF></x:xmpmeta>";

fn app1(prefix: &[u8], body: &[u8]) -> Vec<u8> {
    let len = u16::try_from(prefix.len() + body.len() + 2).expect("segment");
    [&b"\xff\xe1"[..], &len.to_be_bytes(), prefix, body].concat()
}

fn photo(quality: u8) -> Vec<u8> {
    let jpeg = encode_jpeg(
        &synthetic::photo_like(160, 120),
        &JpegEncodeParams {
            quality,
            sampling: ChromaSampling { h: 1, v: 1 },
            tables: QuantTables::AnnexK,
            progressive: false,
        },
    )
    .expect("JPEG");
    [
        &jpeg[..2],
        &app1(b"Exif\0\0", &exif()),
        &app1(b"http://ns.adobe.com/xap/1.0/\0", XMP.as_bytes()),
        &jpeg[2..],
    ]
    .concat()
}

fn policy(strip_location: bool) -> OptimizationPolicy {
    let mut policy = OptimizationPolicy {
        strip_location,
        min_savings: MinSavings {
            bytes: 0,
            percent: 0.0,
        },
        ..Default::default()
    };
    policy.codecs.avif_speed = 10;
    policy.codecs.jxl_effort = Some(1);
    policy
}

fn convert(
    data: &[u8],
    options: &ExportOptions,
    policy: &OptimizationPolicy,
) -> Result<Exported, Skipped> {
    match export(data, options, policy, &AtomicBool::new(false)).outcome {
        ExportOutcome::Exported(e) => Ok(e),
        ExportOutcome::Skipped(s) => Err(s),
    }
}

/// Conversion targets that carry metadata, as this build can write them.
fn targets() -> Vec<ExportFormat> {
    [
        ExportFormat::Jpeg,
        ExportFormat::Png,
        ExportFormat::Webp,
        ExportFormat::Tiff,
        ExportFormat::Avif,
        ExportFormat::Jxl,
        ExportFormat::Heic,
    ]
    .into_iter()
    .filter(|f| f.supported())
    .collect()
}

/// Options that write `data` as `format`, also when it already has it.
fn options_for(data: &[u8], format: ExportFormat) -> ExportOptions {
    let mut options = if sniff_format(data) == format.image_format() {
        ExportPreset::OriginalSize.options()
    } else {
        ExportOptions::conversion(format)
    };
    options.min_score = 70.0;
    options.lossless = options.convert && format.always_lossless();
    options
}

/// Whether the file names a place, and whether it still names its camera.
fn named(data: &[u8]) -> (bool, bool) {
    let report = describe(data);
    let text = format!("{report:?}");
    (
        ["inspect-section-gps", "GPSLatitude", "Lisboa", "Location {"]
            .iter()
            .any(|t| text.contains(t)),
        text.contains("Camera1"),
    )
}

#[test]
fn every_format_loses_its_location_and_nothing_else() {
    let source = photo(95);
    assert_eq!(named(&source), (true, true), "fixture");
    for format in targets() {
        // With the location kept, this is a file of `format` that has one.
        let located = convert(&source, &options_for(&source, format), &policy(false))
            .unwrap_or_else(|s| panic!("{format:?}: {s:?}"));
        assert_eq!(named(&located.bytes), (true, true), "{format:?}");

        // Converting the photo without its location.
        let clean = convert(&source, &options_for(&source, format), &policy(true))
            .unwrap_or_else(|s| panic!("{format:?}: {s:?}"));
        assert_eq!(named(&clean.bytes), (false, true), "{format:?}");
        assert_eq!(clean.original_bytes, source.len() as u64);
        assert!(clean.validation.all_required_passed());
        assert!(
            clean
                .validation
                .checks
                .iter()
                .any(|c| c.id == "location_removed"),
            "{format:?}"
        );

        // Reading that format and converting it on.
        let png = convert(
            &located.bytes,
            &options_for(&located.bytes, ExportFormat::Png),
            &policy(true),
        )
        .unwrap_or_else(|s| panic!("{format:?}: {s:?}"));
        assert_eq!(named(&png.bytes), (false, true), "from {format:?}");

        // Optimizing it in its own format.
        let result = optimize(&located.bytes, &policy(true), &AtomicBool::new(false));
        match result.outcome {
            OptimizeOutcome::Optimized(o) => {
                assert_eq!(named(&o.bytes), (false, true), "{format:?}");
                assert!(o.validation.all_required_passed(), "{format:?}");
                assert!(o.output_bytes < o.original_bytes);
            }
            // Written by this engine a moment ago, so there may be nothing
            // left to save; no output keeps the location either way.
            OptimizeOutcome::Skipped(s) => {
                assert!(s.reason.is_expected_skip(), "{format:?}: {s:?}");
            }
        }
    }
}

#[test]
fn a_location_that_cannot_be_removed_skips_the_file() {
    // A GPS directory that shares its values with the camera's name.
    let mut damaged = exif();
    let latitude = 108 + 2 + 12 + 8;
    damaged[latitude..latitude + 4].copy_from_slice(&62u32.to_le_bytes());
    let jpeg = photo(95);
    let start = 2 + 4 + 6;
    let mut source = jpeg;
    source[start..start + damaged.len()].copy_from_slice(&damaged);
    let result = optimize(&source, &policy(true), &AtomicBool::new(false));
    let OptimizeOutcome::Skipped(s) = result.outcome else {
        panic!("must be skipped");
    };
    assert_eq!(s.reason, ReasonCode::UnsupportedMetadataLayout);
    let s = convert(
        &source,
        &options_for(&source, ExportFormat::Webp),
        &policy(true),
    )
    .expect_err("skipped");
    assert_eq!(s.reason, ReasonCode::UnsupportedMetadataLayout);
    // Without the option the same file is handled as before.
    convert(
        &source,
        &options_for(&source, ExportFormat::Webp),
        &policy(false),
    )
    .expect("converted");
}

#[test]
fn copies_fit_their_size_limit_in_every_lossy_format() {
    let source = photo(95);
    for format in targets().into_iter().filter(|f| !f.always_lossless()) {
        let mut options = options_for(&source, format);
        options.min_score = 80.0;
        let free = convert(&source, &options, &policy(false))
            .unwrap_or_else(|s| panic!("{format:?}: {s:?}"));
        // Room enough: the limit changes nothing.
        options.max_bytes = Some(free.output_bytes);
        let same = convert(&source, &options, &policy(false)).expect("fits");
        assert_eq!(same.bytes, free.bytes, "{format:?}");

        let limit = free.output_bytes * 7 / 10;
        options.max_bytes = Some(limit);
        let fitted = convert(&source, &options, &policy(false))
            .unwrap_or_else(|s| panic!("{format:?}: {s:?}"));
        assert!(fitted.output_bytes <= limit, "{format:?}");
        assert_eq!(fitted.output_bytes, fitted.bytes.len() as u64);
        assert!(fitted.quality < free.quality, "{format:?}");
        assert!(fitted.score >= MIN_FITTED_SCORE, "{format:?}");
        assert_eq!((fitted.width, fitted.height), (free.width, free.height));
        assert!(
            fitted
                .validation
                .checks
                .iter()
                .any(|c| c.id == "size_limit")
        );

        options.max_bytes = Some(200);
        let s = convert(&source, &options, &policy(false)).expect_err("cannot fit");
        assert_eq!(s.reason, ReasonCode::SizeLimitNotMet, "{format:?}");
    }
    // A lossless copy has no quality to lower.
    let mut png = options_for(&source, ExportFormat::Png);
    png.max_bytes = Some(2000);
    let s = convert(&source, &png, &policy(false)).expect_err("cannot fit");
    assert_eq!(s.reason, ReasonCode::SizeLimitNotMet);
    // Zero is not a limit.
    png.max_bytes = Some(0);
    assert!(!png.is_valid());
}

#[test]
fn name_facts_give_the_shown_size_and_the_camera_date() {
    let source = photo(95);
    for format in targets() {
        let options = options_for(&source, format);
        let copy = convert(&source, &options, &policy(false)).expect("converted");
        let facts = facts(&copy.bytes);
        assert_eq!(facts.size, Some((120, 160)), "{format:?}");
        assert_eq!(facts.taken, Some([2026, 7, 14, 18, 30, 5]), "{format:?}");
    }
    assert_eq!(facts(&source).size, Some((120, 160)), "shown turned");
    let mut unset = source.clone();
    let at = 2 + 4 + 6 + 88;
    unset[at..at + 19].copy_from_slice(b"0000:00:00 00:00:00");
    assert_eq!(facts(&unset).taken, None);
    assert_eq!(facts(b"no image"), Default::default());
    for cut in (0..source.len()).step_by(7) {
        let _ = facts(&source[..cut]);
    }
}
