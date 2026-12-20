//! Resized copies of every supported format stay in their own format, keep
//! their metadata and are verified against the resized image.

use std::sync::atomic::AtomicBool;

use svelpix_codecs::lossless::{avif::Avif, gif::Gif, jxl::Jxl, png::Png, tiff::Tiff, webp::Webp};
use svelpix_core::{
    ExportOptions, ExportOutcome, Exported, OptimizationPolicy, Profile, ReasonCode, ResizeRules,
    Skipped, export,
};

/// EXIF with orientation 6 (a quarter turn) and a camera model.
const EXIF: &[u8] =
    b"MM\0*\0\0\0\x08\0\x02\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\x01\x0f\0\x02\0\0\0\x04Cam\0\0\0\0\0";

fn options(long_edge: u32, min_score: f64) -> ExportOptions {
    ExportOptions::with_rules(
        ResizeRules {
            long_edge,
            ..ResizeRules::default()
        },
        min_score,
    )
}

fn run(
    data: &[u8],
    options: &ExportOptions,
    policy: &OptimizationPolicy,
) -> Result<Exported, Skipped> {
    match export(data, options, policy, &AtomicBool::new(false)).outcome {
        ExportOutcome::Exported(e) => Ok(e),
        ExportOutcome::Skipped(s) => Err(s),
    }
}

fn exported(data: &[u8], options: &ExportOptions) -> Exported {
    run(data, options, &OptimizationPolicy::default()).unwrap_or_else(|s| panic!("{s:?}"))
}

fn chunk(kind: &[u8; 4], bytes: &[u8]) -> Vec<u8> {
    let mut chunk = (bytes.len() as u32).to_be_bytes().to_vec();
    chunk.extend_from_slice(kind);
    chunk.extend_from_slice(bytes);
    chunk.extend_from_slice(&crc32fast::hash(&chunk[4..]).to_be_bytes());
    chunk
}

fn gradient(width: u32, height: u32, channels: usize) -> Vec<u8> {
    (0..width * height)
        .flat_map(|i| {
            let (x, y) = (i % width, i / width);
            let v = ((x * 4 + y * 2) % 256) as u8;
            [v, v / 2 + 40, 255 - v, if x < 4 { 0 } else { 255 }][..channels].to_vec()
        })
        .collect()
}

fn png_fixture(color: png::ColorType, depth: png::BitDepth, extra: &[Vec<u8>]) -> Vec<u8> {
    let mut data = Vec::new();
    let mut encoder = png::Encoder::new(&mut data, 64, 48);
    encoder.set_color(color);
    encoder.set_depth(depth);
    let mut writer = encoder.write_header().expect("header");
    let channels = color.samples();
    let mut pixels = gradient(64, 48, channels);
    if depth == png::BitDepth::Sixteen {
        pixels = pixels.iter().flat_map(|&v| [v, v ^ 0x5a]).collect();
    }
    writer.write_image_data(&pixels).expect("pixels");
    writer.finish().expect("end");
    data.splice(33..33, extra.concat());
    data
}

#[test]
fn png_is_resized_with_its_chunks_and_orientation() {
    let source = png_fixture(
        png::ColorType::Rgba,
        png::BitDepth::Eight,
        &[
            chunk(b"gAMA", &45_455_u32.to_be_bytes()),
            chunk(b"bKGD", &[0, 1, 0, 2, 0, 3]),
            chunk(b"tEXt", b"Comment\0a remark"),
            chunk(b"eXIf", EXIF),
        ],
    );
    // Orientation 6 shows the 64x48 image as 48x64: the long edge is the
    // stored width.
    let e = exported(&source, &options(32, 90.0));
    assert_eq!((e.width, e.height), (32, 24));
    let png = Png::parse(&e.bytes).expect("PNG");
    assert_eq!((png.width, png.height), (32, 24));
    assert_eq!(png.exif(), Some(EXIF));
    let text = |kind: &[u8]| e.bytes.windows(4).any(|w| w == kind);
    assert!(text(b"gAMA") && text(b"tEXt"));
    assert!(!text(b"bKGD"), "bKGD describes the old sample layout");
    let (samples, depth) = png.samples(1 << 30).expect("decode");
    assert_eq!((samples.channels, depth), (4, 8));
    assert!(
        e.validation
            .checks
            .iter()
            .any(|c| c.id == "decoded_pixels_exact")
    );

    let strip = OptimizationPolicy {
        strip_metadata: true,
        ..Default::default()
    };
    let stripped = run(&source, &options(32, 90.0), &strip).expect("stripped");
    let png = Png::parse(&stripped.bytes).expect("PNG");
    assert!(!stripped.bytes.windows(4).any(|w| w == b"tEXt"));
    let exif = png.exif().expect("orientation kept");
    assert_ne!(exif, EXIF);
    assert!(!exif.windows(3).any(|w| w == b"Cam"));
}

