//! Conversion and refusal tests using synthetic TGA, QOI and Netpbm rasters.

use std::sync::atomic::AtomicBool;

use svelpix_codecs::{Samples, lossless::png::Png};
use svelpix_core::{
    ExportFormat, ExportOptions, ExportOutcome, ImageFormat, OptimizationPolicy, OptimizeOutcome,
    ReasonCode, ResourceLimits, export, formats, inspect, optimize,
};

fn samples(width: u32, height: u32, channels: usize, pixels: &[u8]) -> Samples {
    Samples {
        width,
        height,
        channels,
        alpha: matches!(channels, 2 | 4),
        data: pixels.iter().map(|&v| u16::from(v) * 257).collect(),
    }
}

fn converts(format: ImageFormat, data: &[u8], expected: &Samples) {
    let policy = OptimizationPolicy::default();
    let cancel = AtomicBool::new(false);
    let inspection = inspect(data, &policy.limits);
    assert_eq!(inspection.format, format);
    assert_eq!(
        inspection.dimensions,
        Some((expected.width, expected.height))
    );
    assert_eq!(
        inspection.capability.reason,
        Some(ReasonCode::UnsupportedFormat)
    );
    let preview = formats::preview(format, data, &policy.limits, &cancel).expect("preview");
    assert_eq!(&preview.samples, expected);
    assert_eq!(preview.orientation, None);
    let result = export(
        data,
        &ExportOptions::conversion(ExportFormat::Png),
        &policy,
        &cancel,
    );
    let ExportOutcome::Exported(output) = result.outcome else {
        panic!("{:?}", result.outcome);
    };
    let (decoded, _) = Png::parse(&output.bytes)
        .expect("PNG")
        .samples(policy.limits.memory_budget_bytes)
        .expect("decode exported PNG");
    assert!(decoded.same_pixels(expected), "{decoded:?} != {expected:?}");
}

fn refuses(format: ImageFormat, data: &[u8], reason: ReasonCode, limits: ResourceLimits) {
    let policy = OptimizationPolicy {
        limits,
        ..Default::default()
    };
    let cancel = AtomicBool::new(false);
    let inspection = inspect(data, &limits);
    assert_eq!(inspection.format, format);
    assert_eq!(inspection.capability.reason, Some(reason), "{inspection:?}");
    assert_eq!(inspection.dimensions, None);
    let failure =
        formats::preview(format, data, &limits, &cancel).expect_err("preview must refuse");
    assert_eq!(failure.0, reason, "{failure:?}");
    let outcome = export(
        data,
        &ExportOptions::conversion(ExportFormat::Png),
        &policy,
        &cancel,
    )
    .outcome;
    assert!(
        matches!(outcome, ExportOutcome::Skipped(ref skip) if skip.reason == reason),
        "{outcome:?}"
    );
}

fn qoi(width: u32, channels: u8, space: u8, ops: &[u8]) -> Vec<u8> {
    [
        b"qoif".as_slice(),
        &width.to_be_bytes(),
        &1u32.to_be_bytes(),
        &[channels, space],
        ops,
        b"\0\0\0\0\0\0\0\x01",
    ]
    .concat()
}

fn tga(kind: u8, depth: u8, desc: u8, width: u16, height: u16, pixels: &[u8]) -> Vec<u8> {
    let mut header = [0; 18];
    header[2] = kind;
    header[12..14].copy_from_slice(&width.to_le_bytes());
    header[14..16].copy_from_slice(&height.to_le_bytes());
    header[16] = depth;
    header[17] = desc;
    [header.as_slice(), pixels].concat()
}

fn footer(data: &mut Vec<u8>, extension: u32, developer: u32) {
    data.extend(extension.to_le_bytes());
    data.extend(developer.to_le_bytes());
    data.extend(b"TRUEVISION-XFILE.\0");
}

