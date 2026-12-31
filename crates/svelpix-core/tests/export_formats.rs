//! Resized copies of every supported format stay in their own format, keep
//! their metadata and are verified against the resized image.

use std::sync::atomic::AtomicBool;

use svelpix_codecs::lossless::{
    Metadata, avif::Avif, bmp::Bmp, gif::Gif, jxl::Jxl, png::Png, tiff::Tiff, webp::Webp,
};
use svelpix_core::{
    CustomProfile, ExportFormat, ExportOptions, ExportOutcome, Exported, FormatQualities,
    FormatQuality, OptimizationPolicy, OptimizeOutcome, Profile, ReasonCode, ResizeRules, Sampling,
    Skipped, export, optimize,
};

/// EXIF with orientation 6 (a quarter turn) and a camera model.
const EXIF: &[u8] =
    b"MM\0*\0\0\0\x08\0\x02\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\x01\x0f\0\x02\0\0\0\x04Cam\0\0\0\0\0";

fn photo_samples() -> svelpix_codecs::Samples {
    let photo = svelpix_codecs::synthetic::photo_like(96, 64);
    svelpix_codecs::Samples {
        width: u32::from(photo.width),
        height: u32::from(photo.height),
        channels: 3,
        alpha: false,
        data: photo
            .pixels
            .into_iter()
            .map(svelpix_codecs::resize::from8)
            .collect(),
    }
}

fn conversion_options(format: ExportFormat) -> ExportOptions {
    ExportOptions {
        min_score: 70.0,
        ..ExportOptions::conversion(format)
    }
}

#[test]
fn all_conversion_targets_round_trip() {
    let photo = photo_samples();
    let png = svelpix_codecs::lossless::png::encode(&photo, 8, 0, &Metadata::default(), None)
        .expect("fixture");
    // GIF, HEIC and ICO have dedicated tests.
    for format in ExportFormat::ALL.into_iter().filter(|&f| {
        !matches!(
            f,
            ExportFormat::Heic | ExportFormat::Gif | ExportFormat::Ico
        )
    }) {
        let mut options = conversion_options(format);
        options.lossless = format.supports_lossless();
        let source = if format == ExportFormat::Png {
            exported(&png, &conversion_options(ExportFormat::Jpeg)).bytes
        } else {
            png.clone()
        };
        let result = exported(&source, &options);
        assert_eq!(
            svelpix_core::inspect::sniff_format(&result.bytes),
            format.image_format()
        );
        assert_eq!((result.width, result.height), (96, 64));
        assert!(result.validation.all_required_passed());
        if options.lossless {
            assert!(
                result
                    .validation
                    .checks
                    .iter()
                    .any(|c| c.id == "decoded_pixels_exact")
            );
            if format == ExportFormat::Png {
                let back = Png::parse(&result.bytes)
                    .expect("parse PNG")
                    .samples(64 << 20)
                    .expect("decode PNG")
                    .0;
                let jpeg = svelpix_codecs::decode_jpeg(&source).expect("decode source JPEG");
                assert_eq!(
                    back.metric_image().expect("RGB samples").pixels,
                    jpeg.pixels
                );
            }
        } else {
            assert!(result.score >= options.min_score);
        }
    }
    for format in [ExportFormat::Webp, ExportFormat::Jxl] {
        let result = exported(&png, &conversion_options(format));
        assert!(result.score >= 70.0);
        assert!(
            result
                .validation
                .checks
                .iter()
                .any(|c| c.id == "perceptual_fidelity")
        );
    }
}

#[test]
fn tiff_conversion_keeps_resized_samples_depth_and_metadata() {
    use svelpix_codecs::color::test_profiles::{gray_profile, srgb_curve};
    use svelpix_codecs::{Rect, resize_samples};

    let options = ExportOptions {
        max_width: 32,
        max_height: 32,
        ..conversion_options(ExportFormat::Tiff)
    };
    for (color, channels) in [
        (png::ColorType::Grayscale, 1),
        (png::ColorType::GrayscaleAlpha, 2),
        (png::ColorType::Rgb, 3),
        (png::ColorType::Rgba, 4),
    ] {
        for (png_depth, depth) in [(png::BitDepth::Eight, 8), (png::BitDepth::Sixteen, 16)] {
            let fixture = png_fixture(color, png_depth, &[]);
            let (source, _) = Png::parse(&fixture)
                .expect("parse fixture")
                .samples(64 << 20)
                .expect("fixture samples");
            let metadata = Metadata {
                icc: Some(if channels <= 2 {
                    gray_profile(&srgb_curve())
                } else {
                    phone_display_p3()
                }),
                exif: Some(EXIF.to_vec()),
                xmp: Some(b"<x:xmpmeta>TIFF conversion</x:xmpmeta>".to_vec()),
            };
            let png = svelpix_codecs::lossless::png::encode(&source, depth, 0, &metadata, None)
                .expect("PNG with metadata");
            let result = exported(&png, &options);
            assert!(result.validation.all_required_passed());
            assert!(
                result
                    .validation
                    .checks
                    .iter()
                    .any(|c| c.id == "decoded_pixels_exact")
            );
            let tiff = Tiff::parse(&result.bytes).expect("converted TIFF");
            let (back, stored_depth) = tiff.samples(64 << 20).expect("TIFF samples");
            assert_eq!(stored_depth, depth);
            assert_eq!(
                (back.width, back.height, back.channels, back.alpha),
                (24, 32, channels, source.alpha)
            );
            let crop = Rect {
                x: 0,
                y: 0,
                width: 64,
                height: 48,
            };
            let mut reference = resize_samples(&source, crop, 32, 24).expect("resize reference");
            reference.quantize(depth);
            let rotated: Vec<_> = (0..32)
                .flat_map(|y| (0..24).rev().map(move |x| (x * 32 + y) * channels))
                .flat_map(|i| reference.data[i..i + channels].iter().copied())
                .collect();
            assert_eq!(back.data, rotated);
            let carried = tiff.conversion_metadata(false).expect("TIFF metadata");
            assert_eq!(carried.icc, metadata.icc);
            assert_eq!(carried.xmp, metadata.xmp);
            assert!(
                carried
                    .exif
                    .expect("carried EXIF")
                    .windows(4)
                    .any(|value| value == b"Cam\0")
            );
            assert_eq!(tiff.orientation(), Some(1));
            assert!(
                !result
                    .bytes
                    .windows(11)
                    .any(|bytes| bytes == b"Exported by")
            );
        }
    }
}

#[test]
fn tiff_conversion_is_explicit_and_skips_tiff_sources_except_for_compositing() {
    assert!(ExportFormat::ALL.contains(&ExportFormat::Tiff));
    assert!(!ExportFormat::Auto.outputs().contains(&ExportFormat::Tiff));
    assert_eq!(ExportFormat::Tiff.outputs(), [ExportFormat::Tiff]);
    assert_eq!(ExportFormat::Tiff.extension(), "tif");

    let png = png_fixture(png::ColorType::Rgba, png::BitDepth::Eight, &[]);
    let options = conversion_options(ExportFormat::Tiff);
    let source = exported(&png, &options).bytes;
    let skipped = run(&source, &options, &OptimizationPolicy::default()).expect_err("same target");
    assert_eq!(skipped.reason, ReasonCode::ConversionSameFormat);

    let flattened = exported(
        &source,
        &ExportOptions {
            background: Some([255; 3]),
            ..options
        },
    );
    let tiff = Tiff::parse(&flattened.bytes).expect("flattened TIFF");
    let (samples, _) = tiff.samples(64 << 20).expect("flattened samples");
    assert!(!samples.alpha);
}

/// Start of frame of a JPEG: (progressive, luma sampling factors).
fn jpeg_frame(jpeg: &[u8]) -> (bool, u8) {
    let at = jpeg
        .windows(2)
        .position(|w| w[0] == 0xff && matches!(w[1], 0xc0..=0xc2))
        .expect("start of frame");
    (jpeg[at + 1] == 0xc2, jpeg[at + 11])
}

#[test]
fn conversion_follows_a_custom_profile() {
    let png = png_fixture(png::ColorType::Rgb, png::BitDepth::Eight, &[]);
    let options = |custom| ExportOptions {
        min_score: 50.0,
        always_convert: true,
        custom,
        ..ExportOptions::conversion(ExportFormat::Jpeg)
    };
    let default = exported(&png, &options(None));
    assert_eq!(jpeg_frame(&default.bytes).1, 0x11);

    let fixed = CustomProfile {
        quality: 60,
        min_score: 50,
        progressive: false,
        sampling: Sampling::HalfBoth,
        adaptive: false,
        ..CustomProfile::default()
    };
    let result = exported(&png, &options(Some(fixed)));
    assert_eq!((result.quality, result.candidates_evaluated), (60, 1));
    assert_eq!(jpeg_frame(&result.bytes), (false, 0x22));

    let adaptive = CustomProfile {
        quality: 90,
        min_quality: 70,
        adaptive: true,
        ..fixed
    };
    let result = exported(&png, &options(Some(adaptive)));
    assert!((70..=90).contains(&result.quality), "{}", result.quality);
    // A quality outside the format's range uses the nearest end.
    let result = exported(
        &png,
        &options(Some(CustomProfile {
            quality: 100,
            ..fixed
        })),
    );
    assert_eq!(result.quality, 95);
}

#[test]
fn jpeg_conversion_keeps_the_smaller_chroma_sampling() {
    // Detailed brightness with slowly changing colour, as in many photos.
    let mut smooth = photo_samples();
    for (i, pixel) in smooth.data.as_chunks_mut::<3>().0.iter_mut().enumerate() {
        let (y, tint) = (pixel[1] / 2 + 16_384, (i % 96) as u16 * 100);
        *pixel = [y + tint, y, y - tint];
    }
    let photo = svelpix_codecs::lossless::png::encode(&smooth, 8, 0, &Metadata::default(), None)
        .expect("fixture");
    let copy = |custom| {
        exported(
            &photo,
            &ExportOptions {
                custom,
                ..conversion_options(ExportFormat::Jpeg)
            },
        )
    };
    let with = |sampling| {
        copy(Some(CustomProfile {
            quality: 95,
            adaptive: true,
            progressive: true,
            sampling,
            ..CustomProfile::default()
        }))
    };
    let (chosen, full, half) = (copy(None), with(Sampling::Full), with(Sampling::HalfBoth));
    assert!(
        half.output_bytes < full.output_bytes,
        "fixture favours 4:2:0"
    );
    // Baseline is smaller here, but the custom profile asked for progressive.
    assert_eq!(jpeg_frame(&chosen.bytes), (false, 0x22));
    assert_eq!(jpeg_frame(&half.bytes), (true, 0x22));
    assert_eq!(chosen.progressive(), Some(false));
    assert_eq!(half.progressive(), Some(true));
    assert!(chosen.output_bytes < full.output_bytes);
    assert!(chosen.score >= 70.0);
    assert!(chosen.candidates_evaluated > full.candidates_evaluated);

    // One-pixel red and blue stripes do not survive halved colour.
    let mut stripes = photo_samples();
    for (i, pixel) in stripes.data.as_chunks_mut::<3>().0.iter_mut().enumerate() {
        *pixel = if i % 96 % 2 == 0 {
            [u16::MAX, 0, 0]
        } else {
            [0, 0, u16::MAX]
        };
    }
    let stripes = svelpix_codecs::lossless::png::encode(&stripes, 8, 0, &Metadata::default(), None)
        .expect("fixture");
    let options = ExportOptions {
        min_score: 60.0,
        ..conversion_options(ExportFormat::Jpeg)
    };
    let copy = exported(&stripes, &options);
    assert_eq!(jpeg_frame(&copy.bytes).1, 0x11);
}