#[test]
fn sixteen_bit_png_keeps_its_depth() {
    let source = png_fixture(png::ColorType::Grayscale, png::BitDepth::Sixteen, &[]);
    let e = exported(&source, &options(16, 90.0));
    assert_eq!((e.width, e.height), (16, 12));
    let (_, depth) = Png::parse(&e.bytes)
        .and_then(|p| p.samples(1 << 30))
        .expect("decode");
    assert_eq!(depth, 16);
}

#[test]
fn webp_is_resized_lossless_and_lossy() {
    let rgba = gradient(64, 48, 4);
    let lossless = webp::Encoder::from_rgba(&rgba, 64, 48).encode_lossless();
    let e = exported(&lossless, &options(32, 90.0));
    let out = Webp::parse(&e.bytes).expect("WebP");
    assert_eq!((out.dimensions, out.lossless), ((32, 24), true));

    let rgb = gradient(64, 48, 3);
    let lossy = webp::Encoder::from_rgb(&rgb, 64, 48).encode(90.0);
    let e = exported(&lossy, &options(32, 60.0));
    let out = Webp::parse(&e.bytes).expect("WebP");
    assert_eq!((out.dimensions, out.lossless), ((32, 24), false));
    assert!(e.score >= 60.0);
    assert!(
        e.validation
            .checks
            .iter()
            .any(|c| c.id == "perceptual_fidelity")
    );
}

fn gif_fixture(frames: usize) -> Vec<u8> {
    let palette: Vec<u8> = (0..16u8)
        .flat_map(|i| [i * 16, 255 - i * 16, 128])
        .collect();
    let mut out = Vec::new();
    {
        let mut encoder = gif::Encoder::new(&mut out, 64, 64, &palette).expect("gif");
        for frame in 0..frames {
            let indices: Vec<u8> = (0..64 * 64)
                .map(|i| ((i % 64 / 4 + i / 64 / 8 + frame) % 16) as u8)
                .collect();
            let frame = gif::Frame {
                width: 64,
                height: 64,
                buffer: std::borrow::Cow::Owned(indices),
                ..Default::default()
            };
            encoder.write_frame(&frame).expect("frame");
        }
    }
    out
}

#[test]
fn gif_is_requantized_and_animations_are_refused() {
    let e = exported(&gif_fixture(1), &options(32, 50.0));
    let gif = Gif::parse(&e.bytes).expect("GIF");
    assert_eq!((gif.width, gif.height), (32, 32));
    assert!(e.score >= 50.0);

    let skipped = run(
        &gif_fixture(2),
        &options(32, 50.0),
        &OptimizationPolicy::default(),
    )
    .expect_err("animated");
    assert_eq!(skipped.reason, ReasonCode::UnsupportedOperation);
}

/// Little-endian 8-bit RGB TIFF, one uncompressed strip, with an
/// Orientation and a Software tag.
fn tiff_fixture(width: u16, height: u16) -> Vec<u8> {
    let pixels = gradient(u32::from(width), u32::from(height), 3);
    let entries: [(u16, u16, u32, u32); 10] = [
        (256, 3, 1, u32::from(width)),
        (257, 3, 1, u32::from(height)),
        (258, 3, 1, 8),
        (259, 3, 1, 1),
        (262, 3, 1, 2),
        (273, 4, 1, 0),
        (274, 3, 1, 1),
        (277, 3, 1, 3),
        (279, 4, 1, pixels.len() as u32),
        (305, 2, 4, u32::from_le_bytes(*b"Cam\0")),
    ];
    let ifd = 8u32;
    let data_offset = ifd + 2 + entries.len() as u32 * 12 + 4;
    let mut out = b"II*\0".to_vec();
    out.extend(ifd.to_le_bytes());
    out.extend((entries.len() as u16).to_le_bytes());
    for (tag, kind, count, value) in entries {
        out.extend(tag.to_le_bytes());
        out.extend(kind.to_le_bytes());
        out.extend(count.to_le_bytes());
        let value = if tag == 273 { data_offset } else { value };
        if kind == 3 {
            out.extend((value as u16).to_le_bytes());
            out.extend([0, 0]);
        } else {
            out.extend(value.to_le_bytes());
        }
    }
    out.extend([0; 4]);
    out.extend(pixels);
    out
}