#[test]
fn tga_all_origins_and_color_depths() {
    // Display order is red, green, blue, white. Alpha is 0, 255, 255, 0.
    let colors = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255]];
    for (origin, order) in [
        (0, [2, 3, 0, 1]),
        (16, [3, 2, 1, 0]),
        (32, [0, 1, 2, 3]),
        (48, [1, 0, 3, 2]),
    ] {
        for (depth, alpha) in [(15, 0), (16, 0), (16, 1), (24, 0), (32, 0), (32, 8)] {
            let rgba = |i: usize| {
                let [r, g, b] = colors[i];
                let a = if alpha == 0 || matches!(i, 1 | 2) {
                    255
                } else {
                    0
                };
                [r, g, b, a]
            };
            let mut stored = Vec::new();
            for i in order {
                let [r, g, b, a] = rgba(i);
                match depth {
                    15 | 16 => {
                        let packed = (u16::from(a >> 7) << 15)
                            | (u16::from(r >> 3) << 10)
                            | (u16::from(g >> 3) << 5)
                            | u16::from(b >> 3);
                        stored.extend(packed.to_le_bytes());
                    }
                    24 => stored.extend([b, g, r]),
                    _ => stored.extend([b, g, r, a]),
                }
            }
            let channels = if alpha == 0 { 3 } else { 4 };
            let expected: Vec<_> = (0..4)
                .flat_map(|i| rgba(i).into_iter().take(channels))
                .collect();
            for kind in [2, 10] {
                let body = if kind == 2 {
                    stored.clone()
                } else {
                    [&[3], stored.as_slice()].concat()
                };
                converts(
                    ImageFormat::Tga,
                    &tga(kind, depth, origin | alpha, 2, 2, &body),
                    &samples(2, 2, channels, &expected),
                );
            }
        }
    }
}

#[test]
fn tga_indexed_and_grayscale_raw_and_rle() {
    for (kind, depth) in [(1, 8), (1, 16), (9, 8), (9, 16)] {
        let index = if depth == 8 { &[9][..] } else { &[9, 0][..] };
        let raster = if kind == 1 {
            [index, index].concat()
        } else {
            [&[0x81], index].concat()
        };
        let mut data = tga(kind, depth, 32, 2, 1, &[0, 1]);
        data[1] = 1;
        data[3] = 9;
        data[5] = 1;
        data[7] = 15;
        data.extend(raster);
        converts(
            ImageFormat::Tga,
            &data,
            &samples(2, 1, 3, &[0, 66, 0, 0, 66, 0]),
        );
    }
    for (kind, depth, alpha, pixel) in [
        (3, 8, 0, &[33][..]),
        (3, 16, 8, &[27, 128]),
        (11, 8, 0, &[33][..]),
        (11, 16, 8, &[27, 128]),
    ] {
        let body = if kind == 3 {
            [pixel, pixel].concat()
        } else {
            [&[0x81], pixel].concat()
        };
        converts(
            ImageFormat::Tga,
            &tga(kind, depth, 32 | alpha, 2, 1, &body),
            &samples(2, 1, pixel.len(), &[pixel, pixel].concat()),
        );
    }
    let mut data = tga(2, 32, 40, 1, 1, &[4, 3, 2, 1]);
    let offset = data.len() as u32;
    let mut extension = [0; 495];
    extension[..2].copy_from_slice(&495u16.to_le_bytes());
    extension[494] = 3;
    data.extend(extension);
    footer(&mut data, offset, 0);
    converts(ImageFormat::Tga, &data, &samples(1, 1, 4, &[2, 3, 4, 1]));
}

#[test]
fn qoi_pixel_operations_and_alpha() {
    // Initial RUN, RGB, INDEX for initial black, DIFF +1/+1/+1, LUMA +2/+2/+2.
    let data = qoi(5, 3, 0, &[0xc0, 0xfe, 2, 3, 4, 53, 0x7f, 0xa2, 0x88]);
    converts(
        ImageFormat::Qoi,
        &data,
        &samples(5, 1, 3, &[0, 0, 0, 2, 3, 4, 0, 0, 0, 1, 1, 1, 3, 3, 3]),
    );
    let data = qoi(2, 4, 0, &[0, 0xff, 20, 40, 60, 128]);
    converts(
        ImageFormat::Qoi,
        &data,
        &samples(2, 1, 4, &[0, 0, 0, 0, 20, 40, 60, 128]),
    );
}