#[test]
fn a_custom_profile_can_set_the_quality_of_one_format() {
    let png = png_fixture(png::ColorType::Rgb, png::BitDepth::Eight, &[]);
    let custom = CustomProfile {
        quality: 60,
        min_score: 50,
        format_qualities: FormatQualities {
            webp: Some(FormatQuality {
                quality: 72,
                min_quality: 40,
            }),
            ..FormatQualities::default()
        },
        ..CustomProfile::default()
    };
    let copy = |format, quality| {
        exported(
            &png,
            &ExportOptions {
                min_score: 50.0,
                always_convert: true,
                custom: Some(CustomProfile { quality, ..custom }),
                ..ExportOptions::conversion(format)
            },
        )
    };
    assert_eq!(copy(ExportFormat::Jpeg, 60).quality, 60);
    let webp = copy(ExportFormat::Webp, 100);
    assert_eq!(webp.quality, 72);

    let policy = OptimizationPolicy {
        profile: Profile::Custom(custom),
        ..OptimizationPolicy::default()
    };
    let result = optimize(&webp.bytes, &policy, &AtomicBool::new(false));
    let evaluated = match result.outcome {
        OptimizeOutcome::Optimized(o) => o.evaluated,
        OptimizeOutcome::Skipped(s) => s.evaluated,
    };
    let candidates: Vec<_> = evaluated.iter().map(|c| c.candidate).collect();
    assert!(
        matches!(
            candidates[..],
            [svelpix_core::optimize::Candidate::WebpReencode { quality: 72 }]
        ),
        "{candidates:?}"
    );
}

#[test]
fn bmp_conversion_keeps_rgba_at_eight_bits_per_channel() {
    use svelpix_codecs::resize::{from8, to8};
    use svelpix_codecs::{Rect, resize_samples};

    for (png_depth, depth) in [(png::BitDepth::Eight, 8), (png::BitDepth::Sixteen, 16)] {
        let png = png_fixture(png::ColorType::Rgba, png_depth, &[]);
        let (source, _) = Png::parse(&png)
            .expect("parse PNG fixture")
            .samples(64 << 20)
            .expect("decode samples");
        let options = ExportOptions {
            max_width: 31,
            max_height: 31,
            lossless: true,
            ..conversion_options(ExportFormat::Bmp)
        };
        let copy = exported(&png, &options);
        let bmp = Bmp::parse(&copy.bytes).expect("parse BMP");
        let back = bmp.samples(64 << 20).expect("decode samples");
        let crop = Rect {
            x: 0,
            y: 0,
            width: 64,
            height: 48,
        };
        let mut expected = resize_samples(&source, crop, 31, 23).expect("resize reference pixels");
        expected.quantize(depth);
        expected
            .data
            .iter_mut()
            .for_each(|sample| *sample = from8(to8(*sample)));
        assert_eq!(back, expected);
        assert!(copy.validation.all_required_passed());
        assert_eq!(
            svelpix_core::inspect::sniff_format(&copy.bytes),
            svelpix_core::ImageFormat::Bmp
        );
        let same = run(&copy.bytes, &options, &OptimizationPolicy::default())
            .expect_err("BMP to BMP is the same format");
        assert_eq!(same.reason, ReasonCode::ConversionSameFormat);
    }
}

#[test]
fn bmp_conversion_requires_stripping_exif_and_applies_orientation() {
    let jpeg = attach_camera_exif(&camera_jpeg(96, 64), EXIF);
    let options = conversion_options(ExportFormat::Bmp);
    let skipped =
        run(&jpeg, &options, &OptimizationPolicy::default()).expect_err("EXIF requires stripping");
    assert_eq!(skipped.reason, ReasonCode::UnsupportedMetadataLayout);
    let policy = OptimizationPolicy {
        strip_metadata: true,
        ..Default::default()
    };
    let copy = run(&jpeg, &options, &policy).expect("export with EXIF stripped");
    let back = Bmp::parse(&copy.bytes)
        .expect("parse BMP")
        .samples(64 << 20)
        .expect("decode samples");
    let raw = svelpix_codecs::decode_jpeg(&jpeg).expect("decode JPEG fixture");
    let rotated: Vec<_> = (0..96)
        .flat_map(|y| (0..64).rev().map(move |x| (x * 96 + y) * 3))
        .flat_map(|i| raw.pixels[i..i + 3].iter().copied())
        .map(svelpix_codecs::resize::from8)
        .collect();
    assert_eq!((back.width, back.height, back.alpha), (64, 96, false));
    assert_eq!(back.data, rotated);
}

#[test]
fn bmp_conversion_is_explicit_and_keeps_non_srgb_icc() {
    assert!(ExportFormat::ALL.contains(&ExportFormat::Bmp));
    assert!(!ExportFormat::Auto.outputs().contains(&ExportFormat::Bmp));
    assert_eq!(ExportFormat::Bmp.outputs(), [ExportFormat::Bmp]);
    assert_eq!(ExportFormat::Bmp.extension(), "bmp");

    let icc = phone_display_p3();
    let png = svelpix_codecs::lossless::png::encode(
        &photo_samples(),
        8,
        0,
        &Metadata {
            icc: Some(icc.clone()),
            ..Default::default()
        },
        None,
    )
    .expect("encode PNG with ICC");
    let copy = exported(&png, &conversion_options(ExportFormat::Bmp));
    let bmp = Bmp::parse(&copy.bytes).expect("parse BMP");
    assert_eq!(bmp.icc, Some(icc.as_slice()));
    assert_eq!(
        bmp.samples(64 << 20).expect("decode samples"),
        photo_samples()
    );
}

const CAMERA_MAKER_NOTE: &[u8] = b"CameraMaker\0\xff\0\x80";

fn camera_jpeg(width: u16, height: u16) -> Vec<u8> {
    svelpix_codecs::encode_jpeg(
        &svelpix_codecs::synthetic::photo_like(width, height),
        &svelpix_codecs::JpegEncodeParams {
            quality: 95,
            sampling: svelpix_codecs::ChromaSampling { h: 1, v: 1 },
            tables: svelpix_codecs::QuantTables::AnnexK,
            progressive: false,
        },
    )
    .expect("camera JPEG")
}

fn attach_camera_exif(jpeg: &[u8], exif: &[u8]) -> Vec<u8> {
    let len = u16::try_from(exif.len() + 8).expect("APP1 length");
    [
        &b"\xff\xd8\xff\xe1"[..],
        &len.to_be_bytes(),
        b"Exif\0\0",
        exif,
        &jpeg[2..],
    ]
    .concat()
}

/// Returns EXIF and the locations of the root and thumbnail next-IFD links.
fn camera_exif(big: bool, thumbnail: &[u8]) -> (Vec<u8>, usize, usize) {
    let short = |n: u16| {
        if big {
            n.to_be_bytes()
        } else {
            n.to_le_bytes()
        }
    };
    let long = |n: u32| {
        if big {
            n.to_be_bytes()
        } else {
            n.to_le_bytes()
        }
    };
    let mut exif = if big {
        b"MM\0*".to_vec()
    } else {
        b"II*\0".to_vec()
    };
    exif.extend([0; 4]);
    let thumbnail_offset = exif.len() as u32;
    exif.extend_from_slice(thumbnail);
    let mut ifd = |next, fields: &[(u16, u16, u32, &[u8])]| {
        let mut table = short(fields.len() as u16).to_vec();
        for &(tag, kind, count, value) in fields {
            table.extend(short(tag));
            table.extend(short(kind));
            table.extend(long(count));
            if value.len() > 4 {
                if !exif.len().is_multiple_of(2) {
                    exif.push(0);
                }
                table.extend(long(exif.len() as u32));
                exif.extend_from_slice(value);
            } else {
                table.extend_from_slice(value);
                table.resize(table.len() + 4 - value.len(), 0);
            }
        }
        if !exif.len().is_multiple_of(2) {
            exif.push(0);
        }
        let offset = exif.len() as u32;
        exif.extend(table);
        let link = exif.len();
        exif.extend(long(next));
        (offset, link)
    };
    let (ifd1, thumbnail_link) = ifd(
        0,
        &[
            (259, 3, 1, &short(6)),
            (513, 4, 1, &long(thumbnail_offset)),
            (514, 4, 1, &long(thumbnail.len() as u32)),
        ],
    );
    let (interop, _) = ifd(0, &[(1, 2, 4, b"R98\0")]);
    let (exif_ifd, _) = ifd(
        0,
        &[
            (33434, 5, 1, &[long(1), long(125)].concat()),
            (36867, 2, 20, b"2026:12:20 10:11:12\0"),
            (37500, 7, CAMERA_MAKER_NOTE.len() as u32, CAMERA_MAKER_NOTE),
            (40965, 13, 1, &long(interop)),
        ],
    );
    let (gps, _) = ifd(
        0,
        &[
            (0, 1, 4, &[2, 3, 0, 0]),
            (1, 2, 2, b"N\0"),
            (
                2,
                5,
                3,
                &[long(38), long(1), long(42), long(1), long(0), long(1)].concat(),
            ),
        ],
    );
    let (root, root_link) = ifd(
        ifd1,
        &[
            (271, 2, 8, b"Example\0"),
            (272, 2, 8, b"Model X\0"),
            (274, 3, 1, &short(6)),
            (282, 5, 1, &[long(300), long(1)].concat()),
            (283, 5, 1, &[long(300), long(1)].concat()),
            (296, 3, 1, &short(2)),
            (305, 2, 9, b"CameraOS\0"),
            (306, 2, 20, b"2026:12:20 10:11:12\0"),
            (531, 3, 1, &short(1)),
            (0x4746, 3, 1, &short(5)),
            (0x4749, 4, 1, &long(99)),
            (33432, 2, 8, b"Example\0"),
            (34665, 4, 1, &long(exif_ifd)),
            (34853, 4, 1, &long(gps)),
            (0x9c9b, 1, 6, b"X\0P\0\0\0"),
            (0xc4a5, 7, 8, b"PrintIM\0"),
        ],
    );
    exif[4..8].copy_from_slice(&long(root));
    (exif, root_link, thumbnail_link)
}

