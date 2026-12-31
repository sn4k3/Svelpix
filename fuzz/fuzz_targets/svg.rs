#![no_main]

use std::sync::atomic::AtomicBool;

use libfuzzer_sys::fuzz_target;
use svelpix_codecs::lossless::svg::{Svg, View};

// The guard, the optimizer, its check and a small rendering.
fuzz_target!(|data: &[u8]| {
    let Ok(svg) = Svg::parse(data) else {
        return;
    };
    let cancel = AtomicBool::new(false);
    let (budget, pixels) = (256 << 20, 1 << 20);
    let _ = svg.xmp();
    let _ = svg.embedded_pictures();
    let _ = svg.metadata_ranges();
    let view = View {
        width: 64,
        height: 64,
        crop: None,
    };
    let _ = svg.render(&[view], budget, pixels, &cancel);
    for round in [false, true] {
        let Ok(text) = svg.optimize(round, false) else {
            continue;
        };
        let stored = svg.store(&text).expect("an accepted document can be written");
        let copy = Svg::parse(&stored).expect("the optimizer keeps documents readable");
        let _ = svg.verify(&copy, round, false, budget, pixels, &cancel);
    }
});
