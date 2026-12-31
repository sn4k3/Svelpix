//! Lossless optimization of existing macOS icons. The files are built and read
//! here by code of their own, so a mistake in the engine's container code
//! cannot hide behind the same code reading it back.

use std::sync::atomic::AtomicBool;

use svelpix_codecs::resize::{Samples, from8, to8};
use svelpix_core::{
    ExportFormat, ExportOptions, ExportOutcome, ImageFormat, OptimizationPolicy, OptimizeOutcome,
    ReasonCode, export, formats, inspect, inspect::sniff_format, optimize, validate,
};

fn be32(bytes: &[u8]) -> usize {
    u32::from_be_bytes(bytes.try_into().expect("four bytes")) as usize
}

fn element(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = kind.to_vec();
    out.extend_from_slice(&((data.len() + 8) as u32).to_be_bytes());
    out.extend_from_slice(data);
    out
}

fn container(body: &[u8]) -> Vec<u8> {
    element(b"icns", body)
}

type Entries<'a> = Vec<(&'a [u8; 4], Vec<u8>)>;

fn icon(entries: &Entries<'_>) -> Vec<u8> {
    let body: Vec<u8> = entries
        .iter()
        .flat_map(|(kind, data)| element(kind, data))
        .collect();
    container(&body)
}

/// `icon` with a table of contents first.
fn with_toc(entries: &Entries<'_>) -> Vec<u8> {
    let toc: Vec<u8> = entries
        .iter()
        .flat_map(|(kind, data)| {
            let length = ((data.len() + 8) as u32).to_be_bytes();
            kind.iter().copied().chain(length)
        })
        .collect();
    let mut all: Entries<'_> = vec![(b"TOC ", toc)];
    all.extend(entries.iter().map(|(kind, data)| (*kind, data.clone())));
    icon(&all)
}

/// Every element, checking that the lengths add up to the file.
fn elements(data: &[u8]) -> Vec<([u8; 4], &[u8])> {
    assert_eq!(&data[..4], b"icns");
    assert_eq!(be32(&data[4..8]), data.len());
    let mut at = 8;
    let mut elements = Vec::new();
    while at < data.len() {
        let length = be32(&data[at + 4..at + 8]);
        assert!(length >= 8);
        let kind = data[at..at + 4].try_into().expect("type");
        elements.push((kind, &data[at + 8..at + length]));
        at += length;
    }
    assert_eq!(at, data.len());
    elements
}

fn assert_toc_matches(data: &[u8]) {
    let elements = elements(data);
    assert_eq!(&elements[0].0, b"TOC ");
    let listed: Vec<([u8; 4], usize)> = elements[0]
        .1
        .as_chunks::<8>()
        .0
        .iter()
        .map(|row| (row[..4].try_into().expect("type"), be32(&row[4..])))
        .collect();
    let actual: Vec<([u8; 4], usize)> = elements[1..]
        .iter()
        .map(|(kind, data)| (*kind, data.len() + 8))
        .collect();
    assert_eq!(listed, actual);
}

fn picture(side: u32) -> Vec<u8> {
    (0..side * side)
        .flat_map(|at| {
            let (x, y) = (at % side, at / side);
            let alpha = if x < side / 2 { 127 } else { 255 };
            [40 + (y % 5) as u8, 90, 200, alpha]
        })
        .collect()
}

/// An uncompressed PNG, so that recompressing it always saves bytes.
fn png(width: u32, height: u32, color: ::png::ColorType, depth: ::png::BitDepth) -> Vec<u8> {
    let channels = color.samples();
    let step = if depth == ::png::BitDepth::Sixteen {
        2
    } else {
        1
    };
    let pixels: Vec<u8> = (0..width as usize * height as usize * channels * step)
        .map(|at| (at / 64 % 7) as u8)
        .collect();
    let mut bytes = Vec::new();
    let mut encoder = ::png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(color);
    encoder.set_depth(depth);
    encoder.set_compression(::png::Compression::NoCompression);
    let mut writer = encoder.write_header().expect("PNG header");
    writer.write_image_data(&pixels).expect("PNG pixels");
    writer.finish().expect("finish PNG");
    bytes
}

fn rgba(side: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = ::png::Encoder::new(&mut bytes, side, side);
    encoder.set_color(::png::ColorType::Rgba);
    encoder.set_compression(::png::Compression::NoCompression);
    let mut writer = encoder.write_header().expect("PNG header");
    writer.write_image_data(&picture(side)).expect("PNG pixels");
    writer.finish().expect("finish PNG");
    bytes
}

