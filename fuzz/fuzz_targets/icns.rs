#![no_main]

use std::borrow::Cow;

use libfuzzer_sys::fuzz_target;
use svelpix_codecs::lossless::Block;
use svelpix_codecs::lossless::icns::{self, Icon};
use svelpix_container::location;

/// The types whose data is read: PNG entries, variants and the contents.
const WRAPPERS: [[u8; 4]; 4] = [*b"ic07", *b"ic09", *b"slct", [0xFD, 0xD9, 0x2F, 0xA8]];

fuzz_target!(|data: &[u8]| {
    const MAX_INPUT: usize = 1 << 20;
    if data.len() > MAX_INPUT {
        return;
    }
    let read = |bytes: &[u8]| {
        let _ = icns::decode(bytes, 16 << 20);
        let Ok(icon) = Icon::parse(bytes) else {
            return;
        };
        for entry in icon.entries() {
            if let Some(png) = entry.picture {
                let _ = png.samples(16 << 20);
            }
        }
        let mut edit = |block, bytes: &mut [u8]| {
            match block {
                Block::Exif => location::exif(bytes),
                Block::Xmp => location::xmp(bytes),
                Block::Photoshop => location::photoshop(bytes),
            }
            .map_err(|error| error.0)
        };
        let _ = icon.check_copied_location(&mut edit);
        // What was read can be written and read again, the same size.
        let entries: Vec<_> = icon
            .entries()
            .iter()
            .map(|entry| (entry.kind, Cow::Borrowed(entry.data)))
            .collect();
        let packed = icns::pack(&entries).expect("pack what was read");
        assert_eq!(packed.len(), bytes.len());
        Icon::parse(&packed).expect("read what was packed");
    };
    read(data);
    // Wrap the input as one entry, with and without a table of contents, so
    // that mutations reach the entry readers past a valid header.
    if let Some((&pick, payload)) = data.split_first() {
        let kind = WRAPPERS[usize::from(pick) % WRAPPERS.len()];
        let mut entries = vec![(kind, Cow::Borrowed(payload))];
        if pick & 0x80 != 0 {
            entries.insert(0, (icns::TOC, Cow::Borrowed(&[][..])));
        }
        if let Ok(icon) = icns::pack(&entries) {
            read(&icon);
        }
    }
});
