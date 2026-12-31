#![no_main]

use libfuzzer_sys::fuzz_target;
use svelpix_codecs::lossless::tiff::TiffDocument;

fuzz_target!(|data: &[u8]| {
    const BUDGET: u64 = 32 << 20;
    if let Ok(document) = TiffDocument::parse(data)
        && document.check_limits(65_536, BUDGET).is_ok()
        && let Ok(output) = document.optimize(BUDGET, false, || false)
    {
        let back = TiffDocument::parse(&output).expect("rewritten TIFF must parse");
        assert!(document.metadata_equal(&back, false));
        if back.check_limits(65_536, BUDGET).is_ok() {
            assert!(document.samples_equal(&back, BUDGET, || false).unwrap());
        }
    }
});
