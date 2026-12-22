#![no_main]

use libfuzzer_sys::fuzz_target;
use svelpix_codecs::lossless::bmp::Bmp;

fuzz_target!(|data: &[u8]| {
    if let Ok(bmp) = Bmp::parse(data) {
        let _ = bmp.samples(1 << 20);
    }
});