fn decoded(data: &[u8]) -> (::png::ColorType, ::png::BitDepth, u32, u32, Vec<u8>) {
    let mut reader = ::png::Decoder::new(std::io::Cursor::new(data))
        .read_info()
        .expect("PNG");
    let mut pixels = vec![0; reader.output_buffer_size().expect("size")];
    let info = reader.next_frame(&mut pixels).expect("pixels");
    pixels.truncate(info.buffer_size());
    (
        info.color_type,
        info.bit_depth,
        info.width,
        info.height,
        pixels,
    )
}

fn chunk(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = (body.len() as u32).to_be_bytes().to_vec();
    out.extend_from_slice(kind);
    out.extend_from_slice(body);
    out.extend_from_slice(&crc32fast::hash(&out[4..]).to_be_bytes());
    out
}

/// `png` with `extra` right after its header.
fn with_chunk(mut png: Vec<u8>, extra: &[u8]) -> Vec<u8> {
    png.splice(33..33, extra.iter().copied());
    png
}

/// Data that only looks like JPEG 2000: it must never be decoded.
fn jp2(boxes: &[u8]) -> Vec<u8> {
    let mut out = b"\0\0\0\x0cjP  \r\n\x87\n".to_vec();
    out.extend_from_slice(boxes);
    out
}

fn jp2_box(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
    out.extend_from_slice(kind);
    out.extend_from_slice(body);
    out
}

const XMP_UUID: [u8; 16] = [
    0xbe, 0x7a, 0xcf, 0xcb, 0x97, 0xa9, 0x42, 0xe8, 0x9c, 0x71, 0x99, 0x94, 0x91, 0xe3, 0xaf, 0xac,
];

const XMP_GPS: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:exif="http://ns.adobe.com/exif/1.0/" exif:GPSLatitude="38,31.0N"/></rdf:RDF></x:xmpmeta>"#;

/// One entry of every kind that is copied, between PNG entries of several
/// layouts.
fn mixed() -> Entries<'static> {
    use ::png::{BitDepth, ColorType};
    let dark = icon(&vec![(b"ic07", rgba(128))]);
    let large = rgba(256);
    vec![
        (b"icp4", rgba(16)),
        (b"is32", vec![0x80, 7, 0x80, 8, 0x80, 9]),
        (b"s8mk", vec![128; 256]),
        (b"ICN#", vec![0x55; 256]),
        (b"ic04", [b"ARGB".as_slice(), &[1, 2, 3, 4]].concat()),
        (b"ic08", large.clone()),
        (b"ic13", large),
        (b"ic07", png(128, 128, ColorType::Rgb, BitDepth::Sixteen)),
        (
            b"ic12",
            png(64, 64, ColorType::GrayscaleAlpha, BitDepth::Eight),
        ),
        (b"ic09", jp2(&jp2_box(b"jp2c", &[0xff, 0x4f, 0xff, 0x51]))),
        (b"ic10", vec![0xff, 0x4f, 0xff, 0x51, 0, 1, 2, 3]),
        (&[0xfd, 0xd9, 0x2f, 0xa8], dark),
        (b"zzzz", rgba(48)),
        (b"name", b"app".to_vec()),
        (b"info", b"bplist00".to_vec()),
        (b"icnV", vec![0, 0, 0, 0]),
    ]
}

fn run(data: &[u8], policy: &OptimizationPolicy) -> OptimizeOutcome {
    optimize(data, policy, &AtomicBool::new(false)).outcome
}

fn optimized(data: &[u8], policy: &OptimizationPolicy) -> Vec<u8> {
    match run(data, policy) {
        OptimizeOutcome::Optimized(copy) => copy.bytes,
        other => panic!("expected a smaller icon: {other:?}"),
    }
}

fn skipped(data: &[u8], policy: &OptimizationPolicy) -> ReasonCode {
    match run(data, policy) {
        OptimizeOutcome::Skipped(skip) => skip.reason,
        other => panic!("expected a skip: {other:?}"),
    }
}

/// The PNG entries of the fixture, by index.
const PNGS: [usize; 5] = [0, 5, 6, 7, 8];

