//! The "Drop unrecognised metadata" strippers and the GIF XMP writer, on
//! untrusted input. Besides not panicking, each stripper must only shrink
//! the file, remove what it reports, leave nothing more to remove, and hand
//! its result to the same parser every other file faces.
#![no_main]

use libfuzzer_sys::fuzz_target;
use svelpix_codecs::lossless::{gif, gif::Gif, jxl, jxl::Jxl, webp, webp::Webp};

type Strip = fn(&[u8]) -> Option<(Vec<u8>, usize)>;

fn check(data: &[u8], strip: Strip, parse: impl Fn(&[u8])) {
    if let Some((cleaned, dropped)) = strip(data) {
        assert!(dropped > 0, "reported nothing removed");
        assert!(cleaned.len() < data.len(), "did not shrink");
        assert!(strip(&cleaned).is_none(), "not idempotent");
        parse(&cleaned);
    }
}

fuzz_target!(|data: &[u8]| {
    check(data, gif::without_unknown_applications, |bytes| {
        let _ = Gif::parse(bytes);
    });
    check(data, webp::without_unknown_chunks, |bytes| {
        let _ = Webp::parse(bytes);
    });
    check(data, jxl::without_unknown_boxes, |bytes| {
        let _ = Jxl::parse(bytes);
    });
    if let Ok(parsed) = Gif::parse(data) {
        let _ = parsed.xmp();
        if let Ok(written) = parsed.with_xmp(b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"/>") {
            let copy = Gif::parse(&written).expect("written GIF parses");
            assert!(copy.xmp().expect("XMP reads").is_some());
        }
    }
});
