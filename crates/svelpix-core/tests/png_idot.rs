//! Apple's `iDOT` chunk maps where the compressed image data of a PNG is
//! split. A rewritten picture must not carry it, and a copy that an earlier
//! version left with an outdated one is cleaned.

use std::sync::atomic::AtomicBool;

use svelpix_core::{
    CheckStatus, ExportOptions, ExportOutcome, ExportPreset, OptimizationPolicy, OptimizeOutcome,
    Optimized, ReasonCode, export, optimize, validate,
};

const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const SIDE: u32 = 128;

fn chunk(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = (body.len() as u32).to_be_bytes().to_vec();
    out.extend_from_slice(kind);
    out.extend_from_slice(body);
    out.extend_from_slice(&crc32fast::hash(&out[4..]).to_be_bytes());
    out
}

fn chunks(png: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let mut rest = png.strip_prefix(SIGNATURE).expect("PNG");
    let mut out = Vec::new();
    while !rest.is_empty() {
        let length = u32::from_be_bytes(rest[..4].try_into().expect("length")) as usize;
        out.push((rest[4..8].try_into().expect("type"), &rest[8..8 + length]));
        rest = &rest[length + 12..];
    }
    out
}

fn join<'a>(chunks: impl IntoIterator<Item = ([u8; 4], &'a [u8])>) -> Vec<u8> {
    let mut out = SIGNATURE.to_vec();
    for (kind, body) in chunks {
        out.extend(chunk(&kind, body));
    }
    out
}

fn kinds(png: &[u8]) -> Vec<[u8; 4]> {
    chunks(png).into_iter().map(|(kind, _)| kind).collect()
}

fn has_idot(png: &[u8]) -> bool {
    kinds(png).contains(b"iDOT")
}

/// Uncompressed RGBA with four bits of noise, so recompressing it saves much
/// and what is left stays well over the 4000 bytes where 40 are under 1 %.
fn plain(extra: bool) -> Vec<u8> {
    let mut seed = 1u32;
    let pixels: Vec<u8> = (0..SIDE * SIDE * 4)
        .map(|_| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 24) as u8 & 0x0f
        })
        .collect();
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, SIDE, SIDE);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_compression(png::Compression::NoCompression);
    if extra {
        encoder.set_pixel_dims(Some(png::PixelDimensions {
            xppu: 5669,
            yppu: 5669,
            unit: png::Unit::Meter,
        }));
        encoder
            .add_text_chunk("Author".into(), "Someone".into())
            .expect("text");
    }
    let mut writer = encoder.write_header().expect("header");
    writer.write_image_data(&pixels).expect("pixels");
    writer.finish().expect("finish");
    bytes
}

/// `png` with its image data in two `IDAT` chunks and an `iDOT` that points at
/// both, as Apple's tools write it.
fn apple(png: &[u8]) -> Vec<u8> {
    let all = chunks(png);
    let data: Vec<u8> = all
        .iter()
        .filter(|(kind, _)| kind == b"IDAT")
        .flat_map(|(_, body)| body.iter().copied())
        .collect();
    let (first, second) = data.split_at(data.len() / 2);
    let idot = idot(first.len());
    let mut out = SIGNATURE.to_vec();
    let mut written = false;
    for (kind, body) in all {
        if &kind != b"IDAT" {
            out.extend(chunk(&kind, body));
        } else if !written {
            out.extend(chunk(b"iDOT", &idot));
            out.extend(chunk(b"IDAT", first));
            out.extend(chunk(b"IDAT", second));
            written = true;
        }
    }
    out
}

/// Two segments: the first `IDAT` follows the 40 bytes of this chunk, the
/// second follows the first one.
fn idot(first: usize) -> Vec<u8> {
    let half = SIDE / 2;
    [2, 0, half, 40, half, half, 40 + first as u32 + 12]
        .into_iter()
        .flat_map(u32::to_be_bytes)
        .collect()
}