fn assert_optimized(source: &[u8], copy: &[u8], first: usize) {
    let (before, after) = (elements(source), elements(copy));
    assert_eq!(before.len(), after.len());
    for (index, ((kind, a), (to, b))) in before.iter().zip(&after).enumerate() {
        assert_eq!(kind, to, "entry order");
        if index < first {
            continue;
        }
        if PNGS.contains(&(index - first)) {
            assert!(b.len() < a.len(), "{kind:?} did not shrink");
            assert_eq!(decoded(a), decoded(b), "{kind:?}");
        } else {
            assert_eq!(a, b, "{kind:?} must be copied byte for byte");
        }
    }
}

#[test]
fn png_entries_shrink_and_everything_else_is_copied() {
    let source = icon(&mixed());
    let policy = OptimizationPolicy::default();
    assert_eq!(sniff_format(&source), ImageFormat::Icns);
    assert_eq!(
        inspect(&source, &policy.limits).dimensions,
        Some((256, 256))
    );
    let copy = optimized(&source, &policy);
    assert!(copy.len() < source.len());
    assert_optimized(&source, &copy, 0);
    assert!(elements(&copy).iter().all(|(kind, _)| kind != b"TOC "));
    let result = validate(&source, &copy, &policy);
    assert!(result.passed, "{result:?}");
    assert_eq!(result.pixel_exact, Some(true));
    // A second run has nothing left to do.
    assert_eq!(skipped(&copy, &policy), ReasonCode::InsufficientSavings);
}

#[test]
fn a_table_of_contents_is_rewritten_to_match() {
    let source = with_toc(&mixed());
    let policy = OptimizationPolicy::default();
    let copy = optimized(&source, &policy);
    assert_toc_matches(&copy);
    assert_optimized(&source, &copy, 1);
    assert!(validate(&source, &copy, &policy).passed);
    assert_eq!(skipped(&copy, &policy), ReasonCode::InsufficientSavings);
    // Wrong lengths in the original are corrected in the copy.
    let mut stale = source.clone();
    stale[16 + 4..16 + 8].copy_from_slice(&9u32.to_be_bytes());
    assert_toc_matches(&optimized(&stale, &policy));
}

#[test]
fn a_changed_copy_does_not_validate() {
    let source = with_toc(&mixed());
    let policy = OptimizationPolicy::default();
    let copy = optimized(&source, &policy);
    let reason = |candidate: &[u8]| validate(&source, candidate, &policy).reason;
    // The last byte is in the copied version entry.
    let mut opaque = copy.clone();
    *opaque.last_mut().expect("data") ^= 1;
    assert_eq!(
        reason(&opaque),
        Some(ReasonCode::MetadataIntegrityFailed),
        "copied entry"
    );
    let mut toc = copy.clone();
    toc[16 + 7] ^= 1;
    assert_eq!(
        reason(&toc),
        Some(ReasonCode::MetadataIntegrityFailed),
        "table of contents"
    );
    let mut entries = mixed();
    let mut pixels = picture(16);
    pixels[0] ^= 1;
    let samples = Samples {
        width: 16,
        height: 16,
        channels: 4,
        alpha: true,
        data: pixels.iter().map(|&v| from8(v)).collect(),
    };
    assert_eq!(to8(samples.data[0]), 41);
    entries[0].1 = svelpix_codecs::lossless::png::encode(&samples, 8, 2, &Default::default(), None)
        .expect("changed picture");
    assert_eq!(
        reason(&with_toc(&entries)),
        Some(ReasonCode::QualityThresholdNotMet),
        "pixels"
    );
    let mut dropped = mixed();
    dropped.pop();
    assert_eq!(
        reason(&with_toc(&dropped)),
        Some(ReasonCode::MetadataIntegrityFailed),
        "entry"
    );
}

#[test]
fn an_icon_with_nothing_to_shrink_is_left_alone() {
    let policy = OptimizationPolicy::default();
    let cancel = AtomicBool::new(false);
    for entries in [
        vec![(b"ic10", jp2(&[]))],
        vec![(b"is32", vec![0; 6]), (b"s8mk", vec![0; 256])],
    ] {
        let source = icon(&entries);
        let inspection = inspect(&source, &policy.limits);
        assert!(inspection.capability.optimize_same_format);
        assert_eq!(inspection.dimensions, None);
        assert_eq!(skipped(&source, &policy), ReasonCode::InsufficientSavings);
        let (reason, detail) =
            formats::preview(ImageFormat::Icns, &source, &policy.limits, &cancel)
                .expect_err("nothing to show");
        assert_eq!(reason, ReasonCode::UnsupportedOperation);
        assert!(detail.contains("JPEG 2000"), "{detail}");
    }
}