#[test]
fn tiff_converts_camera_exif_and_omits_the_thumbnail() {
    use std::collections::BTreeMap;

    let long = |value: &[u8]| u32::from_le_bytes(*value.first_chunk().expect("LONG")) as usize;
    let short = |value: &[u8]| u16::from_le_bytes(*value.first_chunk().expect("SHORT"));
    let jpeg = camera_jpeg(96, 64);
    let thumbnail = camera_jpeg(16, 12);
    let decoded = svelpix_codecs::decode_jpeg(&jpeg).expect("camera pixels");
    let options = conversion_options(ExportFormat::Tiff);
    for big in [false, true] {
        let (exif, _, _) = camera_exif(big, &thumbnail);
        let output = exported(&attach_camera_exif(&jpeg, &exif), &options);
        assert!(output.validation.all_required_passed());
        assert!(
            output
                .validation
                .checks
                .iter()
                .any(|c| c.id == "exif_thumbnail_dropped")
        );
        let tiff = Tiff::parse_conversion_output(&output.bytes).expect("camera TIFF");
        assert_eq!(tiff.orientation(), Some(1));
        let (samples, depth) = tiff.samples(64 << 20).expect("TIFF pixels");
        assert_eq!(
            (samples.width, samples.height, samples.channels, depth),
            (64, 96, 3, 8)
        );
        for (i, pixel) in samples.data.as_chunks::<3>().0.iter().enumerate() {
            let source = ((63 - i % 64) * 96 + i / 64) * 3;
            let expected =
                std::array::from_fn(|c| svelpix_codecs::resize::from8(decoded.pixels[source + c]));
            assert_eq!(*pixel, expected);
        }

        let bytes = &output.bytes;
        let directory = |offset: usize| {
            let count = usize::from(short(&bytes[offset..]));
            let end = offset + 2 + count * 12;
            assert_eq!(long(&bytes[end..]), 0, "no next IFD");
            bytes[offset + 2..end]
                .as_chunks::<12>()
                .0
                .iter()
                .map(|field| {
                    let width = match short(&field[2..]) {
                        1 | 2 | 7 => 1,
                        3 => 2,
                        4 | 13 => 4,
                        5 => 8,
                        kind => panic!("unexpected field type {kind}"),
                    };
                    let size = width * long(&field[4..]);
                    let value = if size <= 4 {
                        &field[8..8 + size]
                    } else {
                        let start = long(&field[8..]);
                        &bytes[start..start + size]
                    };
                    (short(field), value)
                })
                .collect::<BTreeMap<_, _>>()
        };
        let root = directory(long(&bytes[4..]));
        assert_eq!(root[&271], b"Example\0");
        assert_eq!(root[&272], b"Model X\0");
        assert_eq!(root[&0xc4a5], b"PrintIM\0");
        assert_eq!(root[&0x9c9b], b"X\0P\0\0\0");
        assert_eq!(long(root[&0x4749]), 99);
        for tag in [513, 514, 531] {
            assert!(!root.contains_key(&tag));
        }
        let exif = directory(long(root[&34665]));
        assert_eq!(exif[&37500], CAMERA_MAKER_NOTE);
        assert_eq!((long(exif[&33434]), long(&exif[&33434][4..])), (1, 125));
        assert_eq!(exif[&36867], b"2026:12:20 10:11:12\0");
        assert_eq!(directory(long(exif[&40965]))[&1], b"R98\0");
        let gps = directory(long(root[&34853]));
        assert_eq!(gps[&0], &[2, 3, 0, 0]);
        assert_eq!(long(gps[&2]), 38);
        assert!(!bytes.windows(thumbnail.len()).any(|part| part == thumbnail));
    }
}

#[test]
fn tiff_rejects_malformed_camera_thumbnail_links() {
    let jpeg = camera_jpeg(96, 64);
    let thumbnail = camera_jpeg(16, 12);
    let options = conversion_options(ExportFormat::Tiff);
    for big in [false, true] {
        let (exif, root_link, thumbnail_link) = camera_exif(big, &thumbnail);
        for (at, value) in [
            (root_link, [255; 4]),
            (
                thumbnail_link,
                *exif[root_link..].first_chunk().expect("IFD1 offset"),
            ),
        ] {
            let mut malformed = exif.clone();
            malformed[at..at + 4].copy_from_slice(&value);
            let skipped = run(
                &attach_camera_exif(&jpeg, &malformed),
                &options,
                &OptimizationPolicy::default(),
            )
            .expect_err("invalid thumbnail link");
            assert_eq!(skipped.reason, ReasonCode::UnsupportedMetadataLayout);
        }
    }
}

#[test]
fn conversion_keeps_an_unreachable_score_or_skips_a_larger_copy_on_request() {
    let photo = photo_samples();
    let png = svelpix_codecs::lossless::png::encode(&photo, 8, 0, &Metadata::default(), None)
        .expect("fixture");
    let policy = OptimizationPolicy::default();

    // Lossy WebP is 4:2:0, so even quality 100 cannot reach this target.
    let unreachable = ExportOptions {
        min_score: 99.9,
        ..ExportOptions::conversion(ExportFormat::Webp)
    };
    let skipped = run(&png, &unreachable, &policy).expect_err("target out of reach");
    assert_eq!(skipped.reason, ReasonCode::QualityThresholdNotMet);
    let kept = exported(
        &png,
        &ExportOptions {
            always_convert: true,
            ..unreachable
        },
    );
    assert_eq!(kept.quality, 100);
    assert!(kept.score < 99.9);
    let fidelity = kept
        .validation
        .checks
        .iter()
        .find(|c| c.id == "perceptual_fidelity")
        .expect("fidelity check");
    assert_eq!(fidelity.status, svelpix_core::CheckStatus::NotApplicable);
    assert!(kept.validation.all_required_passed());

    // A lossless PNG of a lossy JPEG is larger than the JPEG.
    let jpeg = exported(&png, &conversion_options(ExportFormat::Jpeg)).bytes;
    let larger = exported(&jpeg, &conversion_options(ExportFormat::Png));
    assert!(larger.output_bytes >= larger.original_bytes);
    let only_smaller = ExportOptions {
        require_smaller: true,
        ..conversion_options(ExportFormat::Png)
    };
    let skipped = run(&jpeg, &only_smaller, &policy).expect_err("larger copy");
    assert_eq!(skipped.reason, ReasonCode::InsufficientSavings);
    // A smaller copy is still written with the option on.
    let smaller = exported(
        &png,
        &ExportOptions {
            require_smaller: true,
            ..conversion_options(ExportFormat::Jpeg)
        },
    );
    assert!(smaller.output_bytes < smaller.original_bytes);
}

#[test]
fn conversion_refuses_transparency_animation_and_same_format() {
    let png = png_fixture(png::ColorType::Rgba, png::BitDepth::Eight, &[]);
    let policy = OptimizationPolicy::default();
    for format in [ExportFormat::Jpeg, ExportFormat::Avif] {
        let skipped =
            run(&png, &conversion_options(format), &policy).expect_err("transparent source");
        assert_eq!(skipped.reason, ReasonCode::ConversionAlphaUnsupported);
    }
    for format in [ExportFormat::Webp, ExportFormat::Jxl] {
        let result = exported(
            &png,
            &ExportOptions {
                lossless: true,
                ..conversion_options(format)
            },
        );
        assert!(
            result
                .validation
                .checks
                .iter()
                .any(|c| c.id == "decoded_pixels_exact")
        );
    }
    let skipped =
        run(&png, &conversion_options(ExportFormat::Png), &policy).expect_err("same target");
    assert_eq!(skipped.reason, ReasonCode::ConversionSameFormat);

    let mut gif = Vec::new();
    {
        let mut encoder =
            gif::Encoder::new(&mut gif, 16, 16, &[0, 0, 0, 255, 255, 255]).expect("GIF encoder");
        for color in [0, 1] {
            encoder
                .write_frame(&gif::Frame {
                    width: 16,
                    height: 16,
                    buffer: vec![color; 256].into(),
                    ..gif::Frame::default()
                })
                .expect("GIF frame");
        }
    }
    let apng = run(&gif, &conversion_options(ExportFormat::Png), &policy).expect("animated PNG");
    assert_eq!(
        svelpix_codecs::lossless::png::Apng::parse(&apng.bytes)
            .expect("APNG")
            .frames,
        2
    );
    let skipped =
        run(&gif, &conversion_options(ExportFormat::Avif), &policy).expect_err("animated input");
    assert_eq!(skipped.reason, ReasonCode::UnsupportedOperation);
    assert!(skipped.detail.contains("animated GIF"));

    let invalid = ExportOptions {
        lossless: true,
        ..conversion_options(ExportFormat::Avif)
    };
    assert_eq!(
        run(&png, &invalid, &policy)
            .expect_err("unsupported lossless mode")
            .reason,
        ReasonCode::UnsupportedOperation
    );
}

/// `source` is skipped as unknown data, converts to `target` once the option
/// drops it, and still skips with data after the file.
fn drops_unknown_blocks(source: &[u8], target: ExportFormat) {
    let policy = OptimizationPolicy::default();
    let strict = ExportOptions {
        lossless: true,
        ..conversion_options(target)
    };
    let skipped = run(source, &strict, &policy).expect_err("unknown block");
    assert_eq!(skipped.reason, ReasonCode::UnknownAuxiliaryData);
    let lenient = ExportOptions {
        drop_unknown_metadata: true,
        ..strict
    };
    let result = run(source, &lenient, &policy).expect("dropped and converted");
    assert_eq!(result.original_bytes, source.len() as u64);
    assert!(
        result
            .validation
            .checks
            .iter()
            .any(|c| c.id == "unknown_metadata_dropped")
    );
    let trailing = [source, b"tail"].concat();
    assert!(run(&trailing, &lenient, &policy).is_err(), "trailing data");
}

/// `webp` with `chunks` appended and its RIFF size updated.
fn with_webp_chunks(webp: &[u8], chunks: &[&[u8]]) -> Vec<u8> {
    let mut out = [webp, &chunks.concat()].concat();
    let size = u32::try_from(out.len() - 8).expect("size");
    out[4..8].copy_from_slice(&size.to_le_bytes());
    out
}