#[test]
fn tiff_is_resized_with_its_tags() {
    let source = tiff_fixture(40, 30);
    Tiff::parse(&source).expect("fixture");
    let e = exported(&source, &options(20, 90.0));
    assert_eq!((e.width, e.height), (20, 15));
    let tiff = Tiff::parse(&e.bytes).expect("TIFF");
    assert_eq!(tiff.dimensions, (20, 15));
    assert_eq!(tiff.orientation(), Some(1));
    assert!(e.bytes.windows(3).any(|w| w == b"Cam"));
}

#[test]
fn avif_is_resized_with_its_exif() {
    let (w, h) = (64, 48);
    let pixels: Vec<_> = (0..w * h)
        .map(|i| {
            let v = ((i / w * 3 + i % w * 2) % 256) as u8;
            ravif::RGB8::new(v, v.saturating_add(12), v.saturating_sub(16))
        })
        .collect();
    let source = ravif::Encoder::new()
        .with_quality(100.0)
        .with_speed(10)
        .with_num_threads(Some(1))
        .with_exif(EXIF.to_vec())
        .encode_rgb(ravif::Img::new(&pixels, w, h))
        .expect("encode AVIF")
        .avif_file;
    let mut policy = OptimizationPolicy::default();
    policy.codecs.avif_speed = 10;
    let e = run(&source, &options(32, 60.0), &policy).unwrap_or_else(|s| panic!("{s:?}"));
    assert_eq!((e.width, e.height), (32, 24));
    let avif = Avif::parse(&e.bytes).expect("AVIF");
    assert_eq!(avif.dimensions, (32, 24));
    assert_eq!(avif.exif_tiff(), Some(EXIF));
    assert!(e.score >= 60.0);
}

fn jxl_fixture(quality: jxl_codec::Quality) -> Vec<u8> {
    let pixels: Vec<u16> = (0u16..48)
        .flat_map(|y| {
            (0u16..64).flat_map(move |x| {
                let v = 257 * ((x * 3 + y * 2) % 256);
                [v, v / 2 + 1000, 65535 - v, 65535]
            })
        })
        .collect();
    let image = jxl_codec::Image::new(
        64,
        48,
        jxl_codec::Channels::Rgba,
        jxl_codec::Samples::U16(&pixels),
    );
    jxl_codec::encode(
        &image,
        &jxl_codec::EncodeOptions {
            quality,
            effort: 1,
            ..Default::default()
        },
    )
    .expect("fixture")
}

#[test]
fn jxl_is_resized_exactly_when_lossless_and_scored_when_lossy() {
    let mut policy = OptimizationPolicy::default();
    policy.codecs.jxl_effort = Some(1);
    let lossless = jxl_fixture(jxl_codec::Quality::Lossless);
    let e = run(&lossless, &options(32, 90.0), &policy).unwrap_or_else(|s| panic!("{s:?}"));
    assert_eq!(Jxl::parse(&e.bytes).expect("JXL").dimensions, (32, 24));
    assert!(
        e.validation
            .checks
            .iter()
            .any(|c| c.id == "decoded_pixels_exact")
    );

    let lossy = jxl_fixture(jxl_codec::Quality::Distance(1.0));
    let e = run(&lossy, &options(32, 60.0), &policy).unwrap_or_else(|s| panic!("{s:?}"));
    assert_eq!(Jxl::parse(&e.bytes).expect("JXL").dimensions, (32, 24));
    assert!(e.score >= 60.0);
}

#[test]
fn a_lossless_profile_does_not_block_scored_formats() {
    let rgb = gradient(64, 48, 3);
    let lossy = webp::Encoder::from_rgb(&rgb, 64, 48).encode(90.0);
    let policy = OptimizationPolicy {
        profile: Profile::Lossless,
        ..Default::default()
    };
    let e = run(&lossy, &options(32, 60.0), &policy).unwrap_or_else(|s| panic!("{s:?}"));
    assert_eq!((e.width, e.height), (32, 24));
}

#[test]
fn heic_is_resized_through_the_system_codec() {
    use svelpix_codecs::lossless::heif::Heif;
    if let Err(error) = svelpix_syscodec::availability() {
        assert!(
            std::env::var_os("SVELPIX_REQUIRE_HEIC").is_none(),
            "{error}"
        );
        eprintln!("HEIC fixture skipped: {error}");
        return;
    }
    let pixels = svelpix_codecs::synthetic::photo_like(512, 384).pixels;
    let source = svelpix_syscodec::encode_heic(
        &svelpix_syscodec::RgbImage {
            width: 512,
            height: 384,
            pixels,
        },
        0.95,
        None,
    )
    .expect("HEIC fixture");
    let e = exported(&source, &options(256, 60.0));
    assert_eq!((e.width, e.height), (256, 192));
    let heif = Heif::parse(&e.bytes, false).expect("HEIF");
    assert_eq!(heif.dimensions, (256, 192));
    assert!(e.score >= 60.0);
}