#[test]
fn the_preview_is_the_largest_png() {
    let source = icon(&mixed());
    let policy = OptimizationPolicy::default();
    let preview = formats::preview(
        ImageFormat::Icns,
        &source,
        &policy.limits,
        &AtomicBool::new(false),
    )
    .expect("preview");
    assert_eq!((preview.samples.width, preview.samples.height), (256, 256));
}

#[test]
fn conversion_from_an_icon_is_refused() {
    let source = icon(&mixed());
    for target in [ExportFormat::Png, ExportFormat::Icns, ExportFormat::Auto] {
        let outcome = export(
            &source,
            &ExportOptions::conversion(target),
            &OptimizationPolicy::default(),
            &AtomicBool::new(false),
        )
        .outcome;
        assert!(
            matches!(&outcome, ExportOutcome::Skipped(s) if s.reason == ReasonCode::MultipleImagesUnsupported),
            "{target:?}: {outcome:?}"
        );
    }
}

#[test]
fn a_disabled_format_is_skipped() {
    let mut policy = OptimizationPolicy::default();
    policy.formats.set(ImageFormat::Icns, false);
    assert_eq!(
        skipped(&icon(&mixed()), &policy),
        ReasonCode::FormatDisabled
    );
}

#[test]
fn metadata_is_removed_from_png_entries_only() {
    let text = with_chunk(rgba(32), &chunk(b"tEXt", b"Comment\0private"));
    let held = jp2(&jp2_box(b"xml ", b"<private/>"));
    let source = icon(&vec![(b"ic11", text), (b"ic09", held.clone())]);
    let keep = OptimizationPolicy {
        strip_metadata: false,
        ..Default::default()
    };
    let kept = optimized(&source, &keep);
    assert!(elements(&kept)[0].1.windows(7).any(|w| w == b"private"));
    let strip = OptimizationPolicy {
        strip_metadata: true,
        ..Default::default()
    };
    let copy = optimized(&source, &strip);
    assert!(!elements(&copy)[0].1.windows(7).any(|w| w == b"private"));
    assert_eq!(elements(&copy)[1].1, held);
    assert!(validate(&source, &copy, &strip).passed);
}

#[test]
fn a_location_is_removed_from_png_entries_or_the_icon_is_refused() {
    let mut body = b"GPSLatitude\0".to_vec();
    body.resize(4096, b'x');
    let located = with_chunk(rgba(32), &chunk(b"tEXt", &body));
    let policy = OptimizationPolicy {
        strip_location: true,
        strip_metadata: false,
        ..Default::default()
    };
    let gone = |data: &[u8]| !data.windows(11).any(|w| w == b"GPSLatitude");
    let source = icon(&vec![(b"ic11", located.clone()), (b"ic09", jp2(&[]))]);
    let copy = optimized(&source, &policy);
    assert!(gone(&copy));
    assert!(validate(&source, &copy, &policy).passed);

    // Entries that are only copied cannot lose their location.
    let xmp = [XMP_UUID.as_slice(), XMP_GPS.as_bytes()].concat();
    let variant = icon(&vec![(b"ic11", located.clone())]);
    let unreadable = jp2(&jp2_box(b"uuid", &[7; 32]));
    for (kind, data) in [
        (b"ic09", jp2(&jp2_box(b"uuid", &xmp))),
        (b"ic09", jp2(&jp2_box(b"xml ", XMP_GPS.as_bytes()))),
        (b"ic09", unreadable),
        (b"ic09", jp2(b"\0\0\0\x40jp2c")),
        (&[0xfd, 0xd9, 0x2f, 0xa8], variant),
        (b"slct", element(b"ic11", &located)),
        (b"sbtp", b"junk".to_vec()),
        (b"zzzz", located.clone()),
    ] {
        let source = icon(&vec![(b"ic12", rgba(64)), (kind, data)]);
        assert_eq!(
            skipped(&source, &policy),
            ReasonCode::UnsupportedMetadataLayout,
            "{kind:?}"
        );
        // Without the request they are copied as they are.
        let keep = OptimizationPolicy {
            strip_location: false,
            strip_metadata: false,
            ..Default::default()
        };
        let copy = optimized(&source, &keep);
        assert_eq!(elements(&copy)[1].1, elements(&source)[1].1);
    }
}