#[test]
fn conversion_drops_unknown_webp_chunks_and_jxl_boxes_on_request() {
    use svelpix_codecs::lossless::{jxl, webp};

    let png =
        svelpix_codecs::lossless::png::encode(&photo_samples(), 8, 0, &Metadata::default(), None)
            .expect("fixture");
    let lossless = |format| ExportOptions {
        lossless: true,
        ..conversion_options(format)
    };
    // An odd-length private chunk (padded) and an even one.
    let unknown: [&[u8]; 2] = [b"PRIV\x03\0\0\0abc\0", b"MISC\x02\0\0\0xy"];

    let still = exported(&png, &lossless(ExportFormat::Webp)).bytes;
    let source = with_webp_chunks(&still, &unknown);
    let (cleaned, dropped) = webp::without_unknown_chunks(&source).expect("cleaned");
    assert_eq!((cleaned.as_slice(), dropped), (still.as_slice(), 2));
    assert_eq!(webp::without_unknown_chunks(&still), None);
    assert_eq!(
        webp::without_unknown_chunks(&[&source[..], b"tail"].concat()),
        None
    );
    drops_unknown_blocks(&source, ExportFormat::Png);

    let animated = animated_webp(false, 0, &[40, 70, 120, 30]);
    drops_unknown_blocks(&with_webp_chunks(&animated, &unknown), ExportFormat::Gif);
    let mut nested = animated.clone();
    let frame = nested
        .windows(4)
        .position(|tag| tag == b"ANMF")
        .expect("ANMF");
    let size = u32::from_le_bytes(nested[frame + 4..frame + 8].try_into().expect("size"));
    let index = frame + 8 + size as usize;
    nested.splice(index..index, unknown[0].iter().copied());
    nested[frame + 4..frame + 8].copy_from_slice(&(size + unknown[0].len() as u32).to_le_bytes());
    let size = (nested.len() - 8) as u32;
    nested[4..8].copy_from_slice(&size.to_le_bytes());
    assert_eq!(webp::without_unknown_chunks(&nested), Some((animated, 1)));
    drops_unknown_blocks(&nested, ExportFormat::Gif);

    // A JPEG XL container around a bare codestream, with an unknown box and
    // an unknown compressed box.
    let codestream = exported(&png, &lossless(ExportFormat::Jxl)).bytes;
    assert!(codestream.starts_with(&[0xff, 0x0a]), "bare codestream");
    let boxed = |kind: &[u8; 4], body: &[u8]| {
        [
            &u32::try_from(body.len() + 8).expect("size").to_be_bytes(),
            kind.as_slice(),
            body,
        ]
        .concat()
    };
    let container = [
        b"\0\0\0\x0cJXL \r\n\x87\n".as_slice(),
        &boxed(b"ftyp", b"jxl \0\0\0\0jxl "),
        &boxed(b"jxlc", &codestream),
    ]
    .concat();
    let source = [
        container.as_slice(),
        &boxed(b"priv", b"vendor data"),
        &boxed(b"brob", b"zzzzcompressed"),
    ]
    .concat();
    let (cleaned, dropped) = jxl::without_unknown_boxes(&source).expect("cleaned");
    assert_eq!((cleaned.as_slice(), dropped), (container.as_slice(), 2));
    assert_eq!(jxl::without_unknown_boxes(&container), None);
    assert_eq!(jxl::without_unknown_boxes(&codestream), None);
    drops_unknown_blocks(&source, ExportFormat::Png);
}

#[test]
fn conversion_drops_unknown_app_segments_only_on_request() {
    let png =
        svelpix_codecs::lossless::png::encode(&photo_samples(), 8, 0, &Metadata::default(), None)
            .expect("fixture");
    let jpeg = exported(&png, &conversion_options(ExportFormat::Jpeg)).bytes;
    // A private APP9 segment right after SOI.
    let payload = b"VendorPrivate\0data";
    let len = u16::try_from(payload.len() + 2).expect("segment length");
    let source = [
        &jpeg[..2],
        &[0xFF, 0xE9],
        &len.to_be_bytes(),
        payload,
        &jpeg[2..],
    ]
    .concat();
    let policy = OptimizationPolicy::default();
    let strict = conversion_options(ExportFormat::Png);
    let skipped = run(&source, &strict, &policy).expect_err("unknown segment");
    assert_eq!(skipped.reason, ReasonCode::UnknownAuxiliaryData);

    let lenient = ExportOptions {
        drop_unknown_metadata: true,
        ..strict
    };
    let result = run(&source, &lenient, &policy).expect("dropped and converted");
    assert_eq!(result.original_bytes, source.len() as u64);
    assert!(
        result
            .validation
            .checks
            .iter()
            .any(|c| c.id == "unknown_metadata_dropped")
    );

    // Data after the image is never covered by the option.
    let mut trailing = source.clone();
    trailing.extend_from_slice(b"tail");
    let skipped = run(&trailing, &lenient, &policy).expect_err("trailing data");
    assert_eq!(skipped.reason, ReasonCode::UnknownAuxiliaryData);
}

#[test]
fn conversion_discards_only_supported_gain_maps_on_request() {
    use svelpix_container::{gainmap::fixture, motion::fixture as motion};

    let png =
        svelpix_codecs::lossless::png::encode(&photo_samples(), 8, 0, &Metadata::default(), None)
            .expect("PNG fixture");
    let base = exported(&png, &conversion_options(ExportFormat::Jpeg)).bytes;
    let gain_map = fixture::gain_map(&base, fixture::PARAMS);
    let source = fixture::ultra_hdr(&base, &gain_map, 0);
    let motion = fixture::ultra_hdr_motion(&base, &gain_map, 0, &motion::mp4());
    let sdr = OptimizationPolicy {
        discard_hdr: true,
        ..Default::default()
    };
    let expected = svelpix_codecs::decode_jpeg(&base)
        .expect("decode SDR base")
        .pixels;
    for format in [ExportFormat::Png, ExportFormat::Webp] {
        let options = ExportOptions {
            lossless: true,
            ..conversion_options(format)
        };
        assert_eq!(
            run(&source, &options, &OptimizationPolicy::default())
                .expect_err("HDR is opt-in")
                .reason,
            ReasonCode::UnsupportedHdrVariant
        );
        assert_eq!(
            run(&motion, &options, &sdr)
                .expect_err("motion photo")
                .reason,
            ReasonCode::UnsupportedMotionPhoto
        );
        let result = export(&source, &options, &sdr, &AtomicBool::new(false));
        assert!(result.inspection.hdr_detected);
        let ExportOutcome::Exported(output) = result.outcome else {
            panic!("gain-map conversion failed: {:?}", result.outcome);
        };
        assert!(output.validation.checks.iter().any(|check| {
            check.id == "hdr_discarded"
                && check.status == svelpix_core::optimize::CheckStatus::Passed
        }));
        let samples = if format == ExportFormat::Png {
            let png = Png::parse(&output.bytes).expect("parse PNG");
            assert!(
                png.conversion_metadata(false, 1 << 20)
                    .expect("metadata")
                    .xmp
                    .is_none()
            );
            png.samples(64 << 20).expect("decode PNG").0
        } else {
            let webp = Webp::parse(&output.bytes).expect("parse WebP");
            assert!(webp.xmp().is_none());
            webp.samples().expect("decode WebP")
        };
        assert!(!svelpix_core::inspect::inspect(&output.bytes, &sdr.limits).hdr_detected);
        assert_eq!(samples.metric_image().expect("SDR output").pixels, expected);
    }
}

#[test]
fn conversion_composites_in_linear_light_at_source_precision() {
    for (depth, alpha, expected) in [(8, 128 * 257, 187 * 257), (16, 32768, 48191)] {
        let source = svelpix_codecs::Samples {
            width: 64,
            height: 64,
            channels: 4,
            alpha: true,
            data: [65535, 0, 0, alpha].repeat(64 * 64),
        };
        let png =
            svelpix_codecs::lossless::png::encode(&source, depth, 0, &Metadata::default(), None)
                .expect("RGBA PNG fixture");
        let options = conversion_options(ExportFormat::Jpeg);
        assert_eq!(
            run(&png, &options, &OptimizationPolicy::default())
                .expect_err("flattening is opt-in")
                .reason,
            ReasonCode::ConversionAlphaUnsupported
        );
        let options = ExportOptions {
            background: Some([255; 3]),
            ..options
        };
        let jpeg = exported(&png, &options);
        let decoded = svelpix_codecs::decode_jpeg(&jpeg.bytes).expect("decode flattened JPEG");
        assert!(decoded.pixels.as_chunks::<3>().0.iter().all(|p| {
            p[0].abs_diff(255) <= 4 && p[1].abs_diff(187) <= 4 && p[2].abs_diff(187) <= 4
        }));
        let flattened = exported(
            &png,
            &ExportOptions {
                format: ExportFormat::Png,
                ..options
            },
        );
        let (samples, actual_depth) = Png::parse(&flattened.bytes)
            .expect("parse PNG")
            .samples(64 << 20)
            .expect("decode flattened PNG");
        assert_eq!(depth, actual_depth);
        assert!(!samples.alpha);
        assert!(
            samples
                .data
                .as_chunks::<3>()
                .0
                .iter()
                .all(|p| *p == [65535, expected, expected])
        );
        if depth == 8 {
            for format in [
                ExportFormat::Avif,
                ExportFormat::Heic,
                ExportFormat::Webp,
                ExportFormat::Jxl,
            ]
            .into_iter()
            .filter(|format| format.supported())
            {
                let result = exported(&png, &ExportOptions { format, ..options });
                assert!(result.validation.all_required_passed());
                if format == ExportFormat::Webp {
                    let back = exported(
                        &result.bytes,
                        &ExportOptions {
                            format: ExportFormat::Png,
                            ..options
                        },
                    );
                    assert!(
                        !Png::parse(&back.bytes)
                            .expect("parse PNG")
                            .samples(64 << 20)
                            .expect("decode PNG from opaque WebP")
                            .0
                            .alpha
                    );
                }
            }
        }
    }
}

