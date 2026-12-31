//! What a document says about itself: metadata, titles and embedded pictures.

use std::ops::Range;

use roxmltree::{Document, Node};

use super::Error;
use super::guard::{self, is_svg};

const RDF_NS: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";

fn is_rdf(node: Node<'_, '_>) -> bool {
    node.is_element()
        && node.tag_name().namespace() == Some(RDF_NS)
        && node.tag_name().name() == "RDF"
}

fn is_metadata(node: Node<'_, '_>) -> bool {
    is_svg(node) && node.tag_name().name() == "metadata"
}

pub(super) fn metadata_ranges(text: &str) -> Result<Vec<Range<usize>>, Error> {
    let document = guard::parse(text)?;
    let mut ranges: Vec<Range<usize>> = Vec::new();
    for node in document.descendants() {
        if (is_metadata(node) || is_rdf(node))
            && ranges
                .last()
                .is_none_or(|last| node.range().start >= last.end)
        {
            ranges.push(node.range());
        }
    }
    Ok(ranges)
}

pub(super) fn titles(text: &str) -> Result<Vec<(&'static str, String)>, Error> {
    let document = guard::parse(text)?;
    let children = document.root_element().children();
    Ok(children
        .filter(|node| is_svg(*node))
        .filter_map(|node| {
            let name = match node.tag_name().name() {
                "title" => "Title",
                "desc" => "Description",
                _ => return None,
            };
            Some((name, node.text()?.to_string()))
        })
        .collect())
}

/// Everything written into the document as a `data:` address: in any
/// attribute that names a resource, and in style sheets.
pub(super) fn embedded_pictures(text: &str) -> Result<Vec<Embedded>, Error> {
    let document = guard::parse(text)?;
    let mut found = Vec::new();
    for node in document.descendants() {
        if node.is_text()
            && node
                .parent_element()
                .is_some_and(|parent| parent.tag_name().name() == "style")
        {
            css_data(node.text().unwrap_or_default(), &mut found);
        }
        for attribute in node.attributes() {
            let value = attribute.value();
            if matches!(attribute.name(), "href" | "src" | "data" | "poster") {
                if let Some(address) = after_scheme(value) {
                    found.push(embedded(&address));
                }
            } else if attribute.name() == "srcset" {
                // A list of addresses, which cannot be split reliably.
                if value.to_ascii_lowercase().contains("data:") {
                    found.push(Embedded::default());
                }
            } else {
                css_data(value, &mut found);
            }
        }
    }
    Ok(found)
}

/// One `data:` address.
#[derive(Debug, Default, Clone)]
pub struct Embedded {
    /// The declared media type, in lower case.
    pub media_type: String,
    /// `None` when the address cannot be read.
    pub bytes: Option<Vec<u8>>,
}

/// What follows the scheme of a `data:` address, read as a browser reads an
/// address: tabs and line breaks vanish, outer spaces and control characters
/// are dropped, and the scheme has no case.
fn after_scheme(address: &str) -> Option<String> {
    let mut clean: String = address
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect();
    clean = clean.trim_matches(|c: char| c <= ' ').to_string();
    clean
        .get(..5)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("data:"))
        .then(|| clean.split_off(5))
}

fn embedded(address: &str) -> Embedded {
    let kind = address.split([';', ',']).next().unwrap_or_default();
    Embedded {
        media_type: kind.trim().to_ascii_lowercase(),
        bytes: data_url(address),
    }
}

/// The `data:` addresses of a style sheet or a style value: after `url(`, or
/// quoted.
fn css_data(css: &str, found: &mut Vec<Embedded>) {
    // Positions stay the same in the lower-case copy.
    let lower = css.to_ascii_lowercase();
    // An escape can spell an address in a way not read here.
    if css.contains('\\') && lower.contains("url(") {
        found.push(Embedded::default());
    }
    for (at, _) in lower.match_indices("data:") {
        let before = lower[..at].trim_end();
        let end = match before.chars().next_back() {
            Some(quote @ ('"' | '\'')) => quote,
            Some('(') => ')',
            _ => continue,
        };
        let address = &css[at + 5..];
        let address = address.find(end).map_or(address, |at| &address[..at]);
        found.push(embedded(address.trim_end()));
    }
}

/// The bytes after `data:`.
fn data_url(url: &str) -> Option<Vec<u8>> {
    let (kind, payload) = url.split_once(',')?;
    let mut bytes = Vec::with_capacity(payload.len());
    let mut rest = payload.bytes();
    // Percent escapes apply to both forms.
    while let Some(byte) = rest.next() {
        if byte == b'%' {
            let digit = |b: Option<u8>| char::from(b?).to_digit(16);
            let (high, low) = (digit(rest.next())?, digit(rest.next())?);
            bytes.push((high * 16 + low) as u8);
        } else {
            bytes.push(byte);
        }
    }
    if !kind.trim_end().to_ascii_lowercase().ends_with(";base64") {
        return Some(bytes);
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    let (mut bits, mut count) = (0_u32, 0);
    for byte in bytes {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ if byte.is_ascii_whitespace() => continue,
            _ => return None,
        };
        bits = (bits << 6) | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    Some(out)
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
}

pub(super) fn xmp(text: &str) -> Result<Option<Vec<u8>>, Error> {
    let document: Document<'_> = guard::parse(text)?;
    let block = document
        .descendants()
        .filter(|node| is_metadata(*node))
        .flat_map(|node| node.descendants())
        .find(|node| {
            is_rdf(*node)
                && node.descendants().any(|field| {
                    matches!(
                        field.tag_name().name(),
                        "creator"
                            | "rights"
                            | "license"
                            | "rightsHolder"
                            | "UsageTerms"
                            | "WebStatement"
                    )
                })
        });
    let Some(block) = block else {
        return Ok(None);
    };
    let raw = &text[block.range()];
    // Declarations made further up have to move onto the block.
    let name_end = raw
        .find(|c: char| c.is_ascii_whitespace() || matches!(c, '>' | '/'))
        .unwrap_or(raw.len());
    let tag_end = raw.find('>').unwrap_or(raw.len());
    let start_tag = &raw[..tag_end];
    let mut declarations = String::new();
    for namespace in block.namespaces() {
        let attribute = match namespace.name() {
            Some("xml") => continue,
            Some(prefix) => format!("xmlns:{prefix}"),
            None => "xmlns".to_string(),
        };
        if !start_tag.contains(&format!("{attribute}=")) {
            declarations.push_str(&format!(" {attribute}=\"{}\"", escape(namespace.uri())));
        }
    }
    let packet = format!(
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">{}{declarations}{}</x:xmpmeta>",
        &raw[..name_end],
        &raw[name_end..]
    );
    Ok(Some(packet.into_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_urls_decode() {
        assert_eq!(
            data_url("image/png;base64,aGVs\n bG8="),
            Some(b"hello".to_vec())
        );
        assert_eq!(data_url("text/plain,a%20b"), Some(b"a b".to_vec()));
        assert_eq!(data_url("image/png;base64,@@"), None);
    }
}
