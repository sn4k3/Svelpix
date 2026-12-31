//! macOS icons. The files are read here by a reader of their own, so a mistake
//! in the writer's coding cannot hide behind the writer's decoder.

use std::sync::atomic::AtomicBool;

use svelpix_codecs::color::test_profiles::{gamma_curve, gray_profile};
use svelpix_codecs::lossless::{Metadata, png};
use svelpix_codecs::resize::{Samples, from8};
use svelpix_core::{
    ExportFormat, ExportOptions, ExportOutcome, Exported, ImageFormat, OptimizationPolicy,
    OptimizeOutcome, ReasonCode, export, formats, inspect::sniff_format, optimize,
};

/// Type and side in pixels of every picture entry, in file order.
const PICTURES: [(&str, u32); 10] = [
    ("is32", 16),
    ("ic11", 32),
    ("il32", 32),
    ("ic12", 64),
    ("ic07", 128),
    ("ic13", 256),
    ("ic08", 256),
    ("ic14", 512),
    ("ic09", 512),
    ("ic10", 1024),
];

type Pixel = [u8; 4];

struct Picture {
    kind: String,
    side: u32,
    pixels: Vec<Pixel>,
}

impl Picture {
    fn at(&self, x: u32, y: u32) -> Pixel {
        self.pixels[(y * self.side + x) as usize]
    }
}

fn big_endian(bytes: &[u8]) -> usize {
    u32::from_be_bytes(bytes.try_into().expect("four bytes")) as usize
}

/// Every element of the file, checking that the lengths add up to it.
fn elements(data: &[u8]) -> Vec<(String, &[u8])> {
    assert_eq!(&data[..4], b"icns");
    assert_eq!(big_endian(&data[4..8]), data.len());
    let mut at = 8;
    let mut elements = Vec::new();
    while at < data.len() {
        let length = big_endian(&data[at + 4..at + 8]);
        assert!(length >= 8);
        let kind = String::from_utf8(data[at..at + 4].to_vec()).expect("type");
        elements.push((kind, &data[at + 8..at + length]));
        at += length;
    }
    assert_eq!(at, data.len());
    elements
}

fn unpack(data: &[u8], side: u32) -> [Vec<u8>; 3] {
    let count = (side * side) as usize;
    let mut bytes = data.iter().copied();
    let mut next = || bytes.next().expect("colour data");
    let planes = std::array::from_fn(|_| {
        let mut plane = Vec::with_capacity(count);
        while plane.len() < count {
            let lead = next();
            if lead & 0x80 == 0 {
                (0..=lead).for_each(|_| plane.push(next()));
            } else {
                let value = next();
                plane.resize(plane.len() + usize::from(lead) - 125, value);
            }
        }
        assert_eq!(plane.len(), count);
        plane
    });
    // The closing zero byte that works around a macOS decoder.
    assert_eq!(bytes.collect::<Vec<_>>(), [0]);
    planes
}

fn decode_png(data: &[u8], side: u32) -> Vec<Pixel> {
    let mut reader = ::png::Decoder::new(std::io::Cursor::new(data))
        .read_info()
        .expect("PNG header");
    let mut pixels = vec![0; reader.output_buffer_size().expect("size")];
    let info = reader.next_frame(&mut pixels).expect("PNG pixels");
    assert_eq!((info.width, info.height), (side, side));
    assert_eq!(info.color_type, ::png::ColorType::Rgba);
    assert_eq!(info.bit_depth, ::png::BitDepth::Eight);
    pixels.as_chunks::<4>().0.to_vec()
}

/// The pictures of an icon, with the mask of an RGB entry applied.
fn pictures(data: &[u8]) -> Vec<Picture> {
    let mut elements = elements(data).into_iter();
    let mut pictures = Vec::new();
    while let Some((kind, bytes)) = elements.next() {
        let side = PICTURES
            .iter()
            .find(|(of, _)| *of == kind)
            .unwrap_or_else(|| panic!("unexpected {kind}"))
            .1;
        let pixels = if kind == "is32" || kind == "il32" {
            let (mask, alpha) = elements.next().expect("mask");
            assert_eq!(mask, if side == 16 { "s8mk" } else { "l8mk" });
            assert_eq!(alpha.len(), (side * side) as usize);
            let [red, green, blue] = unpack(bytes, side);
            (0..alpha.len())
                .map(|at| [red[at], green[at], blue[at], alpha[at]])
                .collect()
        } else {
            decode_png(bytes, side)
        };
        pictures.push(Picture { kind, side, pixels });
    }
    pictures
}

fn kinds(data: &[u8]) -> Vec<String> {
    elements(data).into_iter().map(|(kind, _)| kind).collect()
}

