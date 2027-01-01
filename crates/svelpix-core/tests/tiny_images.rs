//! Pictures with a side under 8 pixels are measured on a copy with repeated
//! pixels, instead of failing as if they could not be decoded.

use std::sync::atomic::AtomicBool;

use svelpix_codecs::lossless::{Metadata, png};
use svelpix_core::{
    CustomProfile, ExportFormat, ExportOptions, ExportOutcome, OptimizationPolicy, OptimizeOutcome,
    ReasonCode, Sampling, export, optimize,
};

const SIZES: [(u32, u32); 5] = [(1, 1), (7, 7), (8, 8), (1, 100), (7, 40)];

/// One flat colour, optionally half transparent in its right part.
fn picture(width: u32, height: u32, transparent: bool) -> Vec<u8> {
    let channels: u8 = if transparent { 4 } else { 3 };
    let data = (0..width * height)
        .flat_map(|i| {
            let alpha = if i % width >= width / 2 { 128 } else { 255 };
            [90, 120, 60, alpha]
                .into_iter()
                .take(usize::from(channels))
                .map(svelpix_codecs::resize::from8)
        })
        .collect();
    let samples = svelpix_codecs::Samples {
        width,
        height,
        channels: channels.into(),
        alpha: transparent,
        data,
    };
    png::encode(&samples, 8, 0, &Metadata::default(), None).expect("fixture")
}

/// Neighbouring pixels that differ in every channel.
fn busy(width: u32, height: u32) -> Vec<u8> {
    let data = (0..width * height)
        .flat_map(|i| {
            let (x, y) = (i % width, i / width);
            [
                40 + x * 53 + y * 11,
                90 + x * 7 + y * 71,
                968 - x * 29 - y * 17,
            ]
            .map(|v| svelpix_codecs::resize::from8((v % 256) as u8))
        })
        .collect();
    let samples = svelpix_codecs::Samples {
        width,
        height,
        channels: 3,
        alpha: false,
        data,
    };
    png::encode(&samples, 8, 0, &Metadata::default(), None).expect("fixture")
}

fn run(data: &[u8], options: &ExportOptions) -> ExportOutcome {
    export(
        data,
        options,
        &OptimizationPolicy::default(),
        &AtomicBool::new(false),
    )
    .outcome
}

fn assert_measured(data: &[u8], options: &ExportOptions, size: (u32, u32), label: &str) {
    match run(data, options) {
        ExportOutcome::Exported(copy) => {
            assert_eq!((copy.width.into(), copy.height.into()), size, "{label}");
            assert!(
                copy.score >= options.min_score && copy.score <= 100.0,
                "{label}: score {}",
                copy.score
            );
        }
        ExportOutcome::Skipped(skip) => panic!("{label}: {:?} {}", skip.reason, skip.detail),
    }
}

#[test]
fn lossy_conversion_of_tiny_pictures_is_measured() {
    for format in [
        ExportFormat::Jpeg,
        ExportFormat::Webp,
        ExportFormat::Avif,
        ExportFormat::Jxl,
    ] {
        for (width, height) in SIZES {
            for transparent in [false, true] {
                let mut options = ExportOptions::conversion(format);
                if transparent && format == ExportFormat::Jpeg {
                    options.background = Some([255, 255, 255]);
                }
                assert_measured(
                    &picture(width, height, transparent),
                    &options,
                    (width, height),
                    &format!("{format:?} {width}x{height} transparent={transparent}"),
                );
            }
        }
    }
}

/// libjxl adds patches to some of these, which the checking decoder refuses in
/// a picture under 16 pixels: "too many patches".
#[test]
fn busy_tiny_pictures_become_jpeg_xl() {
    for (width, height) in [(2, 2), (3, 3), (4, 4), (5, 5), (3, 40)] {
        for lossless in [false, true] {
            let options = ExportOptions {
                lossless,
                ..ExportOptions::conversion(ExportFormat::Jxl)
            };
            assert_measured(
                &busy(width, height),
                &options,
                (width, height),
                &format!("{width}x{height} lossless={lossless}"),
            );
        }
    }
}

#[test]
fn resizing_below_eight_pixels_is_measured() {
    let source = picture(64, 32, false);
    for format in [
        ExportFormat::Jpeg,
        ExportFormat::Webp,
        ExportFormat::Avif,
        ExportFormat::Jxl,
    ] {
        let options = ExportOptions {
            max_width: 4,
            max_height: 4,
            ..ExportOptions::conversion(format)
        };
        assert_measured(&source, &options, (4, 2), &format!("{format:?} resized"));
    }
}

/// A size limit and "always convert" both go through the quality search.
#[test]
fn size_limit_and_always_convert_take_tiny_pictures() {
    let source = picture(3, 3, false);
    for format in [ExportFormat::Jpeg, ExportFormat::Webp] {
        for options in [
            ExportOptions {
                max_bytes: Some(4096),
                ..ExportOptions::conversion(format)
            },
            ExportOptions {
                always_convert: true,
                min_score: 100.0,
                ..ExportOptions::conversion(format)
            },
        ] {
            match run(&source, &options) {
                ExportOutcome::Exported(copy) => assert!(copy.score > 80.0, "{}", copy.score),
                ExportOutcome::Skipped(skip) => {
                    panic!("{format:?}: {:?} {}", skip.reason, skip.detail)
                }
            }
        }
    }
}

