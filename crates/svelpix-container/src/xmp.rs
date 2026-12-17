//! Minimal, bounded XMP attribute scanning shared by the Motion Photo and
//! gain-map parsers.
//!
//! XMP is never parsed as XML: no entities, no external resources, no DTDs.
//! Only the attribute form (`prefix:Name="value"`) is understood; callers
//! reject element-form properties they would otherwise misread.

use crate::jpeg::{self, JpegInventory, SegmentKind};

/// Why the XMP could not be read. The message is a stable English phrase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum XmpError {
    /// No standard XMP segment.
    Missing,
    /// More than one standard XMP segment, or extended XMP.
    Split,
    /// Not UTF-8.
    Encoding,
    /// Unsupported or malformed structure.
    Structure(&'static str),
}

/// The single standard XMP packet of a JPEG (no extended XMP).
pub(crate) fn standard_packet<'a>(
    data: &'a [u8],
    inv: &JpegInventory,
) -> Result<&'a str, XmpError> {
    let mut xmp = None;
    for seg in &inv.segments {
        match seg.kind {
            SegmentKind::Xmp if xmp.is_none() => {
                xmp = data.get(seg.payload.start + jpeg::XMP_ID.len()..seg.payload.end);
            }
            SegmentKind::Xmp | SegmentKind::ExtendedXmp => return Err(XmpError::Split),
            _ => {}
        }
    }
    std::str::from_utf8(xmp.ok_or(XmpError::Missing)?).map_err(|_| XmpError::Encoding)
}

/// The single prefix bound to `uri`, if any.
pub(crate) fn prefix<'a>(xmp: &'a str, uri: &str) -> Result<Option<&'a str>, XmpError> {
    let mut found: Option<&str> = None;
    for quote in ['"', '\''] {
        let needle = format!("={quote}{uri}{quote}");
        let mut from = 0;
        while let Some(pos) = xmp[from..].find(&needle) {
            let at = from + pos;
            from = at + needle.len();
            let decl = &xmp[..at];
            let start = decl.rfind("xmlns:").map(|i| i + "xmlns:".len());
            let Some(start) = start else { continue };
            let name = &decl[start..];
            if name.is_empty() || !name.bytes().all(is_name_byte) {
                continue;
            }
            match found {
                Some(p) if p != name => {
                    return Err(XmpError::Structure("namespace bound twice"));
                }
                _ => found = Some(name),
            }
        }
    }
    Ok(found)
}

fn is_name_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.')
}

/// Value of `prefix:name="…"` when it occurs exactly once (attribute form).
pub(crate) fn single_attr<'a>(
    xmp: &'a str,
    prefix: &str,
    name: &str,
) -> Result<Option<&'a str>, XmpError> {
    let key = format!("{prefix}:{name}=");
    let mut value = None;
    let mut from = 0;
    while let Some(pos) = xmp[from..].find(&key) {
        let at = from + pos;
        from = at + key.len();
        // Must be a whole attribute name, not the tail of a longer one.
        if !xmp[..at].ends_with(|c: char| c.is_ascii_whitespace()) {
            continue;
        }
        if value.is_some() {
            return Err(XmpError::Structure("attribute repeated"));
        }
        value = Some(quoted(&xmp[from..]).ok_or(XmpError::Structure("bad attribute value"))?);
    }
    Ok(value)
}

/// The quoted value at the start of `s` (no entities allowed).
fn quoted(s: &str) -> Option<&str> {
    let q = s.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    let rest = &s[1..];
    let end = rest.find(q)?;
    let v = &rest[..end];
    (!v.contains(['&', '<'])).then_some(v)
}

/// One GContainer directory item (attribute form).
#[derive(Debug, Default)]
pub(crate) struct Item {
    pub mime: String,
    pub semantic: String,
    pub length: Option<u64>,
    pub padding: Option<u64>,
}

/// Directory items in document order, after checking the Container
/// namespace, the `Directory` element and attribute-form items.
pub(crate) fn directory(
    xmp: &str,
    container_ns: &str,
    item_ns: &str,
) -> Result<Vec<Item>, XmpError> {
    let container =
        prefix(xmp, container_ns)?.ok_or(XmpError::Structure("no Container namespace"))?;
    if !xmp.contains(&format!("<{container}:Directory")) {
        return Err(XmpError::Structure("no Container:Directory"));
    }
    let item = prefix(xmp, item_ns)?.ok_or(XmpError::Structure("no Item namespace"))?;
    if xmp.contains(&format!("<{item}:")) {
        return Err(XmpError::Structure("element-form items"));
    }
    directory_items(xmp, item)
}

/// Items in document order: every tag carrying `item:Mime`.
fn directory_items(xmp: &str, item: &str) -> Result<Vec<Item>, XmpError> {
    let mime_key = format!("{item}:Mime=");
    let mut items = Vec::new();
    let mut from = 0;
    while let Some(lt) = xmp[from..].find('<') {
        let start = from + lt;
        let end = xmp[start..]
            .find('>')
            .map(|i| start + i)
            .ok_or(XmpError::Structure("unterminated tag"))?;
        from = end + 1;
        let tag = &xmp[start + 1..end];
        if !tag.contains(&mime_key) {
            continue;
        }
        let mut it = Item::default();
        for (name, value) in attributes(tag)? {
            let Some(local) = name.strip_prefix(item).and_then(|n| n.strip_prefix(':')) else {
                continue;
            };
            let number = || {
                (!value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()))
                    .then(|| value.parse::<u64>().ok())
                    .flatten()
                    .ok_or(XmpError::Structure("non-numeric length or padding"))
            };
            match local {
                "Mime" => it.mime = value.to_owned(),
                "Semantic" => it.semantic = value.to_owned(),
                "Length" => it.length = Some(number()?),
                "Padding" => it.padding = Some(number()?),
                _ => {}
            }
        }
        items.push(it);
        if items.len() > 16 {
            return Err(XmpError::Structure("too many items"));
        }
    }
    Ok(items)
}

/// `name="value"` pairs of one tag (after the element name).
fn attributes(tag: &str) -> Result<Vec<(&str, &str)>, XmpError> {
    let mut out = Vec::new();
    let mut rest = tag.trim_end_matches('/');
    // Skip the element name.
    rest = rest.trim_start();
    let name_end = rest
        .find(|c: char| c.is_ascii_whitespace())
        .unwrap_or(rest.len());
    rest = &rest[name_end..];
    loop {
        rest = rest.trim_start();
        if rest.is_empty() {
            return Ok(out);
        }
        let eq = rest
            .find('=')
            .ok_or(XmpError::Structure("malformed attribute"))?;
        let name = rest[..eq].trim_end();
        if name.is_empty() || !name.bytes().all(|b| is_name_byte(b) || b == b':') {
            return Err(XmpError::Structure("malformed attribute"));
        }
        let after = rest[eq + 1..].trim_start();
        let value = quoted(after).ok_or(XmpError::Structure("bad attribute value"))?;
        out.push((name, value));
        rest = &after[value.len() + 2..];
    }
}
