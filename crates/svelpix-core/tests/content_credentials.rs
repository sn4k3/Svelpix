//! A Content Credential signs a file as it is. A signed picture is skipped
//! unless unsigned copies are allowed, and no rewritten picture carries the
//! credential over changed data.

use std::sync::atomic::AtomicBool;

use svelpix_core::{
    CheckStatus, ExportFormat, ExportOptions, ExportOutcome, ExportPreset, OptimizationPolicy,
    OptimizeOutcome, Optimized, ReasonCode, export, inspect::inspect_for_optimization, optimize,
    validate,
};

const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const SIDE: u32 = 128;
/// What the made-up credentials hold, to find it wherever it was copied.
const MARK: &[u8] = b"made-up c2pa manifest store";

fn chunk(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = (body.len() as u32).to_be_bytes().to_vec();
    out.extend_from_slice(kind);
    out.extend_from_slice(body);
    out.extend_from_slice(&crc32fast::hash(&out[4..]).to_be_bytes());
    out
}

fn manifest() -> Vec<u8> {
    MARK.repeat(20)
}

fn marked(data: &[u8]) -> bool {
    data.windows(MARK.len()).any(|window| window == MARK)
}

/// Four bits of noise, so recompressing saves much.
fn pixels() -> Vec<u8> {
    let mut seed = 1u32;
    (0..SIDE * SIDE * 4)
        .map(|_| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 24) as u8 & 0x0f
        })
        .collect()
}

fn png_with(animated: bool, extra: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, SIDE, SIDE);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_compression(png::Compression::NoCompression);
    if animated {
        encoder.set_animated(2, 0).expect("animation");
    }
    let mut writer = encoder.write_header().expect("header");
    writer.write_image_data(&pixels()).expect("pixels");
    if animated {
        writer.write_image_data(&pixels()).expect("second frame");
    }
    writer.finish().expect("finish");
    // After the signature and the 25 bytes of IHDR.
    bytes.splice(SIGNATURE.len() + 25..SIGNATURE.len() + 25, extra.concat());
    bytes
}

fn signed_png() -> Vec<u8> {
    png_with(false, &[chunk(b"caBX", &manifest())])
}

fn signed_apng() -> Vec<u8> {
    png_with(true, &[chunk(b"caBX", &manifest())])
}

/// A little-endian RGB TIFF, one uncompressed strip per page, whose first page
/// carries the credential tag.
fn signed_tiff(pages: u32) -> Vec<u8> {
    let rgb: Vec<u8> = pixels()
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    let mut out = b"II*\0\0\0\0\0".to_vec();
    let mut link = 4;
    for page in 0..pages {
        let strip = out.len() as u32;
        out.extend_from_slice(&rgb);
        let bits = out.len() as u32;
        out.extend_from_slice(&[8, 0, 8, 0, 8, 0]);
        let credential = out.len() as u32;
        if page == 0 {
            out.extend_from_slice(&manifest());
        }
        out.resize(out.len().next_multiple_of(2), 0);
        let directory = out.len() as u32;
        out[link..link + 4].copy_from_slice(&directory.to_le_bytes());
        let mut fields = vec![
            (256u16, 3u16, 1u32, SIDE),
            (257, 3, 1, SIDE),
            (258, 3, 3, bits),
            (259, 3, 1, 1),
            (262, 3, 1, 2),
            (273, 4, 1, strip),
            (277, 3, 1, 3),
            (278, 3, 1, SIDE),
            (279, 4, 1, rgb.len() as u32),
        ];
        if page == 0 {
            fields.push((52545, 7, manifest().len() as u32, credential));
        }
        out.extend_from_slice(&(fields.len() as u16).to_le_bytes());
        for (tag, kind, count, value) in fields {
            out.extend_from_slice(&tag.to_le_bytes());
            out.extend_from_slice(&kind.to_le_bytes());
            out.extend_from_slice(&count.to_le_bytes());
            out.extend_from_slice(&value.to_le_bytes());
        }
        link = out.len();
        out.extend_from_slice(&[0; 4]);
    }
    out
}

