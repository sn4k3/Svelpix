//! JPEG marker inventory, container signals (XMP, MPF, ICC, trailing data)
//! and quantization-table quality estimation.
#![no_main]
use libfuzzer_sys::fuzz_target;
use svelpix_container::{analyze, jpeg::JpegInventory, quant};

fuzz_target!(|data: &[u8]| {
    if let Ok(inv) = JpegInventory::parse(data) {
        let _ = analyze(data, &inv);
        let _ = quant::estimate_quality(data, &inv);
        let _ = inv.icc_profile(data);
        let _ = inv.metadata_prefix_end();
        let _ = inv.metadata_is_leading();
    }
});