/// Colour noise and runs, with transparent, half and opaque columns.
fn pattern(width: u32, height: u32) -> Vec<Pixel> {
    (0..height)
        .flat_map(|y| {
            (0..width).map(move |x| {
                let alpha = match 4 * x / width {
                    0 => 0,
                    1 => 127,
                    _ => 255,
                };
                let red = if y < height / 2 {
                    200
                } else {
                    (x * 7 + y * 13) as u8
                };
                [red, (x + y) as u8, 40, alpha]
            })
        })
        .collect()
}

fn source(width: u32, height: u32, pixels: &[Pixel], metadata: &Metadata) -> Vec<u8> {
    let samples = Samples {
        width,
        height,
        channels: 4,
        alpha: true,
        data: pixels.iter().flat_map(|pixel| pixel.map(from8)).collect(),
    };
    png::encode(&samples, 8, 0, metadata, None).expect("source PNG")
}

fn png_source(width: u32, height: u32) -> Vec<u8> {
    source(width, height, &pattern(width, height), &Metadata::default())
}

fn options() -> ExportOptions {
    ExportOptions::conversion(ExportFormat::Icns)
}

fn convert(data: &[u8], options: &ExportOptions, policy: &OptimizationPolicy) -> ExportOutcome {
    export(data, options, policy, &AtomicBool::new(false)).outcome
}

fn created(data: &[u8]) -> Exported {
    match convert(data, &options(), &OptimizationPolicy::default()) {
        ExportOutcome::Exported(copy) => copy,
        other => panic!("expected an icon: {other:?}"),
    }
}

fn refused(data: &[u8], options: &ExportOptions, policy: &OptimizationPolicy) -> ReasonCode {
    match convert(data, options, policy) {
        ExportOutcome::Skipped(skipped) => skipped.reason,
        ExportOutcome::Exported(_) => panic!("expected a skip"),
    }
}

#[test]
fn every_entry_has_its_type_length_order_and_pixels() {
    let original = pattern(1024, 1024);
    let copy = created(&source(1024, 1024, &original, &Metadata::default()));
    assert_eq!((copy.width, copy.height), (1024, 1024));
    assert!(copy.validation.all_required_passed());
    assert_eq!(
        kinds(&copy.bytes),
        [
            "is32", "s8mk", "ic11", "il32", "l8mk", "ic12", "ic07", "ic13", "ic08", "ic14", "ic09",
            "ic10"
        ]
    );
    let elements = elements(&copy.bytes);
    let data = |kind: &str| elements.iter().find(|(of, _)| of == kind).expect("entry").1;
    assert_eq!(data("s8mk").len(), 16 * 16);
    assert_eq!(data("l8mk").len(), 32 * 32);
    assert!(![16 * 16 * 3, 16 * 16 * 4].contains(&data("is32").len()));
    assert!(![32 * 32 * 3, 32 * 32 * 4].contains(&data("il32").len()));
    // One picture of each size, written to both entries of that size.
    assert_eq!(data("ic13"), data("ic08"));
    assert_eq!(data("ic14"), data("ic09"));

    let pictures = pictures(&copy.bytes);
    assert_eq!(
        pictures
            .iter()
            .map(|p| (p.kind.as_str(), p.side))
            .collect::<Vec<_>>(),
        PICTURES
    );
    // At the source's own size nothing is resampled.
    let largest = pictures.last().expect("largest");
    assert!(
        largest
            .pixels
            .iter()
            .zip(&original)
            .all(|(a, b)| a == b || (a[3] == 0 && b[3] == 0))
    );
    for picture in &pictures {
        let side = picture.side;
        assert_eq!(picture.at(0, side / 4)[3], 0, "{}", picture.kind);
        // The smallest sizes blend neighbouring columns a little.
        let half = picture.at(side * 3 / 8, side / 4)[3];
        assert!(half.abs_diff(127) <= 4, "{}: {half}", picture.kind);
        assert_eq!(picture.at(side - 1, side / 4)[3], 255, "{}", picture.kind);
    }
}

#[test]
fn a_picture_of_an_entry_size_is_kept_exactly_there() {
    for (side, kind) in [(16, "is32"), (32, "il32")] {
        let original = pattern(side, side);
        let copy = created(&source(side, side, &original, &Metadata::default()));
        let pictures = pictures(&copy.bytes);
        let same = pictures.iter().find(|p| p.kind == kind).expect("entry");
        for (at, (a, b)) in same.pixels.iter().zip(&original).enumerate() {
            assert!(
                a == b || (a[3] == 0 && b[3] == 0),
                "{kind} {at}: {a:?} {b:?}"
            );
        }
    }
}