#[test]
fn conversion_resizes_in_display_orientation_and_carries_portable_metadata() {
    let cancel = AtomicBool::new(false);
    let bare = svelpix_codecs::lossless::jxl::encode(
        &photo_samples(),
        8,
        None,
        &Metadata::default(),
        &cancel,
        Some(1),
    )
    .expect("untagged JPEG XL fixture");
    let icc = Jxl::parse(&bare)
        .expect("parse fixture")
        .decode(64 << 20, &cancel, true, true)
        .expect("render fixture")
        .rendered_icc;
    let metadata = Metadata {
        icc: Some(icc),
        exif: Some(EXIF.to_vec()),
        xmp: Some(b"<x:xmpmeta xmlns:x='adobe:ns:meta/'/>".to_vec()),
    };
    let png = svelpix_codecs::lossless::png::encode(&photo_samples(), 8, 0, &metadata, None)
        .expect("PNG fixture");
    let options = ExportOptions {
        rules: ResizeRules {
            long_edge: 48,
            ..Default::default()
        },
        lossless: true,
        ..conversion_options(ExportFormat::Webp)
    };
    let result = exported(&png, &options);
    assert_eq!((result.width, result.height), (32, 48));
    let webp = Webp::parse(&result.bytes).expect("parse WebP");
    assert_eq!(webp.icc, metadata.icc.as_deref());
    assert_eq!(webp.xmp(), metadata.xmp.as_deref());
    let mut normalized = EXIF.to_vec();
    normalized[19] = 1;
    assert_eq!(webp.exif(), Some(normalized.as_slice()));

    for format in [ExportFormat::Jpeg, ExportFormat::Avif, ExportFormat::Jxl] {
        let options = ExportOptions {
            format,
            lossless: format.supports_lossless(),
            ..options
        };
        assert!(
            exported(&png, &options).validation.all_required_passed(),
            "{format:?}"
        );
    }
    let back = exported(&result.bytes, &conversion_options(ExportFormat::Png));
    let output = Png::parse(&back.bytes).expect("parse PNG");
    assert_eq!(
        output
            .conversion_metadata(false, 1 << 20)
            .expect("read carried metadata"),
        Metadata {
            exif: Some(normalized),
            ..metadata
        }
    );
    assert!(output.last_comment().is_some());

    let policy = OptimizationPolicy {
        strip_metadata: true,
        omit_comment: true,
        ..Default::default()
    };
    let stripped = run(
        &result.bytes,
        &conversion_options(ExportFormat::Png),
        &policy,
    )
    .expect("convert and strip");
    let output = Png::parse(&stripped.bytes).expect("parse stripped PNG");
    let carried = output
        .conversion_metadata(false, 1 << 20)
        .expect("read stripped metadata");
    assert!(carried.icc.is_some() && carried.exif.is_none() && carried.xmp.is_none());
    assert!(output.last_comment().is_none());
}

#[test]
fn heic_conversion_scores_decoded_rgb_and_preserves_metadata() {
    let available = svelpix_syscodec::availability();
    assert_eq!(ExportFormat::Heic.supported(), available.is_ok());
    if let Err(error) = available {
        assert!(
            std::env::var_os("SVELPIX_REQUIRE_HEIC").is_none(),
            "{error}"
        );
        eprintln!("HEIC conversion skipped: {error}");
        return;
    }
    let cancel = AtomicBool::new(false);
    let photo = svelpix_codecs::Samples {
        width: 96,
        height: 64,
        channels: 3,
        alpha: false,
        data: (0..64)
            .flat_map(|y| {
                (0..96).flat_map(move |x| {
                    let v = 4096 + x * 250 + y * 300;
                    [v, v + 4800, v + 9000]
                })
            })
            .collect(),
    };
    let bare = svelpix_codecs::lossless::jxl::encode(
        &photo,
        16,
        None,
        &Metadata::default(),
        &cancel,
        Some(1),
    )
    .expect("untagged JPEG XL fixture");
    let metadata = Metadata {
        icc: Some(
            Jxl::parse(&bare)
                .expect("parse fixture")
                .decode(64 << 20, &cancel, true, true)
                .expect("render fixture")
                .rendered_icc,
        ),
        exif: Some(EXIF.to_vec()),
        xmp: Some(b"<x:xmpmeta xmlns:x='adobe:ns:meta/'/>".to_vec()),
    };
    let png = svelpix_codecs::lossless::png::encode(&photo, 16, 0, &metadata, None)
        .expect("16-bit PNG fixture");
    let options = conversion_options(ExportFormat::Heic);
    let mut normalized = EXIF.to_vec();
    normalized[19] = 1;
    for strip_metadata in [false, true] {
        let policy = OptimizationPolicy {
            strip_metadata,
            ..Default::default()
        };
        let result = run(&png, &options, &policy).expect("convert to HEIC");
        assert!(result.score >= options.min_score);
        assert!(result.validation.all_required_passed());
        let heif =
            svelpix_codecs::lossless::heif::Heif::parse(&result.bytes, false).expect("parse HEIC");
        assert_eq!(heif.dimensions, (64, 96));
        assert_eq!(heif.icc, metadata.icc.as_deref());
        assert_eq!(
            heif.exif_tiff(),
            (!strip_metadata).then_some(normalized.as_slice())
        );
        assert_eq!(
            heif.xmp(),
            metadata.xmp.as_deref().filter(|_| !strip_metadata)
        );
        let decoded =
            svelpix_syscodec::decode_heic(&result.bytes, 64 * 96).expect("decode exported HEIC");
        assert_eq!((decoded.width, decoded.height), heif.dimensions);
    }
    let rgba = png_fixture(png::ColorType::Rgba, png::BitDepth::Eight, &[]);
    let skipped =
        run(&rgba, &options, &OptimizationPolicy::default()).expect_err("skip transparency");
    assert_eq!(skipped.reason, ReasonCode::ConversionAlphaUnsupported);
}

/// Display P3 as phones embed it: a v4 matrix/curve profile with a D50
/// illuminant and Bradford adaptation, whose tone curve constants only round
/// to sRGB's.
fn phone_display_p3() -> Vec<u8> {
    use svelpix_codecs::color::test_profiles::{DISPLAY_P3_D50, build};
    let xyz = |v: [f64; 3]| {
        let mut tag = b"XYZ \0\0\0\0".to_vec();
        for x in v {
            tag.extend_from_slice(&((x * 65_536.0).round() as i32).to_be_bytes());
        }
        tag
    };
    let mut curve = b"para\0\0\0\0\0\x03\0\0".to_vec();
    for v in [0x0002_6666_u32, 0xf2b0, 0x0d50, 0x13b6, 0x09fc] {
        curve.extend_from_slice(&v.to_be_bytes());
    }
    let mut tags = vec![(*b"wtpt", xyz([0.964_2, 1.0, 0.824_9]))];
    for (sig, column) in [b"rXYZ", b"gXYZ", b"bXYZ"].into_iter().zip(DISPLAY_P3_D50) {
        tags.push((*sig, xyz(column)));
    }
    for sig in [b"rTRC", b"gTRC", b"bTRC"] {
        tags.push((*sig, curve.clone()));
    }
    let mut chad = b"sf32\0\0\0\0".to_vec();
    for v in [
        1.047_9, 0.022_9, -0.050_2, 0.029_6, 0.990_4, -0.017_1, -0.009_2, 0.015_1, 0.751_9,
    ] {
        chad.extend_from_slice(&((v * 65_536.0_f64).round() as i32).to_be_bytes());
    }
    tags.push((*b"chad", chad));
    let mut profile = build(*b"RGB ", tags);
    // PCS illuminant D50, which libjxl requires.
    profile[68..80].copy_from_slice(&[0, 0, 0xf6, 0xd6, 0, 1, 0, 0, 0, 0, 0xd3, 0x2d]);
    profile
}

/// A JPEG whose ICC segment carries `segment` (the profile plus any padding).
fn jpeg_with_icc_segment(segment: &[u8]) -> Vec<u8> {
    let jpeg = svelpix_codecs::encode_jpeg(
        &svelpix_codecs::synthetic::photo_like(96, 64),
        &svelpix_codecs::JpegEncodeParams {
            quality: 95,
            sampling: svelpix_codecs::ChromaSampling { h: 1, v: 1 },
            tables: svelpix_codecs::QuantTables::AnnexK,
            progressive: false,
        },
    )
    .expect("JPEG fixture");
    let mut body = b"ICC_PROFILE\0\x01\x01".to_vec();
    body.extend_from_slice(segment);
    let mut out = b"\xff\xd8\xff\xe2".to_vec();
    out.extend_from_slice(&u16::try_from(body.len() + 2).expect("len").to_be_bytes());
    out.extend_from_slice(&body);
    out.extend_from_slice(&jpeg[2..]);
    out
}

#[test]
fn conversion_carries_a_padded_icc_profile_at_its_declared_size() {
    let profile = phone_display_p3();
    // One phone pads the segment with the start of a FlashPix record.
    let jpeg = jpeg_with_icc_segment(&[profile.as_slice(), b"FPXR\0\0\0\0"].concat());
    let cancel = AtomicBool::new(false);
    for format in [ExportFormat::Jxl, ExportFormat::Png, ExportFormat::Webp] {
        let options = ExportOptions {
            lossless: true,
            ..conversion_options(format)
        };
        let result = exported(&jpeg, &options);
        assert!(result.validation.all_required_passed(), "{format:?}");
        let carried = match format {
            ExportFormat::Jxl => {
                Jxl::parse(&result.bytes)
                    .expect("parse JPEG XL")
                    .decode(64 << 20, &cancel, true, false)
                    .expect("decode JPEG XL")
                    .original_icc
            }
            ExportFormat::Png => {
                Png::parse(&result.bytes)
                    .expect("parse PNG")
                    .conversion_metadata(false, 1 << 20)
                    .expect("PNG metadata")
                    .icc
            }
            _ => Webp::parse(&result.bytes)
                .expect("parse WebP")
                .icc
                .map(<[u8]>::to_vec),
        };
        assert_eq!(carried.as_deref(), Some(profile.as_slice()), "{format:?}");
    }
}

#[test]
fn wide_gamut_lossy_jxl_conversion_keeps_its_colours() {
    let profile = phone_display_p3();
    let jpeg = jpeg_with_icc_segment(&profile);
    let options = ExportOptions::conversion(ExportFormat::Jxl);
    let result = exported(&jpeg, &options);
    assert!(result.score >= options.min_score);
    let passed = |id: &str| {
        result
            .validation
            .checks
            .iter()
            .any(|c| c.id == id && c.status == svelpix_core::optimize::CheckStatus::Passed)
    };
    assert!(passed("metadata_carried") && passed("perceptual_fidelity"));
    // libjxl stores the profile as JPEG XL's own Display P3 description, so
    // the profile check passed on colour equivalence, not on matching bytes.
    let jxl = Jxl::parse(&result.bytes).expect("parse JPEG XL");
    let named = jxl
        .named_colour_icc()
        .expect("read colour")
        .expect("colour space named instead of embedded");
    assert_ne!(named, profile);
    let colour = |icc: &[u8]| svelpix_codecs::ColorProfile::from_icc(icc).expect("profile");
    assert!(colour(&profile).same_colour(&colour(&named)));
    // The checking decoder renders the same colours as libjxl.
    let ours = jxl
        .decode(64 << 20, &AtomicBool::new(false), false, false)
        .expect("decode JPEG XL")
        .metric_image()
        .expect("RGB samples")
        .pixels;
    let reference = jxl_codec::decode(
        &result.bytes,
        &jxl_codec::DecodeOptions {
            sample_type: Some(jxl_codec::SampleType::U8),
            ..Default::default()
        },
    )
    .expect("libjxl decode");
    let jxl_codec::Pixels::U8(reference) = &reference.frames[0].pixels else {
        panic!("8-bit libjxl samples");
    };
    assert!(ours.iter().zip(reference).all(|(a, b)| a.abs_diff(*b) <= 1));
}

