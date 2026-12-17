//! Motion Photo XMP and trailing MP4 parsing.
#![no_main]
use libfuzzer_sys::fuzz_target;
use svelpix_container::{jpeg::JpegInventory, motion};

fuzz_target!(|data: &[u8]| {
    if let Ok(inv) = JpegInventory::parse(data) {
        let _ = motion::parse(data, &inv);
    }
});