#![no_main]

use libfuzzer_sys::fuzz_target;
use svelpix_codecs::lossless::tiff::Tiff;

// Placeholder until multi-page files are read.
fuzz_target!(|data: &[u8]| {
    let _ = Tiff::parse(data);
});