#[test]
fn legacy_export_settings_keep_source_format() {
    let options: ExportOptions = serde_json::from_str(
        r#"{"preset":"web","format":"jpeg","max_width":2560,"max_height":2560,"min_score":80}"#,
    )
    .expect("deserialize legacy settings");
    assert!(!options.is_conversion());
    assert!(!options.lossless);
    assert_eq!(options.background, None);
}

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
    run(data, options, &OptimizationPolicy::default())
        .unwrap_or_else(|s| panic!("{:?}: {s:?}", options.format))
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

/// A 48x32 animation: a gradient backdrop, then a square moving over a
/// transparent hole, with mixed delays, disposals and infinite looping.
fn animated_gif() -> Vec<u8> {
    let mut palette: Vec<u8> = (0..32u8)
        .flat_map(|i| [i * 8, 200 - i * 4, 40 + i * 6])
        .collect();
    palette.extend([0, 0, 0]);
    let mut out = Vec::new();
    {
        let mut encoder = gif::Encoder::new(&mut out, 48, 32, &palette).expect("gif");
        encoder.set_repeat(gif::Repeat::Infinite).expect("repeat");
        let backdrop: Vec<u8> = (0..48 * 32)
            .map(|i| {
                if i % 48 < 6 {
                    32
                } else {
                    ((i % 48 + i / 48) % 32) as u8
                }
            })
            .collect();
        encoder
            .write_frame(&gif::Frame {
                width: 48,
                height: 32,
                delay: 8,
                transparent: Some(32),
                buffer: std::borrow::Cow::Owned(backdrop),
                ..Default::default()
            })
            .expect("backdrop");
        for step in 0..5u16 {
            encoder
                .write_frame(&gif::Frame {
                    left: step * 8,
                    top: step * 4,
                    width: 8,
                    height: 8,
                    delay: [0, 3, 12, 5, 40][usize::from(step)],
                    dispose: if step % 2 == 0 {
                        gif::DisposalMethod::Background
                    } else {
                        gif::DisposalMethod::Previous
                    },
                    transparent: Some(32),
                    // Uniform squares: the gif reader reports their end codes missing,
                    // though the frame decoder finds them.
                    buffer: std::borrow::Cow::Owned(vec![(step * 6) as u8; 64]),
                    ..Default::default()
                })
                .expect("frame");
        }
    }
    out
}

#[test]
fn animated_gif_converts_to_an_animated_webp_with_the_same_timing() {
    use svelpix_codecs::lossless::animation::{self, Plays, WebpFrames};

    let source = animated_gif();
    let gif = Gif::parse(&source).expect("GIF");
    let shows_the_gif = |bytes: &[u8]| {
        let webp = WebpFrames::new(bytes, 1 << 26).expect("animated WebP");
        assert_eq!(
            (webp.width, webp.height, webp.plays),
            (48, 32, Plays::Forever)
        );
        let mut exact = true;
        let same_time = animation::walk(gif.canvases(1 << 26).expect("canvases"), webp, |a, b| {
            exact &= animation::same_shown(&a.rgba, &b.rgba);
            Ok(())
        })
        .expect("walk");
        assert!(same_time);
        exact
    };

    let lossless = ExportOptions {
        lossless: true,
        ..conversion_options(ExportFormat::Webp)
    };
    let e = exported(&source, &lossless);
    assert!(shows_the_gif(&e.bytes));
    let ids: Vec<_> = e.validation.checks.iter().map(|c| c.id).collect();
    assert!(ids.contains(&"animation_timing") && ids.contains(&"decoded_pixels_exact"));

    let e = exported(&source, &conversion_options(ExportFormat::Webp));
    shows_the_gif(&e.bytes);
    assert!(e.score >= 70.0);

    let apng = exported(&source, &conversion_options(ExportFormat::Png));
    let auto = exported(&source, &conversion_options(ExportFormat::Auto));
    assert_eq!(auto.output_bytes, e.output_bytes.min(apng.output_bytes));
    let round_trip = exported(&apng.bytes, &conversion_options(ExportFormat::Gif));
    let copy = Gif::parse(&round_trip.bytes).expect("GIF");
    assert_eq!(copy.plays().expect("plays"), Plays::Forever);
    assert_exact_animation(
        gif.canvases(1 << 26).expect("source canvases"),
        copy.canvases(1 << 26).expect("GIF canvases"),
    );

    let replaced = ExportOptions {
        background: Some([255, 255, 255]),
        lossless: true,
        ..conversion_options(ExportFormat::Webp)
    };
    let e = exported(&source, &replaced);
    let opaque = WebpFrames::new(&e.bytes, 1 << 26)
        .expect("animated WebP")
        .all(|frame| {
            frame
                .expect("frame")
                .rgba
                .iter()
                .skip(3)
                .step_by(4)
                .all(|&a| a == 255)
        });
    assert!(opaque);

    for format in [ExportFormat::Jxl, ExportFormat::Avif] {
        let skipped = run(
            &source,
            &conversion_options(format),
            &OptimizationPolicy::default(),
        )
        .expect_err("target does not hold this animation");
        assert_eq!(skipped.reason, ReasonCode::UnsupportedOperation);
    }
    let smaller = ExportOptions {
        max_width: 24,
        max_height: 24,
        ..conversion_options(ExportFormat::Webp)
    };
    let skipped = run(&source, &smaller, &OptimizationPolicy::default())
        .expect_err("animations keep their size");
    assert_eq!(skipped.reason, ReasonCode::UnsupportedOperation);
}

/// `gif` with an XMP application extension ("XMP DataXMP", raw packet, magic
/// trailer) inserted after the header, global table and any loop extension,
/// as Photoshop writes it.
fn gif_with_xmp(gif: &[u8], packet: &[u8]) -> Vec<u8> {
    let mut at = 13 + 3 * (2usize << (gif[10] & 7));
    if gif[at..].starts_with(b"\x21\xff\x0bNETSCAPE2.0") {
        at += 19;
    }
    let mut xmp = b"\x21\xff\x0bXMP DataXMP".to_vec();
    xmp.extend_from_slice(packet);
    xmp.push(1);
    xmp.extend((0..=255u8).rev());
    xmp.push(0);
    [&gif[..at], &xmp, &gif[at..]].concat()
}

#[test]
fn unknown_gif_applications_are_dropped_on_request() {
    use svelpix_codecs::lossless::animation::{Plays, WebpFrames};

    let at = 13 + 3 * (2usize << (animated_gif()[10] & 7)) + 19;
    let source = animated_gif();
    let source = [
        &source[..at],
        b"\x21\xff\x0bMGK8BIM0000\x04abcd\0".as_slice(),
        &source[at..],
    ]
    .concat();
    let policy = OptimizationPolicy::default();
    let strict = ExportOptions {
        lossless: true,
        ..conversion_options(ExportFormat::Webp)
    };
    let skipped = run(&source, &strict, &policy).expect_err("unknown extension");
    assert_eq!(skipped.reason, ReasonCode::UnknownAuxiliaryData);

    let lenient = ExportOptions {
        drop_unknown_metadata: true,
        ..strict
    };
    let result = run(&source, &lenient, &policy).expect("dropped and converted");
    assert_eq!(result.original_bytes, source.len() as u64);
    assert_eq!(
        WebpFrames::new(&result.bytes, 1 << 26)
            .expect("animated WebP")
            .plays,
        Plays::Forever,
        "the loop extension stays"
    );
    assert!(
        result
            .validation
            .checks
            .iter()
            .any(|c| c.id == "unknown_metadata_dropped")
    );

    let mut trailing = source;
    trailing.extend_from_slice(b"tail");
    let skipped = run(&trailing, &lenient, &policy).expect_err("trailing data");
    assert_eq!(skipped.reason, ReasonCode::UnknownAuxiliaryData);
}

#[test]
fn gif_xmp_is_carried_into_webp() {
    use svelpix_codecs::lossless::animation::WebpFrames;

    let packet = br#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?><x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"/></x:xmpmeta><?xpacket end="r"?>"#;
    let animated = gif_with_xmp(&animated_gif(), packet);
    let still = gif_with_xmp(&gif_fixture(1), packet);
    for strip_metadata in [false, true] {
        let policy = OptimizationPolicy {
            strip_metadata,
            ..Default::default()
        };
        let kept = (!strip_metadata).then_some(packet.as_slice());

        let e = run(&animated, &conversion_options(ExportFormat::Webp), &policy)
            .expect("animated GIF with XMP converts");
        let webp = WebpFrames::new(&e.bytes, 1 << 26).expect("animated WebP");
        assert_eq!(webp.metadata.xmp.as_deref(), kept);
        assert_eq!(
            e.validation
                .checks
                .iter()
                .any(|c| c.id == "metadata_carried"),
            !strip_metadata
        );

        let lossless = ExportOptions {
            lossless: true,
            ..conversion_options(ExportFormat::Webp)
        };
        let e = run(&still, &lossless, &policy).expect("still GIF with XMP converts");
        assert_eq!(Webp::parse(&e.bytes).expect("WebP").xmp(), kept);
    }

    // And back: WebP's XMP returns to GIF, still and animated.
    let policy = OptimizationPolicy::default();
    for (source, gif_options) in [
        (&still, conversion_options(ExportFormat::Gif)),
        (&animated, conversion_options(ExportFormat::Gif)),
    ] {
        let lossless = ExportOptions {
            lossless: true,
            ..conversion_options(ExportFormat::Webp)
        };
        let webp = run(source, &lossless, &policy).expect("to WebP").bytes;
        let e = run(&webp, &gif_options, &policy).expect("WebP with XMP converts to GIF");
        let gif = Gif::parse(&e.bytes).expect("GIF");
        assert_eq!(gif.xmp().expect("xmp"), Some(packet.as_slice()));
    }
}