/// What an earlier version wrote: a recompressed copy that kept the `iDOT`.
fn outdated(copy: &[u8], source: &[u8]) -> Vec<u8> {
    let map = chunks(source)
        .into_iter()
        .find(|(kind, _)| kind == b"iDOT")
        .expect("iDOT");
    let mut all = chunks(copy);
    all.insert(1, map);
    join(all)
}

fn pixels(png: &[u8]) -> Vec<u8> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(png))
        .read_info()
        .expect("PNG");
    let mut pixels = vec![0; reader.output_buffer_size().expect("size")];
    reader.next_frame(&mut pixels).expect("pixels");
    pixels
}

fn run(data: &[u8], policy: &OptimizationPolicy) -> Result<Optimized, ReasonCode> {
    match optimize(data, policy, &AtomicBool::new(false)).outcome {
        OptimizeOutcome::Optimized(copy) => Ok(copy),
        OptimizeOutcome::Skipped(skipped) => Err(skipped.reason),
    }
}

fn copy(data: &[u8], policy: &OptimizationPolicy) -> Vec<u8> {
    run(data, policy).expect("optimized").bytes
}

fn stripping() -> OptimizationPolicy {
    OptimizationPolicy {
        strip_metadata: true,
        ..Default::default()
    }
}

#[test]
fn a_recompressed_picture_drops_the_idot() {
    let source = apple(&plain(true));
    assert!(has_idot(&source));
    for policy in [OptimizationPolicy::default(), stripping()] {
        let result = run(&source, &policy).expect("optimized");
        assert!(!has_idot(&result.bytes));
        assert_eq!(pixels(&result.bytes), pixels(&source));
        assert!(kinds(&result.bytes).contains(b"pHYs"));
        assert_eq!(
            chunks(&result.bytes)
                .iter()
                .any(|(_, body)| body.starts_with(b"Author\0")),
            !policy.strip_metadata
        );
        assert!(
            result
                .validation
                .checks
                .iter()
                .all(|check| check.status != CheckStatus::Failed)
        );
        assert!(validate(&source, &result.bytes, &policy).passed);
        assert_eq!(
            run(&result.bytes, &policy),
            Err(ReasonCode::AlreadyOptimized)
        );
    }

    let unmarked = OptimizationPolicy {
        omit_comment: true,
        ..Default::default()
    };
    let first = copy(&source, &unmarked);
    assert!(!has_idot(&first));
    assert_eq!(run(&first, &unmarked), Err(ReasonCode::InsufficientSavings));
}

#[test]
fn a_candidate_may_keep_an_idot_only_with_the_same_image_data() {
    let source = apple(&plain(false));
    let policy = OptimizationPolicy::default();
    let chunks_equal = |candidate: &[u8]| {
        validate(&source, candidate, &policy)
            .report
            .checks
            .iter()
            .find(|check| check.id == "retained_chunks_byte_exact")
            .expect("check")
            .status
    };
    assert_eq!(chunks_equal(&source), CheckStatus::Passed);
    let recompressed = copy(&source, &policy);
    assert_eq!(chunks_equal(&recompressed), CheckStatus::Passed);
    assert_eq!(
        chunks_equal(&outdated(&recompressed, &source)),
        CheckStatus::Failed
    );
}

#[test]
fn an_outdated_idot_is_cleaned_once() {
    let source = apple(&plain(true));
    for policy in [OptimizationPolicy::default(), stripping()] {
        let clean = copy(&source, &policy);
        let stale = outdated(&clean, &source);
        assert!(clean.len() > 4000, "40 bytes must be under the 1 % minimum");
        // The stamp does not make it "already optimized", and 40 bytes count.
        let result = run(&stale, &policy).expect("cleaned");
        assert_eq!(result.bytes, clean);
        assert!(validate(&stale, &result.bytes, &policy).passed);
        assert_eq!(
            run(&result.bytes, &policy),
            Err(ReasonCode::AlreadyOptimized)
        );
    }

    let unmarked = OptimizationPolicy {
        omit_comment: true,
        ..Default::default()
    };
    let clean = copy(&source, &unmarked);
    assert_eq!(copy(&outdated(&clean, &source), &unmarked), clean);

    // Asking to improve earlier copies cleans it too.
    let again = OptimizationPolicy {
        reoptimize_copies: true,
        ..Default::default()
    };
    let clean = copy(&source, &again);
    assert_eq!(copy(&outdated(&clean, &source), &again), clean);
    assert_eq!(run(&clean, &again), Err(ReasonCode::AlreadyOptimized));
}