#[test]
fn netpbm_types_and_sample_depths() {
    for (data, channels, pixels) in [
        (&b"P1 # header\n3 1\n01# raster\n0 # end\n"[..], 1, &[255, 0, 255][..]),
        (b"P2 3 1 1\n1 0 # middle\n1", 1, &[255, 0, 255]),
        (b"P3 1 1 255\n17 34 51", 3, &[17, 34, 51]),
        (b"P4 3 1\n\x40", 1, &[255, 0, 255]),
        (b"P5 3 1 255\n\n# ", 1, &[10, 35, 32]),
        (b"P6 1 1 255\nabc", 3, b"abc"),
        (b"P7\r\nWIDTH 1\r\nHEIGHT 1\r\nDEPTH 4\r\nMAXVAL 255\r\nTUPLTYPE RGB_ALPHA\r\nENDHDR\r\nabcz", 4, b"abcz"),
        (b"P7\nWIDTH 1\nHEIGHT 1\nDEPTH 2\nMAXVAL 1\nTUPLTYPE BLACKANDWHITE_ALPHA\nENDHDR\n\x00\x01", 2, &[0, 255]),
    ] {
        converts(ImageFormat::Pnm, data, &samples((pixels.len() / channels) as u32, 1, channels, pixels));
    }

    for (data, channels, values) in [
        (&b"P2 2 1 65535\n1 4660"[..], 1, &[1, 4660][..]),
        (b"P5 2 1 65535\n\0\x01\x12\x34", 1, &[1, 4660]),
        (b"P6 1 1 65535\n\0\x01\x12\x34\xfe\xff", 3, &[1, 4660, 65279]),
        (b"P7\nWIDTH 1\nHEIGHT 1\nDEPTH 2\nMAXVAL 65535\nTUPLTYPE GRAYSCALE_ALPHA\nENDHDR\n\x12\x34\x89\xab", 2, &[4660, 35243]),
    ] {
        converts(ImageFormat::Pnm, data, &Samples {
            width: (values.len() / channels) as u32,
            height: 1, channels, alpha: channels == 2, data: values.to_vec(),
        });
    }
}