/// An animated WebP of 96x64 canvases: `photo` frames carry thousands of
/// colours, otherwise a few; `alpha` is the transparency of the hole each
/// frame moves (0 for none, 255 to keep it opaque).
fn animated_webp(photo: bool, alpha: u8, durations: &[u32]) -> Vec<u8> {
    use svelpix_codecs::lossless::animation::{self, Canvas, Plays};
    let photo_pixels = svelpix_codecs::synthetic::photo_like(96, 64).pixels;
    let frames: Vec<_> = durations
        .iter()
        .enumerate()
        .map(|(step, &duration)| {
            let mut rgba = Vec::new();
            for y in 0..64usize {
                for x in 0..96usize {
                    if (x / 16 == step % 6) && y < 16 {
                        rgba.extend([10, 20, 30, alpha]);
                    } else if photo {
                        let i = (y * 96 + (x + step * 3) % 96) * 3;
                        rgba.extend([
                            photo_pixels[i],
                            photo_pixels[i + 1],
                            photo_pixels[i + 2],
                            255,
                        ]);
                    } else {
                        rgba.extend([(x / 24 * 60) as u8, (step * 40) as u8, 120, 255]);
                    }
                }
            }
            Ok(Canvas { rgba, duration })
        })
        .collect();
    animation::encode_webp(96, 64, Plays::Times(3), true, 100, frames, || false)
        .expect("animated WebP fixture")
}

#[test]
fn animated_webp_converts_to_an_animated_gif() {
    use svelpix_codecs::lossless::animation::{self, Plays, WebpFrames};

    let check_gif = |webp: &[u8], gif: &[u8], rounded: bool| {
        let copy = Gif::parse(gif).expect("GIF");
        assert_eq!(copy.plays().expect("plays"), Plays::Times(3));
        let source = WebpFrames::new(webp, 1 << 26).expect("WebP").map(|frame| {
            frame.map(|mut canvas| {
                if rounded {
                    canvas.duration = (canvas.duration + 5) / 10 * 10;
                }
                canvas
            })
        });
        let mut exact = true;
        let same_time =
            animation::walk(source, copy.canvases(1 << 26).expect("canvases"), |a, b| {
                exact &= animation::same_shown(&a.rgba, &b.rgba);
                Ok(())
            })
            .expect("walk");
        assert!(same_time);
        exact
    };

    // Few colours, pixels turning transparent: exact, and Auto picks GIF.
    let webp = animated_webp(false, 0, &[40, 70, 120, 30]);
    let e = exported(&webp, &conversion_options(ExportFormat::Gif));
    assert!(check_gif(&webp, &e.bytes, false));
    let apng = exported(&webp, &conversion_options(ExportFormat::Png));
    let auto = exported(&webp, &conversion_options(ExportFormat::Auto));
    assert_eq!(auto.output_bytes, e.output_bytes.min(apng.output_bytes));
    assert!(
        e.validation
            .checks
            .iter()
            .any(|c| c.id == "decoded_pixels_exact")
    );
    let lossless = ExportOptions {
        lossless: true,
        ..conversion_options(ExportFormat::Auto)
    };
    assert_eq!(exported(&webp, &lossless).output_bytes, auto.output_bytes);

    // Durations off GIF's 10 ms grid are rounded and reported.
    let webp = animated_webp(false, 255, &[33, 33, 34, 1000]);
    let e = exported(&webp, &conversion_options(ExportFormat::Gif));
    assert!(check_gif(&webp, &e.bytes, true));
    let timing = e
        .validation
        .checks
        .iter()
        .find(|c| c.id == "animation_timing")
        .and_then(|c| c.detail.clone())
        .expect("timing");
    assert!(timing.contains("rounded to 10 ms"), "{timing}");

    // A noisy photo: a palette copy misses the score, so it is skipped
    // unless "always convert" keeps it, and it is never lossless.
    let webp = animated_webp(true, 255, &[50, 50, 50]);
    let skipped = run(
        &webp,
        &conversion_options(ExportFormat::Gif),
        &OptimizationPolicy::default(),
    )
    .expect_err("below the score");
    assert_eq!(skipped.reason, ReasonCode::QualityThresholdNotMet);
    let always = ExportOptions {
        always_convert: true,
        ..conversion_options(ExportFormat::Gif)
    };
    let e = exported(&webp, &always);
    assert!(!check_gif(&webp, &e.bytes, false));
    assert!(
        e.validation
            .checks
            .iter()
            .any(|c| c.id == "perceptual_fidelity")
    );
    let lossless = ExportOptions {
        lossless: true,
        ..conversion_options(ExportFormat::Gif)
    };
    let skipped = run(&webp, &lossless, &OptimizationPolicy::default()).expect_err("not exact");
    assert_eq!(skipped.reason, ReasonCode::QualityThresholdNotMet);

    // Partial transparency needs a background colour.
    let webp = animated_webp(false, 128, &[50, 50]);
    let skipped = run(
        &webp,
        &conversion_options(ExportFormat::Gif),
        &OptimizationPolicy::default(),
    )
    .expect_err("partial alpha");
    assert_eq!(skipped.reason, ReasonCode::ConversionAlphaUnsupported);
    let replaced = ExportOptions {
        background: Some([255, 255, 255]),
        ..conversion_options(ExportFormat::Gif)
    };
    let e = exported(&webp, &replaced);
    let opaque = Gif::parse(&e.bytes)
        .and_then(|gif| gif.canvases(1 << 26))
        .expect("canvases")
        .all(|frame| {
            frame
                .expect("frame")
                .rgba
                .iter()
                .skip(3)
                .step_by(4)
                .all(|&a| a == 255)
        });
    assert!(opaque);

    let apng = exported(&webp, &conversion_options(ExportFormat::Png));
    let skipped = run(
        &apng.bytes,
        &conversion_options(ExportFormat::Gif),
        &OptimizationPolicy::default(),
    )
    .expect_err("APNG partial transparency");
    assert_eq!(skipped.reason, ReasonCode::ConversionAlphaUnsupported);
    let gif = exported(&apng.bytes, &replaced);
    assert_exact_animation(
        Gif::parse(&gif.bytes)
            .expect("GIF")
            .canvases(1 << 26)
            .expect("GIF canvases"),
        Gif::parse(&e.bytes)
            .expect("GIF from WebP")
            .canvases(1 << 26)
            .expect("GIF canvases"),
    );
    let back = exported(
        &apng.bytes,
        &ExportOptions {
            lossless: true,
            ..conversion_options(ExportFormat::Webp)
        },
    );
    let copy = WebpFrames::new(&back.bytes, 1 << 26).expect("WebP");
    assert_eq!(copy.plays, Plays::Times(3));
    assert_exact_animation(WebpFrames::new(&webp, 1 << 26).expect("WebP"), copy);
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

/// RGBA PNG of a few flat colours; `alpha` gives each pixel's opacity.
fn palette_png(alpha: impl Fn(u32, u32) -> u8) -> Vec<u8> {
    let (width, height) = (40, 24);
    let colours = [[200, 30, 30], [30, 160, 60], [20, 40, 220], [250, 250, 250]];
    let data = (0..width * height)
        .flat_map(|i| {
            let (x, y) = (i % width, i / width);
            let [r, g, b] = colours[((x / 10 + y / 6) % 4) as usize];
            [r, g, b, alpha(x, y)].map(svelpix_codecs::resize::from8)
        })
        .collect();
    let samples = svelpix_codecs::Samples {
        width,
        height,
        channels: 4,
        alpha: true,
        data,
    };
    svelpix_codecs::lossless::png::encode(&samples, 8, 0, &Metadata::default(), None)
        .expect("fixture")
}

#[test]
fn gif_conversion_keeps_few_colours_exactly_and_on_or_off_transparency() {
    let png = palette_png(|x, _| if x < 5 { 0 } else { 255 });
    let result = exported(&png, &conversion_options(ExportFormat::Gif));
    assert_eq!(
        svelpix_core::inspect::sniff_format(&result.bytes),
        svelpix_core::ImageFormat::Gif
    );
    assert_eq!(result.format, Some(ExportFormat::Gif));
    assert!(
        result
            .validation
            .checks
            .iter()
            .any(|c| c.id == "decoded_pixels_exact")
    );
    let gif = Gif::parse(&result.bytes).expect("GIF");
    let comments = gif.comments().expect("comments");
    assert!(
        comments.iter().any(
            |c| c.starts_with(b"Exported by ") && c.windows(14).any(|w| w == b"format=png-gif")
        )
    );
    let back = gif.single_frame(64 << 20).expect("decode GIF");
    assert!(back.alpha().take(5).all(|a| a == 0));
    assert!(back.alpha().skip(5).take(35).all(|a| a == u16::MAX));
}

#[test]
fn gif_conversion_skips_partial_transparency_and_metadata_it_cannot_carry() {
    let policy = OptimizationPolicy::default();
    let soft = palette_png(|x, _| (x * 6) as u8);
    let skipped = run(&soft, &conversion_options(ExportFormat::Gif), &policy)
        .expect_err("partial transparency");
    assert_eq!(skipped.reason, ReasonCode::ConversionAlphaUnsupported);

    let tagged = png_fixture(
        png::ColorType::Rgb,
        png::BitDepth::Eight,
        &[chunk(b"eXIf", EXIF)],
    );
    let options = ExportOptions {
        always_convert: true,
        ..conversion_options(ExportFormat::Gif)
    };
    let skipped = run(&tagged, &options, &policy).expect_err("EXIF");
    assert_eq!(skipped.reason, ReasonCode::UnsupportedMetadataLayout);
    let stripped = OptimizationPolicy {
        strip_metadata: true,
        ..policy
    };
    let result = run(&tagged, &options, &stripped).expect("EXIF removed");
    // Orientation 6 is applied to the pixels.
    assert_eq!((result.width, result.height), (48, 64));
}

#[test]
fn auto_conversion_keeps_the_smallest_accepted_format() {
    let photo = photo_samples();
    let png = svelpix_codecs::lossless::png::encode(&photo, 8, 0, &Metadata::default(), None)
        .expect("fixture");
    let policy = OptimizationPolicy::default();
    let result = exported(&png, &conversion_options(ExportFormat::Auto));
    let chosen = result.format.expect("chosen format");
    assert_ne!(chosen, ExportFormat::Png, "the source format is left out");
    assert_ne!(chosen, ExportFormat::Bmp);
    assert_eq!(
        svelpix_core::inspect::sniff_format(&result.bytes),
        chosen.image_format()
    );
    let smallest = ExportFormat::Auto
        .outputs()
        .into_iter()
        .filter(|&f| f != ExportFormat::Png)
        .filter_map(|f| run(&png, &conversion_options(f), &policy).ok())
        .map(|e| e.output_bytes)
        .min()
        .expect("some format accepts the photo");
    assert_eq!(result.output_bytes, smallest);
    assert!(
        result
            .validation
            .checks
            .iter()
            .any(|c| c.id == "auto_format")
    );
    assert!(result.validation.all_required_passed());
}

#[test]
fn auto_conversion_keeps_transparency_unless_it_is_replaced() {
    let png = png_fixture(png::ColorType::Rgba, png::BitDepth::Eight, &[]);
    let kept = exported(&png, &conversion_options(ExportFormat::Auto));
    let chosen = kept.format.expect("chosen format");
    assert!(chosen.supports_alpha() && chosen != ExportFormat::Png);

    let lossless = exported(
        &png,
        &ExportOptions {
            lossless: true,
            ..conversion_options(ExportFormat::Auto)
        },
    );
    assert!(matches!(
        lossless.format,
        Some(ExportFormat::Webp | ExportFormat::Jxl)
    ));

    let opaque = exported(
        &png,
        &ExportOptions {
            background: Some([255, 255, 255]),
            ..conversion_options(ExportFormat::Auto)
        },
    );
    assert!(opaque.format.is_some());
}

#[test]
fn gif_conversion_renders_a_wide_gamut_profile_to_srgb() {
    let jpeg = jpeg_with_icc_segment(&phone_display_p3());
    let result = exported(
        &jpeg,
        &ExportOptions {
            always_convert: true,
            ..conversion_options(ExportFormat::Gif)
        },
    );
    assert_eq!(result.format, Some(ExportFormat::Gif));
    assert!(
        result
            .validation
            .checks
            .iter()
            .any(|c| c.id == "color_profile_converted")
    );
}

#[test]
fn bmp_is_a_conversion_source_only() {
    use svelpix_core::{ImageFormat, OptimizeOutcome, inspect, optimize};

    let photo = photo_samples();
    let bmp = svelpix_codecs::lossless::bmp::encode(&photo, None, || false).expect("BMP fixture");
    let policy = OptimizationPolicy::default();
    let cancel = AtomicBool::new(false);
    let info = inspect(&bmp, &policy.limits);
    assert_eq!(info.format, ImageFormat::Bmp);
    assert_eq!(info.dimensions, Some((photo.width, photo.height)));
    assert!(info.capability.inspect);
    assert!(!info.capability.optimize_same_format);
    let OptimizeOutcome::Skipped(skipped) = optimize(&bmp, &policy, &cancel).outcome else {
        panic!("BMP must be skipped by optimization");
    };
    assert_eq!(skipped.reason, ReasonCode::UnsupportedFormat);

    for format in [
        ExportFormat::Png,
        ExportFormat::Webp,
        ExportFormat::Jxl,
        ExportFormat::Auto,
    ] {
        let options = ExportOptions {
            lossless: true,
            ..conversion_options(format)
        };
        let copy = exported(&bmp, &options);
        assert!(copy.validation.all_required_passed());
        let actual = svelpix_core::inspect::sniff_format(&copy.bytes);
        if format == ExportFormat::Auto {
            assert!(matches!(
                actual,
                ImageFormat::Png | ImageFormat::Webp | ImageFormat::Jxl
            ));
        } else {
            assert_eq!(actual, format.image_format());
        }
    }

    let options = conversion_options(ExportFormat::Bmp);
    let ExportOutcome::Skipped(skipped) = export(&bmp, &options, &policy, &cancel).outcome else {
        panic!("same-format BMP must be skipped");
    };
    assert_eq!(skipped.reason, ReasonCode::ConversionSameFormat);

    let mut rgba = photo;
    rgba.data = rgba
        .data
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|&[r, g, b]| [r, g, b, 0])
        .collect();
    rgba.channels = 4;
    rgba.alpha = true;
    let transparent = svelpix_codecs::lossless::bmp::encode(&rgba, None, || false)
        .expect("transparent BMP fixture");
    let copy = exported(
        &transparent,
        &ExportOptions {
            background: Some([255; 3]),
            ..options
        },
    );
    let decoded = Bmp::parse(&copy.bytes)
        .expect("flattened BMP")
        .samples(policy.limits.memory_budget_bytes)
        .expect("flattened pixels");
    assert!(!decoded.alpha);
    assert!(decoded.data.iter().all(|&sample| sample == u16::MAX));

    let mut disabled = policy;
    disabled.formats.bmp = false;
    let ExportOutcome::Skipped(skipped) = export(
        &bmp,
        &conversion_options(ExportFormat::Png),
        &disabled,
        &cancel,
    )
    .outcome
    else {
        panic!("disabled BMP must be skipped");
    };
    assert_eq!(skipped.reason, ReasonCode::FormatDisabled);
}

