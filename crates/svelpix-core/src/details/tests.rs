use std::sync::atomic::AtomicBool;

use svelpix_codecs::synthetic::photo_like;
use svelpix_codecs::{ChromaSampling, JpegEncodeParams, QuantTables, encode_jpeg};

use super::*;
use crate::export::{ExportFormat, ExportOptions, ExportOutcome, export};
use crate::policy::OptimizationPolicy;

/// Little-endian TIFF with a camera, an exposure and a location.
fn camera_tiff() -> Vec<u8> {
    let mut tiff = b"II*\0\x08\0\0\0".to_vec();
    let entry = |out: &mut Vec<u8>, tag: u16, kind: u16, count: u32, value: u32| {
        out.extend(tag.to_le_bytes());
        out.extend(kind.to_le_bytes());
        out.extend(count.to_le_bytes());
        out.extend(value.to_le_bytes());
    };
    // Directories: IFD0 at 8 (4 entries), EXIF at 62 (2), GPS at 92 (4);
    // values from 146.
    tiff.extend(4u16.to_le_bytes());
    entry(&mut tiff, 0x0110, 2, 8, 146);
    entry(&mut tiff, 0x0131, 2, 8, 154);
    entry(&mut tiff, 0x8769, 4, 1, 62);
    entry(&mut tiff, 0x8825, 4, 1, 92);
    tiff.extend([0; 4]);
    tiff.extend(2u16.to_le_bytes());
    entry(&mut tiff, 0x829A, 5, 1, 162);
    entry(&mut tiff, 0x9207, 3, 1, 5);
    tiff.extend([0; 4]);
    tiff.extend(4u16.to_le_bytes());
    entry(&mut tiff, 1, 2, 2, u32::from(b'N'));
    entry(&mut tiff, 2, 5, 3, 170);
    entry(&mut tiff, 3, 2, 2, u32::from(b'W'));
    entry(&mut tiff, 4, 5, 3, 194);
    tiff.extend([0; 4]);
    assert_eq!(tiff.len(), 146);
    tiff.extend(b"Camera1\0Writer1\0");
    let rationals = [
        [1u32, 250],
        [38, 1],
        [30, 1],
        [0, 1],
        [9, 1],
        [15, 1],
        [0, 1],
    ];
    tiff.extend(rationals.iter().flatten().flat_map(|n| n.to_le_bytes()));
    tiff
}

fn segment(marker: u8, body: &[u8]) -> Vec<u8> {
    let length = u16::try_from(body.len() + 2).expect("short segment");
    [&[0xFF, marker], &length.to_be_bytes()[..], body].concat()
}

const XMP: &str = r#"<?xpacket begin=""?><x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF
 xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about=""
 xmp:CreatorTool="Tool &amp; Co" xmp:Rating='5'><dc:subject><rdf:Bag><rdf:li>sea</rdf:li>
 <rdf:li>sun</rdf:li></rdf:Bag></dc:subject></rdf:Description></rdf:RDF></x:xmpmeta>"#;

fn jpeg() -> Vec<u8> {
    let encoded = encode_jpeg(
        &photo_like(64, 48),
        &JpegEncodeParams {
            quality: 80,
            sampling: ChromaSampling { h: 2, v: 2 },
            tables: QuantTables::AnnexK,
            progressive: false,
        },
    )
    .expect("encode");
    [
        &encoded[..2],
        &segment(0xE1, &[b"Exif\0\0", &camera_tiff()[..]].concat()),
        &segment(
            0xE1,
            &[b"http://ns.adobe.com/xap/1.0/\0", XMP.as_bytes()].concat(),
        ),
        &segment(0xFE, b"A comment"),
        &encoded[2..],
    ]
    .concat()
}

fn section<'a>(report: &'a Report, title: &str) -> &'a Section {
    report
        .sections
        .iter()
        .find(|s| s.title == title)
        .unwrap_or_else(|| panic!("no section {title}: {report:#?}"))
}

