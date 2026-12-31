#![no_main]

use libfuzzer_sys::fuzz_target;

// Placeholder until the format has its own parser: detection and the full
// inspection of whatever is found.
fuzz_target!(|data: &[u8]| {
    let _ = svelpix_core::inspect(data, &svelpix_core::ResourceLimits::default());
});