#[test]
fn a_picture_that_is_not_square_is_centred_on_transparency() {
    let opaque: Vec<Pixel> = vec![[10, 200, 30, 255]; 600 * 300];
    let copy = created(&source(600, 300, &opaque, &Metadata::default()));
    for picture in pictures(&copy.bytes) {
        let side = picture.side;
        for y in 0..side {
            let inside = y >= side / 4 && y < side - side / 4;
            let expected = if inside {
                [10, 200, 30, 255]
            } else {
                [0, 0, 0, 0]
            };
            for x in [0, side / 2, side - 1] {
                assert_eq!(picture.at(x, y), expected, "{} {x},{y}", picture.kind);
            }
        }
    }
}

#[test]
fn a_small_picture_gets_only_the_sizes_it_can_fill() {
    for (long_side, expected) in [
        (16, &["is32", "s8mk"][..]),
        (31, &["is32", "s8mk"]),
        (32, &["is32", "s8mk", "ic11", "il32", "l8mk"]),
        (100, &["is32", "s8mk", "ic11", "il32", "l8mk", "ic12"]),
        (
            1023,
            &[
                "is32", "s8mk", "ic11", "il32", "l8mk", "ic12", "ic07", "ic13", "ic08", "ic14",
                "ic09",
            ],
        ),
    ] {
        let copy = created(&png_source(long_side, long_side / 2 + 1));
        assert_eq!(kinds(&copy.bytes), expected, "{long_side}");
        let largest = pictures(&copy.bytes).iter().map(|p| p.side).max();
        assert_eq!(largest, Some(u32::from(copy.width)), "{long_side}");
        assert!(u32::from(copy.width) <= long_side, "never enlarged");
    }
    for long_side in [1, 15] {
        assert_eq!(
            refused(
                &png_source(long_side, 1),
                &options(),
                &OptimizationPolicy::default()
            ),
            ReasonCode::UnsupportedOperation
        );
    }
}

/// The size rules shrink the icon, and nothing enlarges a picture.
#[test]
fn size_rules_limit_the_largest_entry() {
    let mut limited = options();
    limited.rules.long_edge = 128;
    let ExportOutcome::Exported(copy) = convert(
        &png_source(1024, 1024),
        &limited,
        &OptimizationPolicy::default(),
    ) else {
        panic!("expected an icon");
    };
    assert_eq!(copy.width, 128);
    assert_eq!(kinds(&copy.bytes).last().map(String::as_str), Some("ic07"));

    limited.rules.long_edge = 4096;
    let ExportOutcome::Exported(copy) = convert(
        &png_source(64, 64),
        &limited,
        &OptimizationPolicy::default(),
    ) else {
        panic!("expected an icon");
    };
    assert_eq!(copy.width, 64);
}

fn quarters_svg(side: u32) -> Vec<u8> {
    let half = side / 2;
    let rects: String = [
        (0, 0, "#f00"),
        (half, 0, "#0f0"),
        (0, half, "#00f"),
        (half, half, "#000"),
    ]
    .map(|(x, y, fill)| {
        format!("<rect x=\"{x}\" y=\"{y}\" width=\"{half}\" height=\"{half}\" fill=\"{fill}\"/>")
    })
    .concat();
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{side}\" height=\"{side}\">{rects}</svg>"
    )
    .into_bytes()
}

#[test]
fn an_svg_with_no_size_set_is_drawn_at_1024() {
    // Smaller and larger documents alike.
    for side in [24, 4000] {
        let copy = created(&quarters_svg(side));
        assert_eq!((copy.width, copy.height), (1024, 1024), "{side}");
        let pictures = pictures(&copy.bytes);
        assert_eq!(pictures.len(), PICTURES.len());
        for picture in pictures {
            let (near, far) = (picture.side / 4, picture.side - 1 - picture.side / 4);
            assert_eq!(picture.at(near, near), [255, 0, 0, 255], "{}", picture.kind);
            assert_eq!(picture.at(far, near), [0, 255, 0, 255], "{}", picture.kind);
            assert_eq!(picture.at(near, far), [0, 0, 255, 255], "{}", picture.kind);
            assert_eq!(picture.at(far, far), [0, 0, 0, 255], "{}", picture.kind);
        }
    }
    let mut sized = options();
    sized.rules.long_edge = 64;
    let ExportOutcome::Exported(copy) =
        convert(&quarters_svg(24), &sized, &OptimizationPolicy::default())
    else {
        panic!("expected an icon");
    };
    assert_eq!(copy.width, 64);
}

