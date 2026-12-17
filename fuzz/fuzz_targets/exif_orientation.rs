//! EXIF (TIFF) orientation parsing on arbitrary bytes.
#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = svelpix_container::exif::orientation(data);
});