#![no_main]

use libfuzzer_sys::fuzz_target;
use svelpix_codecs::lossless::avif::Avif;

// Placeholder until alpha items are read.
fuzz_target!(|data: &[u8]| {
    let _ = Avif::parse(data);
});