#[test]
fn hostile_files_are_refused_without_panic() {
    use ::png::{BitDepth, ColorType};
    let policy = OptimizationPolicy::default();
    let good = with_toc(&vec![(b"ic11", rgba(32)), (b"ic09", jp2(&[]))]);
    for end in 8..good.len() {
        let mut cut = good[..end].to_vec();
        // As it is, and with the header agreeing with the shorter file.
        assert_eq!(
            skipped(&cut, &policy),
            ReasonCode::InvalidContainer,
            "{end}"
        );
        cut[4..8].copy_from_slice(&(end as u32).to_be_bytes());
        let _ = run(&cut, &policy);
    }
    for at in (8..good.len()).step_by(3) {
        let mut damaged = good.clone();
        damaged[at] ^= 0xff;
        let _ = run(&damaged, &policy);
    }

    let mut trailing = good.clone();
    trailing.push(0);
    let length = |value: u32| {
        let mut data = icon(&vec![(b"ic11", rgba(32))]);
        data[12..16].copy_from_slice(&value.to_be_bytes());
        data
    };
    let mut crc = rgba(32);
    crc[29] ^= 1;
    let listed = |toc: Vec<u8>| icon(&vec![(b"TOC ", toc), (b"ic09", jp2(&[]))]);
    let side = |side: u32| {
        icon(&vec![(
            b"ic10",
            png(side, 1, ColorType::Grayscale, BitDepth::Eight),
        )])
    };
    let cases = [
        ("empty", container(&[]), ReasonCode::InvalidContainer),
        ("trailing", trailing, ReasonCode::UnknownAuxiliaryData),
        ("length 0", length(0), ReasonCode::InvalidContainer),
        ("length 7", length(7), ReasonCode::InvalidContainer),
        ("length max", length(u32::MAX), ReasonCode::InvalidContainer),
        (
            "half a header",
            container(b"ic11"),
            ReasonCode::InvalidContainer,
        ),
        (
            "wrong type in contents",
            listed(element(b"ic10", &[])[..8].to_vec()),
            ReasonCode::UnsupportedMetadataLayout,
        ),
        (
            "odd contents",
            listed(vec![0; 9]),
            ReasonCode::UnsupportedMetadataLayout,
        ),
        (
            "empty contents",
            listed(Vec::new()),
            ReasonCode::UnsupportedMetadataLayout,
        ),
        (
            "contents not first",
            icon(&vec![(b"ic09", jp2(&[])), (b"TOC ", Vec::new())]),
            ReasonCode::UnsupportedMetadataLayout,
        ),
        (
            "too many entries",
            icon(&(0..257).map(|_| (b"name", Vec::new())).collect()),
            ReasonCode::ResourceLimit,
        ),
        ("PNG too wide", side(1025), ReasonCode::ResourceLimit),
        (
            "too many pixels",
            icon(
                &(0..9)
                    .map(|_| {
                        (
                            b"ic10",
                            png(1024, 1024, ColorType::Grayscale, BitDepth::Eight),
                        )
                    })
                    .collect(),
            ),
            ReasonCode::ResourceLimit,
        ),
        (
            "damaged PNG",
            icon(&vec![(b"ic11", crc)]),
            ReasonCode::InvalidContainer,
        ),
        (
            "animated PNG",
            icon(&vec![(
                b"ic11",
                with_chunk(rgba(32), &chunk(b"acTL", &[0; 8])),
            )]),
            ReasonCode::MultipleImagesUnsupported,
        ),
        (
            "HDR PNG",
            icon(&vec![(
                b"ic11",
                with_chunk(rgba(32), &chunk(b"cICP", &[9, 16, 0, 1])),
            )]),
            ReasonCode::UnsupportedHdrVariant,
        ),
        (
            "unsafe chunk",
            icon(&vec![(
                b"ic11",
                with_chunk(rgba(32), &chunk(b"abCD", b"x")),
            )]),
            ReasonCode::UnknownAuxiliaryData,
        ),
    ];
    for (name, data, reason) in cases {
        assert_eq!(skipped(&data, &policy), reason, "{name}");
    }
    assert!(
        inspect(&side(1024), &policy.limits)
            .capability
            .reason
            .is_none()
    );
}