/// Every value with this label, as plain text.
fn values(section: &Section, label: &str) -> Vec<String> {
    let matches = |text: &Text| match text {
        Text::Key(key) => *key == label,
        Text::Raw(raw) => raw == label,
    };
    section
        .rows
        .iter()
        .filter(|r| matches(&r.label))
        .map(|r| match &r.value {
            Value::Text(Text::Key(key)) => (*key).to_owned(),
            Value::Text(Text::Raw(raw)) => raw.clone(),
            Value::Bytes(n) => n.to_string(),
            Value::Number { value, decimals } => format!("{value:.decimals$}"),
            Value::Location {
                latitude,
                longitude,
            } => format!("{latitude:.6}, {longitude:.6}"),
            other => format!("{other:?}"),
        })
        .collect()
}

#[test]
fn jpeg_report_covers_image_encoder_metadata_and_tables() {
    let data = jpeg();
    let report = describe(&data);
    let image = section(&report, "inspect-section-image");
    assert_eq!(values(image, "cli-inspect-dimensions"), ["64 × 48"]);
    assert_eq!(values(image, "inspect-aspect"), ["4:3"]);
    assert_eq!(values(image, "inspect-color"), ["YCbCr"]);
    let compression = section(&report, "inspect-section-compression");
    assert_eq!(values(compression, "cli-inspect-quality"), ["80"]);
    assert_eq!(values(compression, "inspect-subsampling"), ["4:2:0"]);
    assert_eq!(values(compression, "inspect-kind"), ["inspect-lossy"]);
    let encoder = section(&report, "inspect-section-encoder");
    assert_eq!(
        values(encoder, "inspect-software"),
        ["Writer1", "Tool & Co"]
    );
    assert_eq!(
        values(encoder, "inspect-huffman-tables"),
        ["inspect-tables-optimized"]
    );
    let text = section(&report, "inspect-section-text");
    assert_eq!(values(text, "COM"), ["A comment"]);
    let exif = section(&report, "inspect-section-exif");
    assert_eq!(values(exif, "Model"), ["Camera1"]);
    let camera = section(&report, "inspect-section-camera");
    assert_eq!(values(camera, "ExposureTime"), ["1/250 s"]);
    assert_eq!(values(camera, "MeteringMode"), ["5 (Multi-segment)"]);
    let gps = section(&report, "inspect-section-gps");
    assert_eq!(values(gps, "inspect-location"), ["38.500000, -9.250000"]);
    let xmp = section(&report, "inspect-section-xmp");
    assert_eq!(values(xmp, "dc:subject"), ["sea", "sun"]);
    assert_eq!(values(xmp, "xmp:Rating"), ["5"]);

    let quant = &section(&report, "inspect-section-quant").tables;
    assert_eq!(quant[0].label, Text::Key("inspect-table-luma"));
    assert_eq!(quant[0].values.len(), 64);
    assert!(quant.len() == 2 && quant[1].label == Text::Key("inspect-table-chroma"));
    assert!(section(&report, "inspect-section-huffman").tables.len() >= 4);

    // The structure accounts for every byte, in order.
    let mut end = 0;
    for part in &section(&report, "inspect-section-structure").rows {
        let Value::Part { offset, bytes } = part.value else {
            panic!("{part:?}");
        };
        assert_eq!(offset, end, "{part:?}");
        end = offset + bytes;
    }
    assert_eq!(end, data.len() as u64);
}

fn gif() -> Vec<u8> {
    let image = photo_like(64, 48);
    let pixel = |p: &[u8]| [p[0], p[1], p[2], 255].map(|v| u16::from(v) * 257);
    let samples = svelpix_codecs::Samples {
        width: 64,
        height: 48,
        channels: 4,
        alpha: true,
        data: image.pixels.chunks(3).flat_map(pixel).collect(),
    };
    svelpix_codecs::lossless::gif::Gif::encode_rgba(&samples).expect("encode")
}

/// The JPEG converted to every format this build can write.
fn converted() -> Vec<(ImageFormat, Vec<u8>)> {
    ExportFormat::ALL
        .into_iter()
        // Icons are described by their own module and tests.
        .filter(|f| !matches!(f, ExportFormat::Jpeg | ExportFormat::Ico) && f.supported())
        .map(|format| {
            if format == ExportFormat::Gif {
                return (ImageFormat::Gif, gif());
            }
            let options = ExportOptions {
                min_score: 50.,
                ..ExportOptions::conversion(format)
            };
            let result = export(
                &jpeg(),
                &options,
                &OptimizationPolicy {
                    // BMP cannot carry EXIF.
                    strip_metadata: format == ExportFormat::Bmp,
                    ..Default::default()
                },
                &AtomicBool::new(false),
            );
            match result.outcome {
                ExportOutcome::Exported(out) => (format.image_format(), out.bytes),
                other => panic!("{format:?}: {other:?}"),
            }
        })
        .collect()
}