/// Four flat colours in a grid. A JPEG that stores colour at half resolution
/// cannot keep the edges between them in a thumbnail this small, although its
/// score passes.
#[test]
fn a_thumbnail_with_wrong_colours_is_not_written() {
    let side = 96;
    let data = (0..side * side)
        .flat_map(|i| {
            let quarter = usize::from(i % side >= side / 2) + 2 * usize::from(i / side >= side / 2);
            [[240, 60, 60], [60, 200, 90], [70, 90, 230], [250, 200, 40]][quarter]
                .map(svelpix_codecs::resize::from8)
        })
        .collect();
    let samples = svelpix_codecs::Samples {
        width: side,
        height: side,
        channels: 3,
        alpha: false,
        data,
    };
    let source = png::encode(&samples, 8, 0, &Metadata::default(), None).expect("fixture");
    let jpeg = match run(
        &source,
        &ExportOptions {
            custom: Some(CustomProfile {
                quality: 92,
                adaptive: false,
                sampling: Sampling::HalfBoth,
                ..Default::default()
            }),
            always_convert: true,
            ..ExportOptions::conversion(ExportFormat::Jpeg)
        },
    ) {
        ExportOutcome::Exported(copy) => copy.bytes,
        ExportOutcome::Skipped(skip) => panic!("{:?} {}", skip.reason, skip.detail),
    };
    let thumbnail = |side| ExportOptions {
        max_width: side,
        max_height: side,
        ..ExportOptions::default()
    };
    match run(&jpeg, &thumbnail(8)) {
        ExportOutcome::Skipped(skip) => {
            assert_eq!(skip.reason, ReasonCode::QualityThresholdNotMet);
            assert!(skip.detail.contains("colour channel"), "{}", skip.detail);
        }
        ExportOutcome::Exported(copy) => panic!("written with score {}", copy.score),
    }
    // From 16 pixels on only the score decides, as before.
    match run(&jpeg, &thumbnail(16)) {
        ExportOutcome::Skipped(skip) => {
            assert!(!skip.detail.contains("colour channel"), "{}", skip.detail);
        }
        ExportOutcome::Exported(copy) => assert!(copy.score >= 80.0, "{}", copy.score),
    }
}

/// Lossy copies resized in their own format, and the optimizer on them.
#[test]
fn tiny_lossy_files_are_resized_and_optimized() {
    for format in [
        ExportFormat::Jpeg,
        ExportFormat::Webp,
        ExportFormat::Avif,
        ExportFormat::Jxl,
    ] {
        let ExportOutcome::Exported(copy) =
            run(&picture(7, 7, false), &ExportOptions::conversion(format))
        else {
            panic!("{format:?} fixture");
        };
        let half = ExportOptions {
            max_width: 3,
            max_height: 3,
            ..ExportOptions::default()
        };
        if let ExportOutcome::Skipped(skip) = run(&copy.bytes, &half) {
            assert_ne!(skip.reason, ReasonCode::DecodeFailed, "{}", skip.detail);
        }
        if let OptimizeOutcome::Skipped(skip) = optimize(
            &copy.bytes,
            &OptimizationPolicy::default(),
            &AtomicBool::new(false),
        )
        .outcome
        {
            assert_ne!(skip.reason, ReasonCode::DecodeFailed, "{}", skip.detail);
        }
    }
}

/// The Windows HEIC codec writes nothing under 8 pixels, and a 1x100 picture
/// ended the process.
#[test]
#[cfg(windows)]
fn heic_says_the_picture_is_too_small() {
    // Without the codec, the answer is that HEIC is not available.
    if let Err(error) = svelpix_syscodec::availability() {
        assert!(
            std::env::var_os("SVELPIX_REQUIRE_HEIC").is_none(),
            "{error}"
        );
        eprintln!("HEIC size check skipped: {error}");
        return;
    }
    let options = ExportOptions::conversion(ExportFormat::Heic);
    for (width, height) in [(1, 1), (7, 7), (1, 100), (7, 40)] {
        match run(&picture(width, height, false), &options) {
            ExportOutcome::Skipped(skip) => assert_eq!(
                skip.reason,
                ReasonCode::ImageTooSmall,
                "{width}x{height}: {}",
                skip.detail
            ),
            ExportOutcome::Exported(_) => panic!("{width}x{height} was written"),
        }
    }
}

#[test]
fn a_damaged_tiny_picture_still_fails_to_decode() {
    let mut source = picture(1, 1, false);
    // Keep the PNG signature and header, drop the pixel data.
    source.truncate(33);
    match run(&source, &ExportOptions::conversion(ExportFormat::Webp)) {
        ExportOutcome::Skipped(skip) => assert!(
            matches!(
                skip.reason,
                ReasonCode::DecodeFailed | ReasonCode::InvalidContainer
            ),
            "{:?}",
            skip.reason
        ),
        ExportOutcome::Exported(_) => panic!("a damaged picture was converted"),
    }
}
