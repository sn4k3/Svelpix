//! Full inspection, as every interface runs it on untrusted input.
#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = svelpix_core::inspect(data, &svelpix_core::ResourceLimits::default());
});