#[test]
fn every_format_is_described() {
    for (format, data) in converted() {
        let report = describe(&data);
        assert_eq!(report.format, format);
        let image = section(&report, "inspect-section-image");
        assert_eq!(
            values(image, "cli-inspect-dimensions"),
            ["64 × 48"],
            "{format:?}"
        );
        // Colour AVIF copies are written with 10 bits.
        let depth = if format == ImageFormat::Avif {
            "10"
        } else {
            "8"
        };
        assert_eq!(values(image, "inspect-depth"), [depth], "{format:?}");
        let compression = section(&report, "inspect-section-compression");
        assert_eq!(values(compression, "inspect-method").len(), 1, "{format:?}");
        let coded = &values(compression, "inspect-coded-bytes")[0];
        assert!(coded.parse::<usize>().expect("bytes") <= data.len());
        assert!(
            !section(&report, "inspect-section-structure")
                .rows
                .is_empty()
        );
        // Formats that carry EXIF kept the camera model.
        if !matches!(format, ImageFormat::Gif | ImageFormat::Bmp) {
            let exif = section(&report, "inspect-section-exif");
            assert_eq!(values(exif, "Model"), ["Camera1"], "{format:?}");
        }
    }
}

#[test]
fn damaged_files_never_panic() {
    let mut samples = converted();
    samples.push((ImageFormat::Jpeg, jpeg()));
    for (_, data) in samples {
        // Only the readers: the engine's own parsers have their own tests.
        let read = |data: &[u8]| {
            let mut found = Found::default();
            let _ = match sniff_format(data) {
                ImageFormat::Jpeg => super::jpeg::read(data, &mut found),
                ImageFormat::Png => formats::png(data, &mut found),
                ImageFormat::Webp => formats::webp(data, &mut found),
                ImageFormat::Gif => formats::gif(data, &mut found),
                ImageFormat::Bmp => formats::bmp(data, &mut found),
                ImageFormat::Tiff => formats::tiff(data, &mut found),
                ImageFormat::Avif | ImageFormat::Heif => formats::bmff(data, &mut found),
                ImageFormat::Jxl => formats::jxl(data, &mut found),
                // These have their own modules and tests.
                ImageFormat::Svg
                | ImageFormat::Ico
                | ImageFormat::Tga
                | ImageFormat::Qoi
                | ImageFormat::Pnm
                | ImageFormat::Jp2
                | ImageFormat::Unknown => None,
            };
            found.exif.as_deref().map(exif::read);
            found.xmp.iter().for_each(|x| drop(text::xmp(x)));
            found.icc.as_deref().map(text::icc);
        };
        let step = (data.len() / 400).max(1);
        for end in (0..data.len()).step_by(step) {
            read(&data[..end]);
        }
        let mut damaged = data.clone();
        for at in 0..data.len().min(1500) {
            for value in [0x00, 0x01, 0x7F, 0xFF] {
                damaged[at] = value;
                read(&damaged);
            }
            damaged[at] = data[at];
        }
    }
}

#[test]
fn unknown_and_empty_data_still_give_a_report() {
    for data in [&b""[..], b"hello", b"<x:xmpmeta"] {
        let report = describe(data);
        assert_eq!(report.format, ImageFormat::Unknown);
        assert!(!report.sections.is_empty());
    }
    // Unfinished markup.
    for packet in ["<a b=", "<a b=\"", "<!--", "<a>é</a><", "a=b", "<a é='ü"] {
        text::xmp(packet.as_bytes());
    }
}

/// An ISO base media box.
fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let length = u32::try_from(body.len() + 8).expect("short box");
    [&length.to_be_bytes()[..], kind, body].concat()
}