fn signed_svg() -> Vec<u8> {
    let mark = String::from_utf8_lossy(MARK);
    format!(
        r##"<?xml version="1.0" encoding="UTF-8"?>
<!-- drawn by hand -->
<svg xmlns="http://www.w3.org/2000/svg" xmlns:c2pa="http://c2pa.org/manifest" width="64.000000" height="64.000000">
    <metadata>
        <c2pa:manifest>{mark}</c2pa:manifest>
    </metadata>
    <rect x="8.000000" y="8.000000" width="48.000000" height="48.000000" fill="#c02040"/>
    <circle cx="32.000000" cy="32.000000" r="12.000000" fill="#ffffff"/>
</svg>
"##
    )
    .into_bytes()
}

fn signed_ico() -> Vec<u8> {
    let png = signed_png();
    let mut out = vec![0, 0, 1, 0, 1, 0, SIDE as u8, SIDE as u8, 0, 0, 1, 0, 32, 0];
    out.extend_from_slice(&(png.len() as u32).to_le_bytes());
    out.extend_from_slice(&22u32.to_le_bytes());
    out.extend_from_slice(&png);
    out
}

fn signed_icns() -> Vec<u8> {
    let png = signed_png();
    let mut out = b"icns".to_vec();
    out.extend_from_slice(&(png.len() as u32 + 16).to_be_bytes());
    out.extend_from_slice(b"ic07");
    out.extend_from_slice(&(png.len() as u32 + 8).to_be_bytes());
    out.extend_from_slice(&png);
    out
}

