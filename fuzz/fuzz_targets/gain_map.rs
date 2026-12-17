//! UltraHDR / ISO 21496-1 gain map and MPF parsing.
#![no_main]
use libfuzzer_sys::fuzz_target;
use svelpix_container::{gainmap, jpeg::JpegInventory};

fuzz_target!(|data: &[u8]| {
    if let Ok(inv) = JpegInventory::parse(data)
        && let Ok(hdr) = gainmap::parse(data, &inv)
    {
        let _ = gainmap::retarget_fields(&hdr.mpf);
    }
});