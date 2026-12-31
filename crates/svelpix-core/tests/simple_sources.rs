//! TGA, QOI and Netpbm. Until its module is implemented, a file is recognized and skipped.

use std::sync::atomic::AtomicBool;

use svelpix_core::{
    ExportFormat, ExportOptions, ExportOutcome, ImageFormat, OptimizationPolicy, OptimizeOutcome,
    ReasonCode, ResourceLimits, details, export, formats, inspect, optimize, validate,
};

// The tests of these formats replace this file.

#[test]
fn is_recognized_and_skipped() {
    let policy = OptimizationPolicy::default();
    let cancel = AtomicBool::new(false);
    for (format, data) in [
        (
            ImageFormat::Tga,
            b"\0\0\x02\0\0\0\0\0\0\0\0\0\x01\0\x01\0\x18\0\x01\x02\x03".to_vec(),
        ),
        (
            ImageFormat::Qoi,
            b"qoif\0\0\0\x01\0\0\0\x01\x03\0\xfe\x01\x02\x03\0\0\0\0\0\0\0\x01".to_vec(),
        ),
        (ImageFormat::Pnm, b"P6 1 1 255 abc".to_vec()),
    ] {
        let inspection = inspect(&data, &ResourceLimits::default());
        assert_eq!(inspection.format, format);
        assert_eq!(
            inspection.capability.reason,
            Some(ReasonCode::UnsupportedFormat)
        );
        for policy in [
            policy,
            OptimizationPolicy {
                strip_location: true,
                ..policy
            },
        ] {
            let outcome = optimize(&data, &policy, &cancel).outcome;
            assert!(
                matches!(outcome, OptimizeOutcome::Skipped(ref s) if s.reason == ReasonCode::UnsupportedFormat),
                "{outcome:?}"
            );
            for options in [
                ExportOptions::conversion(ExportFormat::Png),
                ExportOptions::conversion(ExportFormat::Auto),
                ExportOptions::default(),
            ] {
                let outcome = export(&data, &options, &policy, &cancel).outcome;
                assert!(
                    matches!(outcome, ExportOutcome::Skipped(ref s) if s.reason == ReasonCode::UnsupportedFormat),
                    "{outcome:?}"
                );
            }
        }
        assert_eq!(
            validate(&data, &data, &policy).reason,
            Some(ReasonCode::UnsupportedFormat)
        );
        let preview = formats::preview(format, &data, &ResourceLimits::default(), &cancel);
        assert_eq!(
            preview.err().map(|(reason, _)| reason),
            Some(ReasonCode::UnsupportedFormat)
        );
        assert_eq!(details::describe(&data).format, format);
    }
}
