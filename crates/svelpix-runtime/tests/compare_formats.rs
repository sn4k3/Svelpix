use std::sync::atomic::{AtomicBool, Ordering};

use svelpix_codecs::lossless::{Metadata, png};
use svelpix_codecs::{
    ChromaSampling, JpegEncodeParams, QuantTables, Samples, encode_jpeg, synthetic,
};
use svelpix_core::{ExportFormat, ImageFormat, Profile, ReasonCode, ResizeRules, sniff_format};
use svelpix_runtime::compare_formats::{ComparisonSource, TARGETS, same_conversion};
use svelpix_runtime::settings::{ConvertDestination, ResizeChoice};
use svelpix_runtime::{DiscoveredFile, FileStatus, MemoryBudget, Settings, process_file};

#[test]
fn trials_match_written_conversions_and_do_not_create_files() {
    let dir = tempfile::tempdir().expect("temp directory");
    let mut settings = Settings::default();
    settings.convert.copy_destination = ConvertDestination::Folder;
    settings.convert.output_dir = Some(dir.path().join("copies"));
    settings.convert.strip_metadata = true;
    settings.convert.only_smaller = false;
    settings.convert.max_copy_bytes = Some(128 * 1024);
    settings.resize_profiles.insert(
        "Small".into(),
        ResizeRules {
            long_edge: 80,
            ..ResizeRules::default()
        },
    );
    settings.convert.active_resize = Some(ResizeChoice::Custom("Small".into()));

    let image = synthetic::photo_like(96, 72);
    let jpeg = encode_jpeg(
        &image,
        &JpegEncodeParams {
            quality: 95,
            sampling: ChromaSampling { h: 2, v: 2 },
            tables: QuantTables::AnnexK,
            progressive: false,
        },
    )
    .expect("encode JPEG");
    let png = png::encode(
        &Samples {
            width: u32::from(image.width),
            height: u32::from(image.height),
            channels: 3,
            alpha: false,
            data: image
                .pixels
                .iter()
                .map(|&sample| u16::from(sample) * 257)
                .collect(),
        },
        8,
        1,
        &Metadata::default(),
        None,
    )
    .expect("encode PNG");
    let paths = [
        (dir.path().join("photo.jpg"), jpeg),
        (dir.path().join("photo.png"), png),
    ];
    for (path, data) in &paths {
        std::fs::write(path, data).expect("write fixture");
    }

    let cancel = AtomicBool::new(false);
    let mut trials = Vec::new();
    for (index, (path, _)) in paths.iter().enumerate() {
        let source = ComparisonSource::read(path, settings.clone(), &cancel).expect("read source");
        for target in TARGETS {
            if target.image_format() == source.format() {
                assert_eq!(
                    source.convert(target, settings.convert_profile(), &cancel),
                    Err(ReasonCode::ConversionSameFormat)
                );
            } else if (index == 0) != (target == ExportFormat::Jpeg) {
                trials.push((
                    path,
                    target,
                    source.convert(target, settings.convert_profile(), &cancel),
                ));
            }
        }
    }
    assert_eq!(trials.len(), TARGETS.len());
    assert_eq!(
        std::fs::read_dir(dir.path())
            .expect("read temp directory")
            .count(),
        paths.len()
    );
    for (path, data) in &paths {
        assert_eq!(&std::fs::read(path).expect("read original"), data);
    }

    for (path, format, trial) in trials {
        if !format.supported() {
            assert_eq!(trial, Err(ReasonCode::CodecUnavailable));
            continue;
        }
        let req = settings
            .convert_request(vec![path.clone()], format, settings.convert_profile())
            .expect("normal Convert request");
        let source = DiscoveredFile {
            path: path.clone(),
            relative: path.file_name().expect("fixture name").into(),
        };
        let result = process_file(
            1,
            &source,
            &req,
            &MemoryBudget::new(req.policy.limits.memory_budget_bytes),
            &cancel,
        );
        match trial {
            Ok(trial) => {
                assert_eq!(
                    result.status,
                    FileStatus::Exported,
                    "{format:?}: {result:?}"
                );
                let written =
                    std::fs::read(result.output_path.expect("copy path")).expect("copy bytes");
                if format == ExportFormat::Heic {
                    // The system encoder can embed non-deterministic container bytes.
                    assert_eq!(sniff_format(&written), ImageFormat::Heif);
                    assert!(
                        result
                            .validation
                            .expect("written validation")
                            .all_required_passed()
                    );
                    assert!(trial.validation.all_required_passed());
                } else {
                    assert_eq!(trial.bytes, written, "{format:?}");
                }
            }
            Err(reason) => assert_eq!(result.reason, Some(reason), "{format:?}: {result:?}"),
        }
    }
}

#[test]
fn alpha_refusals_and_cancellation_have_engine_reasons() {
    let dir = tempfile::tempdir().expect("temp directory");
    let path = dir.path().join("alpha.png");
    let data = png::encode(
        &Samples {
            width: 16,
            height: 16,
            channels: 4,
            alpha: true,
            data: [65535, 32768, 0, 16448].repeat(16 * 16),
        },
        8,
        1,
        &Metadata::default(),
        None,
    )
    .expect("encode transparent fixture");
    std::fs::write(&path, data).expect("write fixture");
    let cancel = AtomicBool::new(false);
    let source = ComparisonSource::read(&path, Settings::default(), &cancel).expect("read");
    assert_eq!(
        source.convert(ExportFormat::Jpeg, Profile::Balanced, &cancel),
        Err(ReasonCode::ConversionAlphaUnsupported)
    );
    cancel.store(true, Ordering::Relaxed);
    assert_eq!(
        source.convert(ExportFormat::Webp, Profile::Balanced, &cancel),
        Err(ReasonCode::Cancelled)
    );
    assert!(matches!(
        ComparisonSource::read(&path, Settings::default(), &cancel),
        Err(ReasonCode::Cancelled)
    ));
}

#[test]
fn profiles_share_only_results_that_are_the_same() {
    use Profile::{Balanced, HighCompression, Lossless, MaximumQuality};
    let dir = tempfile::tempdir().expect("temp directory");
    let path = dir.path().join("photo.jpg");
    let params = JpegEncodeParams {
        quality: 95,
        sampling: ChromaSampling { h: 2, v: 2 },
        tables: QuantTables::AnnexK,
        progressive: false,
    };
    let jpeg = encode_jpeg(&synthetic::photo_like(96, 72), &params).expect("encode JPEG");
    std::fs::write(&path, jpeg).expect("write fixture");
    let cancel = AtomicBool::new(false);
    let source = ComparisonSource::read(&path, Settings::default(), &cancel).expect("read");
    for (format, a, b, exact) in [
        (ExportFormat::Png, Balanced, HighCompression, true),
        (ExportFormat::Bmp, Lossless, Balanced, true),
        (ExportFormat::Gif, Lossless, MaximumQuality, false),
    ] {
        assert!(same_conversion(format, a, b, exact), "{format:?}");
        assert_eq!(
            source.convert(format, a, &cancel),
            source.convert(format, b, &cancel),
            "{format:?}"
        );
    }
    assert!(!same_conversion(
        ExportFormat::Png,
        Balanced,
        HighCompression,
        false
    ));
    assert!(!same_conversion(
        ExportFormat::Webp,
        Balanced,
        HighCompression,
        false
    ));
    assert!(!same_conversion(
        ExportFormat::Webp,
        Lossless,
        MaximumQuality,
        true
    ));
}