#[test]
fn a_colour_profile_is_rendered_into_the_pixels() {
    let metadata = Metadata {
        icc: Some(gray_profile(&gamma_curve(1.0))),
        ..Metadata::default()
    };
    let samples = Samples {
        width: 32,
        height: 32,
        channels: 2,
        alpha: true,
        data: [from8(128), from8(127)].repeat(32 * 32),
    };
    let data = png::encode(&samples, 8, 0, &metadata, None).expect("grayscale PNG");
    let copy = created(&data);
    assert!(
        copy.validation
            .checks
            .iter()
            .any(|check| check.id == "color_profile_converted")
    );
    for picture in pictures(&copy.bytes) {
        assert!(picture.pixels.iter().all(|p| *p == [188, 188, 188, 127]));
    }
    for (_, bytes) in elements(&copy.bytes) {
        assert!(!bytes.windows(4).any(|chunk| chunk == b"iCCP"));
    }
}

#[test]
fn metadata_is_removed_only_on_request() {
    let metadata = Metadata {
        exif: Some(svelpix_container::exif::orientation_only(6)[6..].to_vec()),
        xmp: Some(b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">private</x:xmpmeta>".to_vec()),
        ..Metadata::default()
    };
    let data = source(40, 20, &pattern(40, 20), &metadata);
    let kept = OptimizationPolicy {
        strip_metadata: false,
        ..Default::default()
    };
    assert_eq!(
        refused(&data, &options(), &kept),
        ReasonCode::UnsupportedMetadataLayout
    );
    let stripped = OptimizationPolicy {
        strip_metadata: true,
        ..Default::default()
    };
    let ExportOutcome::Exported(copy) = convert(&data, &options(), &stripped) else {
        panic!("expected an icon");
    };
    for word in [&b"private"[..], b"eXIf", b"iTXt"] {
        assert!(!copy.bytes.windows(word.len()).any(|chunk| chunk == word));
    }
    // The orientation is applied to the pixels: the columns are now rows.
    let pictures = pictures(&copy.bytes);
    let small = &pictures[0];
    assert_eq!(small.at(8, 0)[3], 0);
    assert_eq!(small.at(8, 15)[3], 255);
    assert_eq!(
        small.at(0, 8)[3],
        0,
        "transparent beside the upright picture"
    );
}

#[test]
fn icns_is_a_conversion_target_and_nothing_else() {
    let format = ExportFormat::Icns;
    assert!(format.supported() && format.is_icon() && format.always_lossless());
    assert!(format.supports_lossless() && format.supports_alpha());
    assert_eq!((format.id(), format.extension()), ("icns", "icns"));
    assert!(!ExportFormat::Auto.outputs().contains(&format));
    assert!(!ImageFormat::SWITCHABLE.contains(&ImageFormat::Icns));

    // An existing file stays unrecognized: it is not optimized or converted.
    let icon = created(&png_source(64, 64)).bytes;
    assert_eq!(sniff_format(&icon), ImageFormat::Unknown);
    let policy = OptimizationPolicy::default();
    assert!(matches!(
        optimize(&icon, &policy, &AtomicBool::new(false)).outcome,
        OptimizeOutcome::Skipped(s) if s.reason == ReasonCode::UnsupportedFormat
    ));
    for target in [ExportFormat::Icns, ExportFormat::Png, ExportFormat::Auto] {
        assert_eq!(
            refused(&icon, &ExportOptions::conversion(target), &policy),
            ReasonCode::UnsupportedFormat,
            "{target:?}"
        );
    }
}

#[test]
fn the_new_icon_can_be_previewed_and_damage_is_an_error() {
    let icon = created(&png_source(300, 300)).bytes;
    let limits = Default::default();
    let show =
        |data: &[u8]| formats::preview(ImageFormat::Icns, data, &limits, &AtomicBool::new(false));
    let preview = show(&icon).expect("preview");
    assert_eq!((preview.samples.width, preview.samples.height), (256, 256));
    for end in (0..icon.len()).step_by(97) {
        assert!(show(&icon[..end]).is_err(), "cut at {end}");
    }
    for at in (0..icon.len()).step_by(53) {
        let mut damaged = icon.clone();
        damaged[at] ^= 0xff;
        // Never a panic; the length of the file and of its entries is checked.
        let _ = show(&damaged);
    }
}

#[test]
fn animation_is_refused() {
    let mut bytes = Vec::new();
    {
        let mut writer =
            gif::Encoder::new(&mut bytes, 16, 16, &[0, 0, 0, 255, 255, 255]).expect("GIF writer");
        for color in [0, 1] {
            writer
                .write_frame(&gif::Frame {
                    width: 16,
                    height: 16,
                    delay: 10,
                    buffer: std::borrow::Cow::Owned(vec![color; 256]),
                    ..gif::Frame::default()
                })
                .expect("GIF frame");
        }
    }
    assert_eq!(
        refused(&bytes, &options(), &OptimizationPolicy::default()),
        ReasonCode::MultipleImagesUnsupported
    );
}