#[test]
fn auto_tries_lossless_and_palette_copies_of_a_lossy_source_only_as_a_fallback() {
    let jpeg = camera_jpeg(96, 64);
    let e = exported(&jpeg, &conversion_options(ExportFormat::Auto));
    let auto = e
        .validation
        .checks
        .iter()
        .find(|c| c.id == "auto_format")
        .and_then(|c| c.detail.clone())
        .expect("auto detail");
    assert!(
        auto.contains("png not tried") && auto.contains("gif not tried"),
        "{auto}"
    );
    assert!(!matches!(
        e.format,
        Some(ExportFormat::Png | ExportFormat::Gif)
    ));

    // No lossy format reaches a perfect score; the exact PNG copy still does.
    let perfect = ExportOptions {
        min_score: 100.0,
        ..conversion_options(ExportFormat::Auto)
    };
    let e = exported(&jpeg, &perfect);
    assert_eq!(e.format, Some(ExportFormat::Png));
}

fn assert_exact_animation(
    a: impl IntoIterator<
        Item = Result<svelpix_codecs::lossless::animation::Canvas, svelpix_codecs::lossless::Error>,
    >,
    b: impl IntoIterator<
        Item = Result<svelpix_codecs::lossless::animation::Canvas, svelpix_codecs::lossless::Error>,
    >,
) {
    use svelpix_codecs::lossless::animation::{same_shown, walk};
    assert!(
        walk(a, b, |a, b| {
            assert!(same_shown(&a.rgba, &b.rgba));
            Ok(())
        })
        .expect("same shown timing")
    );
}

#[test]
fn lossy_webp_auto_defers_apng_until_gif_fails() {
    use svelpix_codecs::lossless::animation::{Plays, WebpFrames, encode_webp};
    use svelpix_codecs::lossless::webp::AnimatedWebp;
    let make = |alpha| {
        let bytes = animated_webp(false, alpha, &[40, 50, 60]);
        let frames = WebpFrames::new(&bytes, 1 << 26).expect("fixture");
        let lossy =
            encode_webp(96, 64, Plays::Forever, false, 80, frames, || false).expect("lossy WebP");
        assert!(
            AnimatedWebp::parse(&lossy)
                .expect("WebP")
                .frames
                .iter()
                .any(|f| !f.lossless)
        );
        lossy
    };
    let auto = ExportOptions {
        always_convert: true,
        ..conversion_options(ExportFormat::Auto)
    };
    let with_gif = exported(&make(255), &auto);
    assert_eq!(with_gif.format, Some(ExportFormat::Gif));
    assert!(
        with_gif
            .validation
            .checks
            .iter()
            .filter_map(|c| c.detail.as_deref())
            .any(|d| d.contains(
                "png not tried (a lossless or palette copy of a lossy source is larger)"
            ))
    );

    let webp = make(128);
    let fallback = exported(&webp, &auto);
    assert_eq!(fallback.format, Some(ExportFormat::Png));
    assert!(
        fallback
            .validation
            .checks
            .iter()
            .any(|c| c.id == "decoded_pixels_exact")
    );
}

#[test]
fn animated_png_carries_webp_metadata_and_strips_exif_and_xmp() {
    use svelpix_codecs::color::test_profiles;
    use svelpix_codecs::lossless::png::Apng;
    use svelpix_codecs::lossless::{
        Metadata,
        animation::{WebpFrames, with_animation_metadata},
    };
    let tags = Metadata {
        icc: Some(test_profiles::display_p3()),
        exif: Some(EXIF.to_vec()),
        xmp: Some(b"<x:xmpmeta>animation</x:xmpmeta>".to_vec()),
    };
    let webp =
        with_animation_metadata(animated_webp(false, 0, &[40, 50]), &tags).expect("metadata");
    for strip in [false, true] {
        let policy = OptimizationPolicy {
            strip_metadata: strip,
            ..OptimizationPolicy::default()
        };
        let png = run(&webp, &conversion_options(ExportFormat::Png), &policy).expect("APNG");
        let parsed = Apng::parse(&png.bytes).expect("APNG");
        assert!(
            parsed
                .last_comment()
                .expect("comment")
                .contains("format=webp-png")
        );
        let metadata = parsed
            .conversion_metadata(false, 1 << 20)
            .expect("metadata");
        assert_eq!(metadata.icc, tags.icc);
        assert_eq!(metadata.exif, if strip { None } else { tags.exif.clone() });
        assert_eq!(metadata.xmp, if strip { None } else { tags.xmp.clone() });
        let back = run(&png.bytes, &conversion_options(ExportFormat::Webp), &policy).expect("WebP");
        assert_eq!(
            WebpFrames::new(&back.bytes, 1 << 26)
                .expect("WebP")
                .metadata,
            metadata
        );
    }

    let tagged_srgb = Metadata {
        icc: Some(test_profiles::srgb()),
        exif: tags.exif.clone(),
        xmp: tags.xmp.clone(),
    };
    let webp = with_animation_metadata(animated_webp(false, 0, &[40, 50]), &tagged_srgb)
        .expect("sRGB WebP");
    let png = exported(&webp, &conversion_options(ExportFormat::Png));
    let gif = conversion_options(ExportFormat::Gif);
    let defaults = OptimizationPolicy::default();
    let skipped = run(&png.bytes, &gif, &defaults).expect_err("GIF cannot carry EXIF");
    assert_eq!(skipped.reason, ReasonCode::UnsupportedMetadataLayout);
    let strip = OptimizationPolicy {
        strip_metadata: true,
        ..defaults
    };
    let copy = run(&png.bytes, &gif, &strip).expect("GIF without EXIF and XMP");
    assert!(
        Gif::parse(&copy.bytes)
            .expect("GIF")
            .xmp()
            .expect("XMP")
            .is_none()
    );

    let tagged_srgb = Metadata {
        exif: None,
        ..tagged_srgb
    };
    let webp = with_animation_metadata(animated_webp(false, 0, &[40, 50]), &tagged_srgb)
        .expect("sRGB WebP with XMP");
    let png = exported(&webp, &conversion_options(ExportFormat::Png));
    let gif = exported(&png.bytes, &gif);
    assert_eq!(
        Gif::parse(&gif.bytes).expect("GIF").xmp().expect("XMP"),
        tagged_srgb.xmp.as_deref()
    );
}
