#![no_main]

use libfuzzer_sys::fuzz_target;
use svelpix_codecs::lossless::avif::Avif;

// The AVIF container with its alpha item, and both AV1 planes of small images.
fuzz_target!(|data: &[u8]| {
    let Ok(avif) = Avif::parse(data) else {
        return;
    };
    let (width, height) = avif.dimensions;
    if u64::from(width) * u64::from(height) <= 1 << 20
        && let Ok(raster) = avif.decode()
    {
        let _ = raster.conversion_samples();
        let _ = raster.visible_rgb();
    }
});