fn signed() -> [(&'static str, Vec<u8>); 7] {
    [
        ("PNG", signed_png()),
        ("APNG", signed_apng()),
        ("TIFF", signed_tiff(1)),
        ("multi-page TIFF", signed_tiff(2)),
        ("SVG", signed_svg()),
        ("ICO", signed_ico()),
        ("ICNS", signed_icns()),
    ]
}

fn allowed() -> OptimizationPolicy {
    OptimizationPolicy {
        unsigned_copies: true,
        ..Default::default()
    }
}

fn skipped(data: &[u8], policy: &OptimizationPolicy) -> Option<ReasonCode> {
    match optimize(data, policy, &AtomicBool::new(false)).outcome {
        OptimizeOutcome::Skipped(skipped) => Some(skipped.reason),
        OptimizeOutcome::Optimized(_) => None,
    }
}

fn optimized(name: &str, data: &[u8], policy: &OptimizationPolicy) -> Optimized {
    match optimize(data, policy, &AtomicBool::new(false)).outcome {
        OptimizeOutcome::Optimized(optimized) => optimized,
        OptimizeOutcome::Skipped(skipped) => panic!("{name}: {skipped:?}"),
    }
}

fn omitted_check(checks: &[svelpix_core::optimize::ValidationCheck]) -> Option<CheckStatus> {
    checks
        .iter()
        .find(|check| check.id == "content_credentials_omitted")
        .map(|check| check.status)
}

#[test]
fn signed_pictures_are_skipped_by_default() {
    for (name, data) in signed() {
        let default = OptimizationPolicy::default();
        assert_eq!(
            inspect_for_optimization(&data, &default).capability.reason,
            Some(ReasonCode::ContentCredentials),
            "{name}"
        );
        assert_eq!(
            skipped(&data, &default),
            Some(ReasonCode::ContentCredentials),
            "{name}"
        );
        // Removing metadata or the location is not a permission either.
        for policy in [
            OptimizationPolicy {
                strip_metadata: true,
                ..default
            },
            OptimizationPolicy {
                strip_location: true,
                ..default
            },
        ] {
            assert_eq!(
                skipped(&data, &policy),
                Some(ReasonCode::ContentCredentials),
                "{name}"
            );
        }
    }
}

#[test]
fn unsigned_copies_leave_the_credential_out() {
    for (name, data) in signed() {
        for strip_metadata in [false, true] {
            let policy = OptimizationPolicy {
                strip_metadata,
                ..allowed()
            };
            let copy = optimized(name, &data, &policy);
            assert!(!marked(&copy.bytes), "{name}");
            assert_eq!(
                omitted_check(&copy.validation.checks),
                Some(CheckStatus::Passed),
                "{name}"
            );
            assert_eq!(
                inspect_for_optimization(&copy.bytes, &OptimizationPolicy::default())
                    .capability
                    .reason
                    .filter(|reason| { *reason == ReasonCode::ContentCredentials }),
                None,
                "{name}"
            );

            let checked = validate(&data, &copy.bytes, &policy);
            assert!(checked.passed, "{name}: {:?}", checked.report);
            let refused = validate(&data, &copy.bytes, &OptimizationPolicy::default());
            assert_eq!(
                refused.reason,
                Some(ReasonCode::ContentCredentials),
                "{name}"
            );
        }
    }
}

/// A copy that kept the credential over rewritten data, as versions before
/// this rule wrote PNG, TIFF and SVG, is not a valid copy.
#[test]
fn a_copy_that_keeps_the_credential_is_refused() {
    let png = signed_png();
    let copy = optimized("PNG", &png, &allowed()).bytes;
    let mut kept = copy.clone();
    kept.splice(
        SIGNATURE.len() + 25..SIGNATURE.len() + 25,
        chunk(b"caBX", &manifest()),
    );
    let checked = validate(&png, &kept, &allowed());
    assert!(!checked.passed);
    assert_eq!(
        omitted_check(&checked.report.checks),
        Some(CheckStatus::Failed)
    );

    let svg = signed_svg();
    let mark = String::from_utf8_lossy(MARK);
    let copy = String::from_utf8(optimized("SVG", &svg, &allowed()).bytes).expect("UTF-8");
    let kept = copy.replace(
        "<metadata>",
        &format!("<metadata><c2pa:manifest>{mark}</c2pa:manifest>"),
    );
    assert_ne!(kept, copy);
    let checked = validate(&svg, kept.as_bytes(), &allowed());
    assert!(!checked.passed);
}

fn exported(
    data: &[u8],
    options: &ExportOptions,
    policy: &OptimizationPolicy,
) -> Result<Vec<u8>, ReasonCode> {
    match export(data, options, policy, &AtomicBool::new(false)).outcome {
        ExportOutcome::Exported(exported) => Ok(exported.bytes),
        ExportOutcome::Skipped(skipped) => Err(skipped.reason),
    }
}

#[test]
fn resizing_and_converting_follow_the_same_rule() {
    let resize = ExportOptions {
        max_width: 64,
        max_height: 64,
        ..ExportPreset::OriginalSize.options()
    };
    let to = |format| ExportOptions {
        always_convert: true,
        ..ExportOptions::conversion(format)
    };
    let cases = [
        ("resize PNG", signed_png(), resize),
        ("resize TIFF", signed_tiff(1), resize),
        ("PNG to JPEG XL", signed_png(), to(ExportFormat::Jxl)),
        ("PNG to WebP", signed_png(), to(ExportFormat::Webp)),
        ("PNG to ICO", signed_png(), to(ExportFormat::Ico)),
        ("PNG to ICNS", signed_png(), to(ExportFormat::Icns)),
        ("PNG to TIFF", signed_png(), to(ExportFormat::Tiff)),
        ("APNG to WebP", signed_apng(), to(ExportFormat::Webp)),
        ("TIFF to PNG", signed_tiff(1), to(ExportFormat::Png)),
        ("SVG to PNG", signed_svg(), to(ExportFormat::Png)),
    ];
    for (name, data, options) in cases {
        assert_eq!(
            exported(&data, &options, &OptimizationPolicy::default()),
            Err(ReasonCode::ContentCredentials),
            "{name}"
        );
        let copy = exported(&data, &options, &allowed());
        let copy = copy.unwrap_or_else(|reason| panic!("{name}: {reason:?}"));
        assert!(!marked(&copy), "{name}");
    }
}

/// A picture that is left as it is keeps its credential: nothing is written.
#[test]
fn a_signed_picture_that_saves_too_little_is_left_alone() {
    // No comment, so the copy is not skipped for being one.
    let unmarked = OptimizationPolicy {
        omit_comment: true,
        ..allowed()
    };
    let first = optimized("PNG", &signed_png(), &unmarked).bytes;
    let mut signed = first;
    signed.splice(
        SIGNATURE.len() + 25..SIGNATURE.len() + 25,
        chunk(b"caBX", b"tiny"),
    );
    assert_eq!(
        skipped(&signed, &unmarked),
        Some(ReasonCode::InsufficientSavings)
    );
}
