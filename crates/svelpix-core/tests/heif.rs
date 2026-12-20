#![cfg(windows)]

use std::sync::atomic::AtomicBool;

use svelpix_core::{
    ImageFormat, OptimizationPolicy, OptimizeOutcome, Profile, ReasonCode, optimize,
};
use svelpix_syscodec::{RgbImage, availability, encode_heic};

fn fixture() -> Option<Vec<u8>> {
    if let Err(error) = availability() {
        assert!(
            std::env::var_os("SVELPIX_REQUIRE_HEIC").is_none(),
            "{error}"
        );
        eprintln!("HEIC fixture skipped: {error}");
        return None;
    }
    let (width, height) = (128, 128);
    let pixels = (0..width * height)
        .flat_map(|i| {
            let (x, y) = (i % width, i / width);
            let shade = (x + y + (x * y % 17)) as u8;
            [shade, shade.wrapping_add(15), shade.wrapping_add(30)]
        })
        .collect();
    let mut image = encode_heic(
        &RgbImage {
            width,
            height,
            pixels,
        },
        1.0,
    )
    .expect("WIC fixture");
    // Reserve room for container overhead independently of driver-specific compression sizes.
    image.extend_from_slice(&4096u32.to_be_bytes());
    image.extend_from_slice(b"free");
    image.resize(image.len() + 4088, 0);
    Some(image)
}

#[test]
fn heic_wic_scored_reencode_and_lossless_skip() {
    let Some(image) = fixture() else { return };
    let cancel = AtomicBool::new(false);
    let policy = OptimizationPolicy {
        profile: Profile::Lossless,
        ..OptimizationPolicy::default()
    };
    let result = optimize(&image, &policy, &cancel);
    assert!(
        matches!(result.outcome, OptimizeOutcome::Skipped(ref skip) if skip.reason == ReasonCode::UnsupportedOperation),
        "{result:?}"
    );
    let strict = optimize(&image, &OptimizationPolicy::default(), &cancel);
    assert!(
        matches!(strict.outcome, OptimizeOutcome::Skipped(ref skip)
        if skip.reason == ReasonCode::QualityThresholdNotMet && skip.evaluated.len() == 1),
        "{strict:?}"
    );
    let policy = OptimizationPolicy {
        profile: Profile::MaximumCompression,
        ..OptimizationPolicy::default()
    };
    let result = optimize(&image, &policy, &cancel);
    let OptimizeOutcome::Optimized(output) = result.outcome else {
        panic!("{result:?}")
    };
    assert!(output.selected.score >= policy.profile.min_ssimulacra2());
    assert!(output.validation.all_required_passed());
}

#[test]
fn heic_wic_content_credentials_require_unsigned_copy() {
    let Some(mut image) = fixture() else { return };
    image.extend_from_slice(b"\0\0\0\x08jumb");
    let policy = OptimizationPolicy {
        profile: Profile::MaximumCompression,
        ..OptimizationPolicy::default()
    };
    let cancel = AtomicBool::new(false);
    let result = optimize(&image, &policy, &cancel);
    assert!(
        matches!(result.outcome, OptimizeOutcome::Skipped(skip) if skip.reason == ReasonCode::ContentCredentials)
    );
    let opted_in = OptimizationPolicy {
        unsigned_copies: true,
        ..policy
    };
    let result = optimize(&image, &opted_in, &cancel);
    let OptimizeOutcome::Optimized(output) = result.outcome else {
        panic!("{result:?}")
    };
    assert!(!output.bytes.windows(4).any(|window| window == b"jumb"));
}

#[test]
fn heic_format_disabled_precedes_container_and_codec_checks() {
    let mut policy = OptimizationPolicy::default();
    policy.formats.set(ImageFormat::Heif, false);
    let result = optimize(b"\0\0\x01\0ftypheic", &policy, &AtomicBool::new(false));
    assert!(
        matches!(result.outcome, OptimizeOutcome::Skipped(skip) if skip.reason == ReasonCode::FormatDisabled)
    );
}