#[test]
fn a_true_idot_is_left_alone() {
    let policy = OptimizationPolicy::default();
    let stamped = copy(&plain(false), &policy);
    let stamp = chunks(&stamped)
        .into_iter()
        .find(|(kind, _)| kind == b"tEXt")
        .expect("stamp");
    let source = apple(&plain(false));
    let mut all = chunks(&source);
    all.insert(all.len() - 1, stamp);
    assert_eq!(run(&join(all), &policy), Err(ReasonCode::AlreadyOptimized));

    // Image data that cannot shrink: dropping 40 bytes is not worth a copy.
    let dense = apple(&copy(
        &plain(false),
        &OptimizationPolicy {
            omit_comment: true,
            ..Default::default()
        },
    ));
    let unmarked = OptimizationPolicy {
        omit_comment: true,
        ..Default::default()
    };
    assert_eq!(run(&dense, &unmarked), Err(ReasonCode::InsufficientSavings));
}

#[test]
fn icon_pictures_drop_the_idot() {
    let picture = apple(&plain(false));

    let mut icns = b"icns\0\0\0\0ic07".to_vec();
    icns.extend((picture.len() as u32 + 8).to_be_bytes());
    icns.extend(&picture);
    let length = (icns.len() as u32).to_be_bytes();
    icns[4..8].copy_from_slice(&length);

    let mut ico = vec![0, 0, 1, 0, 1, 0, SIDE as u8, SIDE as u8, 0, 0, 1, 0, 32, 0];
    ico.extend((picture.len() as u32).to_le_bytes());
    ico.extend(22u32.to_le_bytes());
    ico.extend(&picture);

    for (source, header) in [(icns, 16), (ico, 22)] {
        let policy = OptimizationPolicy::default();
        let result = run(&source, &policy).expect("optimized");
        let entry = &result.bytes[header..];
        assert!(!has_idot(entry));
        assert_eq!(pixels(entry), pixels(&picture));
        assert!(validate(&source, &result.bytes, &policy).passed);
        assert_eq!(
            run(&result.bytes, &policy),
            Err(ReasonCode::InsufficientSavings)
        );
    }
}

#[test]
fn animated_and_resized_pictures_drop_the_idot() {
    let mut animation = Vec::new();
    let mut encoder = png::Encoder::new(&mut animation, SIDE, SIDE);
    encoder.set_compression(png::Compression::NoCompression);
    encoder.set_animated(1, 0).expect("animation");
    let mut writer = encoder.write_header().expect("header");
    writer
        .write_image_data(&vec![7; (SIDE * SIDE) as usize])
        .expect("frame");
    writer.finish().expect("finish");
    let mut all = chunks(&animation);
    let map = idot(0);
    all.insert(1, (*b"iDOT", &map));
    let result = copy(&join(all), &OptimizationPolicy::default());
    assert!(kinds(&result).contains(b"acTL"));
    assert!(!has_idot(&result));

    let options = ExportOptions {
        max_width: 32,
        max_height: 32,
        ..ExportPreset::OriginalSize.options()
    };
    let resized = export(
        &apple(&plain(false)),
        &options,
        &OptimizationPolicy::default(),
        &AtomicBool::new(false),
    );
    let ExportOutcome::Exported(resized) = resized.outcome else {
        panic!("{:?}", resized.outcome);
    };
    assert_eq!(resized.width, 32);
    assert!(!has_idot(&resized.bytes));
}
