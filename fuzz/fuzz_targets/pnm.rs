#![no_main]

use std::sync::atomic::AtomicBool;

use libfuzzer_sys::fuzz_target;
use svelpix_core::{ImageFormat, ResourceLimits, formats};

fuzz_target!(|data: &[u8]| {
    let limits = ResourceLimits {
        max_file_bytes: 1024 * 1024,
        max_pixels: 128 * 1024,
        memory_budget_bytes: 32 * 1024 * 1024,
    };
    let _ = formats::preview(ImageFormat::Pnm, data, &limits, &AtomicBool::new(false));
});
