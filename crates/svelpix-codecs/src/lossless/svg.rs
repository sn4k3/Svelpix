//! SVG and SVGZ: detection, and later the guard, renderer and optimizer.

use std::io::Read as _;

// The renderer this module will use.
use resvg as _;

/// How far into a file (or its inflated start) the root element is looked for.
const SNIFF_BYTES: usize = 64 << 10;

/// Whether `data` is an SVG document, gzipped or not. UTF-16 is not
/// recognized. Says nothing about whether it is safe to read.
pub fn sniff(data: &[u8]) -> bool {
    if data.starts_with(&[0x1f, 0x8b, 8]) {
        let mut head = Vec::new();
        // A stream that ends or breaks early still shows what was read.
        let _ = flate2::read::GzDecoder::new(data)
            .take(SNIFF_BYTES as u64)
            .read_to_end(&mut head);
        has_svg_root(&head)
    } else {
        has_svg_root(&data[..data.len().min(SNIFF_BYTES)])
    }
}

/// Skip what may precede the root element, then look at its name.
fn has_svg_root(head: &[u8]) -> bool {
    let mut rest = head.strip_prefix(b"\xef\xbb\xbf").unwrap_or(head);
    loop {
        rest = rest.trim_ascii_start();
        let skipped = if let Some(after) = rest.strip_prefix(b"<?") {
            skip_past(after, b"?>")
        } else if let Some(after) = rest.strip_prefix(b"<!--") {
            skip_past(after, b"-->")
        } else if let Some(after) = rest.strip_prefix(b"<!DOCTYPE") {
            skip_doctype(after)
        } else {
            break;
        };
        let Some(after) = skipped else {
            return false;
        };
        rest = after;
    }
    let Some(name) = rest.strip_prefix(b"<") else {
        return false;
    };
    let Some(end) = name
        .iter()
        .position(|&b| b.is_ascii_whitespace() || matches!(b, b'/' | b'>'))
    else {
        return false;
    };
    let name = &name[..end];
    match name.iter().position(|&b| b == b':') {
        Some(colon) => colon > 0 && &name[colon + 1..] == b"svg",
        None => name == b"svg",
    }
}

fn skip_past<'a>(data: &'a [u8], end: &[u8]) -> Option<&'a [u8]> {
    let at = data.windows(end.len()).position(|w| w == end)?;
    data.get(at + end.len()..)
}

/// The rest after a DOCTYPE declaration, internal subset included.
fn skip_doctype(data: &[u8]) -> Option<&[u8]> {
    let mut quote = None;
    let mut subset = false;
    let mut at = 0;
    while let Some(&byte) = data.get(at) {
        match quote {
            Some(open) if byte == open => quote = None,
            Some(_) => {}
            None if subset && data[at..].starts_with(b"<!--") => {
                let rest = skip_past(&data[at + 4..], b"-->")?;
                at = data.len() - rest.len();
                continue;
            }
            None => match byte {
                b'"' | b'\'' => quote = Some(byte),
                b'[' => subset = true,
                b']' => subset = false,
                b'>' if !subset => return data.get(at + 1..),
                _ => {}
            },
        }
        at += 1;
    }
    None
}