/// Small files must not ask for endless work or memory. Each of these did.
#[test]
fn hostile_metadata_stays_cheap() {
    let count = 4000u16;
    let mut infos = vec![0; 4];
    infos.extend(count.to_be_bytes());
    // Every item has 65535 extents that take no bytes in the file.
    let mut places = vec![0; 6];
    places.extend(count.to_be_bytes());
    for id in 1..=count {
        let [high, low] = id.to_be_bytes();
        infos.extend(boxed(
            b"infe",
            &[&[2, 0, 0, 0, high, low, 0, 0], &b"Exif\0"[..]].concat(),
        ));
        places.extend([high, low, 0, 0, 0xFF, 0xFF]);
    }
    let meta = [vec![0; 4], boxed(b"iinf", &infos), boxed(b"iloc", &places)].concat();
    let avif = [boxed(b"ftyp", b"avif\0\0\0\0avif"), boxed(b"meta", &meta)].concat();
    let mut found = Found::default();
    formats::bmff(&avif, &mut found);
    assert!(!found.compression.is_empty());

    // Elements that are opened and never closed.
    let deep = "<rdf:li>x".repeat(300_000);
    assert!(text::xmp(deep.as_bytes()).is_empty());

    // Many compressed blocks share one budget.
    let mut found = Found::default();
    for _ in 0..100 {
        assert!(found.inflate(b"not zlib").is_none());
    }
    assert_eq!(found.inflated, MAX_METADATA);
}

#[test]
fn shots_name_the_camera_and_skip_unset_values() {
    // IFD0 with maker, model and the EXIF directory, which has the lens and
    // three numbers.
    let tiff = |make: &[u8], model: &[u8], iso: u16, aperture: (u32, u32), focal: (u32, u32)| {
        let lens = b"50mm F1.8\0";
        let (main, exif) = (8, 50);
        let values = exif + 2 + 4 * 12 + 4;
        let mut texts: Vec<u8> = Vec::new();
        let mut put = |bytes: &[u8]| {
            let at = values + texts.len() as u32;
            texts.extend(bytes);
            (bytes.len() as u32, at)
        };
        let (make, model, lens) = (put(make), put(model), put(lens));
        let mut ratio = |(a, b): (u32, u32)| put(&[a.to_le_bytes(), b.to_le_bytes()].concat()).1;
        let (aperture, focal) = (ratio(aperture), ratio(focal));
        let mut out = b"II*\0".to_vec();
        out.extend(u32::to_le_bytes(main));
        let mut directory = |entries: &[(u16, u16, u32, u32)]| {
            out.extend((entries.len() as u16).to_le_bytes());
            for (tag, kind, count, value) in entries {
                out.extend(tag.to_le_bytes());
                out.extend(kind.to_le_bytes());
                out.extend(count.to_le_bytes());
                out.extend(value.to_le_bytes());
            }
            out.extend([0; 4]);
        };
        directory(&[
            (0x010F, 2, make.0, make.1),
            (0x0110, 2, model.0, model.1),
            (0x8769, 4, 1, exif),
        ]);
        directory(&[
            (0x829D, 5, 1, aperture),
            (0x8827, 3, 1, iso.into()),
            (0x920A, 5, 1, focal),
            (0xA434, 2, lens.0, lens.1),
        ]);
        out.extend(texts);
        out
    };
    let some = |s: &str| Some(s.to_owned());
    let data = tiff(b"Maker\0", b"X-10\0", 100, (178, 100), (50, 1));
    assert_eq!(
        exif::shot(&data),
        Some(Shot {
            camera: some("Maker X-10"),
            lens: some("50mm F1.8"),
            iso: some("100"),
            aperture: some("1.8"),
            focal: some("50"),
        })
    );
    for cut in 0..data.len() {
        let _ = exif::shot(&data[..cut]);
    }
    // The maker is not repeated, and zero or 0/0 is no value.
    let data = tiff(b"NIKON CORPORATION\0", b"NIKON D850\0", 0, (0, 0), (0, 1));
    let shot = exif::shot(&data).expect("readable");
    assert_eq!(shot.camera, some("NIKON D850"));
    assert_eq!((shot.iso, shot.aperture, shot.focal), (None, None, None));
}
