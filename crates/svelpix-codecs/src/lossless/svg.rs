//! SVG and SVGZ: detection, the guard every document passes before the
//! renderer sees it, rendering, and an optimizer that edits the original text
//! (docs/adr/0021-svg.md).

mod css;
mod guard;
mod optimize;
mod render;
mod text;
mod verify;

use std::io::{Read as _, Write as _};

pub use guard::{Facts, MAX_FILE_BYTES};
pub use render::{Rendered, View, layer_allowance};
pub use text::Embedded;
pub use verify::Verdict;

/// Why a document is not processed.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(&'static str),
    /// Data after the compressed document.
    #[error("{0}")]
    Auxiliary(&'static str),
    /// Over one of the limits that protect the process.
    #[error("{0}")]
    Resource(&'static str),
    /// The renderer cannot draw it the way a browser would.
    #[error("{0}")]
    Unsupported(&'static str),
    /// It needs a file or address outside itself.
    #[error("{0}")]
    External(&'static str),
    /// It has scripts or animation.
    #[error("{0}")]
    Active(&'static str),
    /// A font or a glyph is not installed.
    #[error("{0}")]
    Font(String),
    #[error("{0}")]
    Decode(String),
    #[error("cancelled")]
    Cancelled,
}

/// A document that passed the guard.
#[derive(Debug)]
pub struct Svg {
    /// The document, inflated, without a byte order mark.
    text: String,
    /// `text` with an external DOCTYPE replaced by spaces, so that every
    /// offset is the same in both.
    parse_text: String,
    bom: bool,
    gzipped: bool,
    facts: Facts,
}

impl Svg {
    /// Inflate if needed and check every limit, without rendering.
    pub fn parse(data: &[u8]) -> Result<Self, Error> {
        if data.len() > MAX_FILE_BYTES {
            return Err(Error::Resource("the SVG file is over 16 MiB"));
        }
        let gzipped = data.starts_with(&[0x1f, 0x8b]);
        let bytes = if gzipped {
            inflate(data)?
        } else {
            data.to_vec()
        };
        let mut text = String::from_utf8(bytes)
            .map_err(|_| Error::Unsupported("only UTF-8 SVG is supported"))?;
        let bom = text.starts_with('\u{feff}');
        if bom {
            text.drain(..'\u{feff}'.len_utf8());
        }
        let (parse_text, facts) = guard::check(&text)?;
        Ok(Self {
            text,
            parse_text,
            bom,
            gzipped,
            facts,
        })
    }

    pub fn facts(&self) -> &Facts {
        &self.facts
    }

    /// Whether the file is SVGZ.
    pub fn gzipped(&self) -> bool {
        self.gzipped
    }

    /// The bytes of the document.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// `text` written the way this document is stored: with its byte order
    /// mark, and compressed when it was.
    pub fn store(&self, text: &str) -> Result<Vec<u8>, Error> {
        let mut plain = Vec::with_capacity(text.len() + 3);
        if self.bom {
            plain.extend_from_slice(b"\xef\xbb\xbf");
        }
        plain.extend_from_slice(text.as_bytes());
        if !self.gzipped {
            return Ok(plain);
        }
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
        encoder
            .write_all(&plain)
            .and_then(|()| encoder.finish())
            .map_err(|error| Error::Decode(format!("cannot compress: {error}")))
    }

    /// Byte ranges of `text` that hold metadata: `<metadata>` elements and
    /// RDF blocks.
    pub fn metadata_ranges(&self) -> Result<Vec<std::ops::Range<usize>>, Error> {
        text::metadata_ranges(&self.parse_text)
    }

    /// Every picture, or other data, embedded in a `data:` address.
    pub fn embedded_pictures(&self) -> Result<Vec<Embedded>, Error> {
        text::embedded_pictures(&self.parse_text)
    }

    /// The title and description of the document, when it has them.
    pub fn titles(&self) -> Result<Vec<(&'static str, String)>, Error> {
        text::titles(&self.parse_text)
    }

    /// The creator, rights and licence statements of `<metadata>` as an XMP
    /// packet.
    pub fn xmp(&self) -> Result<Option<Vec<u8>>, Error> {
        text::xmp(&self.parse_text)
    }
}

/// The single gzip member `data` must be, inflated to at most 64 MiB.
fn inflate(data: &[u8]) -> Result<Vec<u8>, Error> {
    const LIMIT: u64 = 64 << 20;
    let mut decoder = flate2::bufread::GzDecoder::new(data);
    let mut out = Vec::new();
    decoder
        .by_ref()
        .take(LIMIT + 1)
        .read_to_end(&mut out)
        .map_err(|_| Error::Invalid("broken SVGZ compression"))?;
    if out.len() as u64 > LIMIT {
        return Err(Error::Resource("the SVG inflates to over 64 MiB"));
    }
    if !decoder.into_inner().is_empty() {
        return Err(Error::Auxiliary("data after the compressed SVG"));
    }
    Ok(out)
}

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

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use super::*;

    const SEEDS: [&str; 4] = [
        r##"<?xml version="1.0"?><!DOCTYPE svg PUBLIC "a" "b"><svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" width="20mm" viewBox="0 0 24 24"><!-- (c) --><defs><linearGradient id="a" x2="1"><stop offset="0" stop-color="red"/><stop offset="1"/></linearGradient><clipPath id="b"><rect width="20" height="20"/></clipPath></defs><g inkscape:label="x" clip-path="url(#b)" transform="matrix(1 0 0 1 2 2)"><path d="M1.0000 1C4 5 6 7 8 9s1 1 2 2a3 3 0 011 1h2v2z" fill="url(#a)"/></g></svg>"##,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><style>.c{fill:url(#p);stroke:#000} g > rect{marker-end:url(#m)}</style><pattern id="p" width=".2" height=".2"><circle r="2"/></pattern><marker id="m" markerWidth="3" markerHeight="3"><path d="M0 0L3 3"/></marker><filter id="f"><feGaussianBlur stdDeviation="2"/><feMorphology radius="1"/></filter><mask id="k"><rect width="9" height="9" fill="white"/></mask><g filter="url(#f)" mask="url(#k)" opacity=".5"><rect class="c" x="1.5" width="10" height="10"/><polyline class="c" points="1,1 5,5 9,1" stroke-dasharray="1 2"/></g></svg>"##,
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 40 20"><symbol id="s" viewBox="0 0 4 4"><ellipse cx="2" cy="2" rx="2" ry="1"/></symbol><use xlink:href="#s" width="20" height="20"/><use href="#t"/><text id="t" x="1" y="10" font-family="sans-serif">a<tspan dx="1">b</tspan><textPath href="#q">c d</textPath></text><path id="q" d="m0 0l20 10"/></svg>"##,
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" width="8" height="8"><metadata><rdf:RDF><rdf:Description><creator>a</creator></rdf:Description></rdf:RDF></metadata><image width="8" height="8" href="data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg=="/></svg>"##,
    ];

    const TOKENS: [&str; 24] = [
        "<g>",
        "</g>",
        "<use href=\"#a\"/>",
        " id=\"a\"",
        "url(#a)",
        " fill=\"url(#b)\"",
        " style=\"marker:url(#m)\"",
        "<!--",
        "-->",
        "<![CDATA[",
        "1e999",
        "-",
        ".",
        "%",
        " 0 0 0 0 ",
        "z",
        "\"",
        ">",
        "<",
        "&amp;",
        " transform=\"scale(1e30)\"",
        " width=\"1e9\"",
        "@media{",
        "}",
    ];

    /// SVG 1.1 requires a separator between transform arguments, also before
    /// a `-` or `.`.
    #[test]
    fn transforms_keep_their_separators() {
        let source = br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="-8.0 -8.0 64 64"><defs><linearGradient id="g" gradientUnits="userSpaceOnUse" x2="32" gradientTransform="translate(-4.0, -0.50) scale(0.50 0.50)"><stop stop-color="red"/><stop offset="1" stop-color="blue"/></linearGradient><pattern id="p" width="8" height="8" patternUnits="userSpaceOnUse" patternTransform="rotate(45.0 -4.0 -4.0) skewX(-10.0) skewY(-0.50)"><rect width="4" height="4" fill="green"/></pattern></defs><g transform="matrix(1.0 -0.0 0.0 1.0 -2.0 -0.50)"><rect width="24" height="24" fill="url(#g)"/><polygon points="30.0,-4.0 40.0,0.50 30.0,-0.50" fill="url(#p)"/></g></svg>"##;
        let cancel = AtomicBool::new(false);
        let svg = Svg::parse(source).expect("parse");
        for rounding in [false, true] {
            let out = svg.optimize(rounding, false).expect("optimize");
            for kept in [
                r#"viewBox="-8 -8 64 64""#,
                r#"gradientTransform="translate(-4 -.5) scale(.5 .5)""#,
                r#"patternTransform="rotate(45 -4 -4) skewX(-10) skewY(-.5)""#,
                r#"transform="matrix(1 0 0 1 -2 -.5)""#,
                r#"points="30-4 40 .5 30-.5""#,
            ] {
                assert!(out.contains(kept), "{kept} in {out}");
            }
            let copy = Svg::parse(out.as_bytes()).expect("reparse");
            assert_eq!(copy.optimize(rounding, false).expect("again"), out);
            let verdict = svg
                .verify(&copy, rounding, false, 1 << 30, 1 << 22, &cancel)
                .expect("verify");
            assert_eq!(verdict.drawn, Ok(true));
        }
    }

    /// Random edits of valid documents: nothing may panic, and what the
    /// optimizer writes must stay readable.
    #[test]
    fn mutated_documents_do_not_crash() {
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut random = move |below: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % below.max(1) as u64) as usize
        };
        let cancel = AtomicBool::new(false);
        let view = View {
            width: 32,
            height: 32,
            crop: None,
        };
        let mut accepted = 0;
        for round in 0..1_500 {
            let mut data = SEEDS[round % SEEDS.len()].as_bytes().to_vec();
            for _ in 0..1 + random(4) {
                let at = random(data.len());
                let end = (at + 1 + random(40)).min(data.len());
                match random(4) {
                    0 => drop(data.drain(at..end)),
                    1 => {
                        let copy = data[at..end].to_vec();
                        let to = random(data.len());
                        drop(data.splice(to..to, copy));
                    }
                    2 => {
                        let token = TOKENS[random(TOKENS.len())];
                        drop(data.splice(at..at, token.bytes()));
                    }
                    _ => data[at] = b" 019.\"<>/=#()"[random(13)],
                }
                if data.is_empty() {
                    data = SEEDS[0].into();
                }
            }
            let Ok(svg) = Svg::parse(&data) else {
                continue;
            };
            accepted += 1;
            let _ = (svg.xmp(), svg.embedded_pictures(), svg.metadata_ranges());
            let drawn = svg.render(&[view], 1 << 30, 1 << 22, &cancel);
            let text = String::from_utf8_lossy(&data);
            assert!(
                !matches!(&drawn, Err(Error::Decode(why)) if why == "the renderer failed"),
                "{text}"
            );
            for rounding in [false, true] {
                let out = svg.optimize(rounding, false).expect("optimize");
                let stored = svg.store(&out).expect("store");
                let copy = Svg::parse(&stored).unwrap_or_else(|error| {
                    panic!("{error}: {text}\nbecame {out}");
                });
                if let Err(error) = svg.verify(&copy, rounding, false, 1 << 30, 1 << 22, &cancel) {
                    // Rounding may be rejected; an exact copy never.
                    assert!(rounding, "{error}: {text}\nbecame {out}");
                }
            }
        }
        assert!(accepted > 100, "{accepted} of the edits stayed readable");
    }
}
