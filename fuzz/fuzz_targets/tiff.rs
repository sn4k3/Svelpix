#![no_main]

use libfuzzer_sys::fuzz_target;
use svelpix_codecs::lossless::tiff::Tiff;

const BUDGET: u64 = 1 << 20;

fuzz_target!(|data: &[u8]| {
    if let Ok(tiff) = Tiff::parse(data) {
        assert!(tiff.metadata_equal(&tiff, false));
        let _ = tiff.decode(BUDGET);
        let _ = tiff.samples(BUDGET);
        let _ = tiff.orientation();
        let _ = tiff.has_removable_metadata();
        let _ = tiff.conversion_metadata(false);
        let _ = tiff.conversion_metadata(true);
    }

    if let Ok(tiff) = Tiff::parse_conversion_output(data) {
        assert!(tiff.metadata_equal(&tiff, false));
        let _ = tiff.decode(BUDGET);
        let _ = tiff.samples(BUDGET);
        let _ = tiff.orientation();
        let _ = tiff.has_removable_metadata();
        let _ = tiff.conversion_metadata(false);
        let _ = tiff.conversion_metadata(true);
    }
});
