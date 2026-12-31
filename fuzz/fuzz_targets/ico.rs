#![no_main]

use libfuzzer_sys::fuzz_target;
use svelpix_codecs::lossless::ico::Icon;

fuzz_target!(|data: &[u8]| {
    // Let mutations exercise the directory, and wrap a second copy as an
    // entry so mutations reach PNG and DIB parsing with valid offsets.
    const MAX_INPUT: usize = 1 << 20;
    if data.len() > MAX_INPUT {
        return;
    }
    let decode = |bytes: &[u8]| {
        if let Ok(icon) = Icon::parse(bytes) {
            for entry in icon.entries() {
                let _ = entry.picture.samples(16 << 20);
            }
        }
    };
    decode(data);
    if let Some(([width, height], payload)) = data.split_first_chunk::<2>() {
        let fields = [*width, *height, 0, 0, 1, 0, 32, 0];
        if let Ok(icon) = svelpix_codecs::lossless::ico::pack(&[(fields, payload.into())]) {
            decode(&icon);
        }
    }
});