#[test]
fn malformed_or_ambiguous_files_are_refused() {
    use ReasonCode as R;
    let limits = ResourceLimits::default();
    let mut overrun = tga(10, 24, 32, 1, 1, &[0x81, 1, 2, 3]);
    footer(&mut overrun, 0, 0);
    let mut developer = tga(2, 24, 32, 1, 1, &[1, 2, 3]);
    footer(&mut developer, 0, 21);
    let mut tail = tga(2, 24, 32, 1, 1, &[1, 2, 3, 4]);
    footer(&mut tail, 0, 0);
    let mut premultiplied = tga(2, 32, 40, 1, 1, &[1, 2, 3, 4]);
    let ext = premultiplied.len() as u32;
    let mut extension = [0; 495];
    extension[..2].copy_from_slice(&495u16.to_le_bytes());
    extension[494] = 4;
    premultiplied.extend(extension);
    footer(&mut premultiplied, ext, 0);
    let mut bad_end = qoi(1, 3, 0, &[0xc0]);
    *bad_end.last_mut().expect("end marker") = 2;
    let mut qoi_tail = qoi(1, 3, 0, &[0xc0]);
    qoi_tail.push(0);
    for (format, data, reason) in [
        (ImageFormat::Tga, overrun, R::InvalidContainer),
        (ImageFormat::Tga, developer, R::UnknownAuxiliaryData),
        (ImageFormat::Tga, tail, R::UnknownAuxiliaryData),
        (ImageFormat::Tga, premultiplied, R::UnsupportedOperation),
        (
            ImageFormat::Tga,
            tga(2, 32, 32, 1, 1, &[1, 2, 3, 8]),
            R::UnsupportedOperation,
        ),
        (
            ImageFormat::Qoi,
            qoi(1, 3, 1, &[0xc0]),
            // Declared linear: no profile or setting would help.
            R::UnsupportedOperation,
        ),
        (ImageFormat::Qoi, bad_end, R::InvalidContainer),
        (ImageFormat::Qoi, qoi_tail, R::UnknownAuxiliaryData),
        (ImageFormat::Qoi, qoi(1, 3, 0, &[0xc1]), R::InvalidContainer),
        (
            ImageFormat::Qoi,
            qoi(1, 3, 0, &[0]),
            R::UnsupportedOperation,
        ),
        (
            ImageFormat::Pnm,
            b"P5 1 1 255 xP4 1 1\n\0".to_vec(),
            R::MultipleImagesUnsupported,
        ),
        (
            ImageFormat::Pnm,
            b"P5 1 1 255 xjunk".to_vec(),
            R::UnknownAuxiliaryData,
        ),
        (
            ImageFormat::Pnm,
            b"P2 1 1 7 1".to_vec(),
            R::UnsupportedOperation,
        ),
        (
            ImageFormat::Pnm,
            b"P5 1 1 1 \x02".to_vec(),
            R::InvalidContainer,
        ),
        (
            ImageFormat::Pnm,
            b"P6 1 1 255 xy".to_vec(),
            R::InvalidContainer,
        ),
        (
            ImageFormat::Pnm,
            b"P7\n WIDTH \nENDHDR\n".to_vec(),
            R::InvalidContainer,
        ),
    ] {
        refuses(format, &data, reason, limits);
    }
    assert_eq!(
        inspect(b"PF\n1 1\n-1.0\n", &limits).format,
        ImageFormat::Unknown
    );
}

#[test]
fn oversized_inputs_and_working_memory_are_rejected() {
    let mut tga_large = tga(10, 24, 32, u16::MAX, u16::MAX, &[]);
    footer(&mut tga_large, 0, 0);
    for (format, data) in [
        (ImageFormat::Tga, tga_large),
        (ImageFormat::Qoi, qoi(u32::MAX, 4, 0, &[])),
        (ImageFormat::Pnm, b"P6 65535 65535 65535\n".to_vec()),
    ] {
        refuses(
            format,
            &data,
            ReasonCode::ResourceLimit,
            ResourceLimits::default(),
        );
    }

    let data = qoi(1, 3, 0, &[0xc0]);
    for limits in [
        ResourceLimits {
            memory_budget_bytes: 4096,
            ..Default::default()
        },
        ResourceLimits {
            max_pixels: 0,
            ..Default::default()
        },
        ResourceLimits {
            max_file_bytes: 14,
            ..Default::default()
        },
    ] {
        refuses(ImageFormat::Qoi, &data, ReasonCode::ResourceLimit, limits);
    }
}

#[test]
fn optimization_and_resize_still_skip_conversion_sources() {
    let cancel = AtomicBool::new(false);
    for data in [
        tga(2, 24, 32, 1, 1, &[3, 2, 1]),
        qoi(1, 3, 0, &[0xc0]),
        b"P6 1 1 255 abc".to_vec(),
    ] {
        let policy = OptimizationPolicy::default();
        let outcome = optimize(&data, &policy, &cancel).outcome;
        assert!(
            matches!(outcome, OptimizeOutcome::Skipped(ref skip) if skip.reason == ReasonCode::UnsupportedFormat)
        );
        let outcome = export(&data, &ExportOptions::default(), &policy, &cancel).outcome;
        assert!(
            matches!(outcome, ExportOutcome::Skipped(ref skip) if skip.reason == ReasonCode::UnsupportedFormat)
        );
    }
}
