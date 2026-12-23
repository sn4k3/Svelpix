//! XMP, IPTC and ICC blocks as readable rows.

use super::{MAX_ROWS, Row, be16, be32, clean, clean_str, named, raw, row};

/// Elements inside each other before a packet counts as damaged.
const MAX_DEPTH: usize = 64;

/// The properties of an XMP packet. This only scans for names and values; it
/// is not an XML parser, so nothing is expanded or resolved.
pub fn xmp(packet: &[u8]) -> Vec<Row> {
    let text = String::from_utf8_lossy(packet);
    let mut rest = text.as_ref();
    let mut open: Vec<&str> = Vec::new();
    let mut rows = Vec::new();
    // RDF elements only group; the property is the nearest other element.
    let structural = |name: &str| name.starts_with("rdf:") || name.starts_with("x:");
    while let Some(start) = rest.find('<') {
        if rows.len() >= MAX_ROWS || open.len() > MAX_DEPTH {
            break;
        }
        let value = clean_str(&unescape(rest[..start].trim()));
        if !value.is_empty()
            && let Some(name) = open.iter().rev().find(|name| !structural(name))
        {
            rows.push(named(*name, raw(value)));
        }
        rest = &rest[start + 1..];
        // Declarations and comments.
        if let Some(comment) = rest.strip_prefix("!--") {
            rest = comment.split_once("-->").map_or("", |(_, after)| after);
            continue;
        }
        let Some(end) = tag_end(rest) else { break };
        let tag = &rest[..end];
        rest = &rest[end + 1..];
        if tag.starts_with(['?', '!']) {
            continue;
        }
        if tag.starts_with('/') {
            open.pop();
            continue;
        }
        let name_end = tag
            .find(|c: char| c.is_whitespace() || c == '/')
            .unwrap_or(tag.len());
        let (name, attributes) = tag.split_at(name_end);
        attribute_rows(attributes, &mut rows);
        if !tag.ends_with('/') {
            open.push(name);
        }
    }
    rows
}

/// End of a tag, ignoring `>` inside quotes.
fn tag_end(tag: &str) -> Option<usize> {
    let mut quote = None;
    tag.char_indices().find_map(|(at, c)| {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == '>' => return Some(at),
            None => {}
        }
        None
    })
}

fn attribute_rows(mut rest: &str, rows: &mut Vec<Row>) {
    while let Some((name, after)) = rest.split_once('=') {
        let name = name.trim();
        let after = after.trim_start();
        let Some(quote) = after.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
            return;
        };
        let Some((value, following)) = after[1..].split_once(quote) else {
            return;
        };
        rest = following;
        let hidden = ["xmlns", "xml:", "rdf:", "x:"]
            .iter()
            .any(|prefix| name.starts_with(prefix));
        let value = clean_str(&unescape(value));
        if !hidden && !value.is_empty() && rows.len() < MAX_ROWS {
            rows.push(named(name, raw(value)));
        }
    }
}

fn unescape(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&apos;", "'"),
        ("&#xA;", " "),
        ("&#10;", " "),
        ("&amp;", "&"),
    ]
    .iter()
    .fold(text.to_owned(), |text, (from, to)| text.replace(from, to))
}

/// IPTC records, bare or inside Photoshop resource blocks.
pub fn iptc(block: &[u8]) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut rest = photoshop_iptc(block).unwrap_or(block);
    while let [0x1C, record, dataset, high, low, body @ ..] = rest {
        let length = usize::from(u16::from_be_bytes([*high, *low]));
        let Some(value) = body.get(..length) else {
            break;
        };
        rest = &body[length..];
        // Record 2 holds the captions; the others describe the transfer.
        if *record == 2 && *dataset != 0 && rows.len() < MAX_ROWS {
            let name = match dataset {
                5 => "ObjectName".to_owned(),
                15 => "Category".to_owned(),
                25 => "Keywords".to_owned(),
                40 => "SpecialInstructions".to_owned(),
                55 => "DateCreated".to_owned(),
                60 => "TimeCreated".to_owned(),
                80 => "By-line".to_owned(),
                85 => "By-lineTitle".to_owned(),
                90 => "City".to_owned(),
                92 => "Sub-location".to_owned(),
                95 => "Province-State".to_owned(),
                100 => "CountryCode".to_owned(),
                101 => "CountryName".to_owned(),
                105 => "Headline".to_owned(),
                110 => "Credit".to_owned(),
                115 => "Source".to_owned(),
                116 => "CopyrightNotice".to_owned(),
                120 => "Caption-Abstract".to_owned(),
                122 => "Writer-Editor".to_owned(),
                other => format!("2:{other:03}"),
            };
            rows.push(named(name, raw(clean(value))));
        }
    }
    rows
}

/// The IPTC resource (0x0404) of Photoshop's `8BIM` blocks.
fn photoshop_iptc(block: &[u8]) -> Option<&[u8]> {
    let mut rest = block.strip_prefix(b"Photoshop 3.0\0").unwrap_or(block);
    while let Some(body) = rest.strip_prefix(b"8BIM") {
        let id = be16(body, 0)?;
        // A Pascal string and the data, both padded to an even length.
        let name = (usize::from(*body.get(2)?) + 1).next_multiple_of(2);
        let size = be32(body, 2 + name)? as usize;
        let start = 6 + name;
        let data = body.get(start..start.checked_add(size)?)?;
        if id == 0x0404 {
            return Some(data);
        }
        rest = body.get(start + size.next_multiple_of(2)..)?;
    }
    None
}

/// Header and names of an ICC profile.
pub fn icc(profile: &[u8]) -> Vec<Row> {
    let mut rows = Vec::new();
    let Some(header) = profile.first_chunk::<128>() else {
        return rows;
    };
    for (tag, label) in [
        (b"desc", "inspect-icc-name"),
        (b"cprt", "inspect-icc-copyright"),
    ] {
        if let Some(text) = icc_text(profile, tag).filter(|t| !t.is_empty()) {
            rows.push(row(label, raw(text)));
        }
    }
    let class = match &header[12..16] {
        b"scnr" => "Input (scnr)".to_owned(),
        b"mntr" => "Display (mntr)".to_owned(),
        b"prtr" => "Output (prtr)".to_owned(),
        b"spac" => "Colour space (spac)".to_owned(),
        other => clean(other),
    };
    rows.push(row(
        "inspect-icc-version",
        raw(format!("{}.{}", header[8], header[9] >> 4)),
    ));
    rows.push(row("inspect-icc-class", raw(class)));
    rows.push(row("inspect-color", raw(clean(&header[16..20]))));
    rows.push(row("inspect-icc-pcs", raw(clean(&header[20..24]))));
    rows.push(row(
        "inspect-size",
        super::Value::Bytes(profile.len() as u64),
    ));
    rows
}

fn icc_text(profile: &[u8], wanted: &[u8; 4]) -> Option<String> {
    let count = be32(profile, 128)?.min(256) as usize;
    let entry = (0..count)
        .map(|i| 132 + i * 12)
        .find(|at| profile.get(*at..at + 4) == Some(wanted))?;
    let start = be32(profile, entry + 4)? as usize;
    let size = be32(profile, entry + 8)? as usize;
    let tag = profile.get(start..start.checked_add(size)?)?;
    match tag.get(..4)? {
        // Version 2: ASCII with its length.
        b"desc" => {
            let length = be32(tag, 8)? as usize;
            Some(clean(tag.get(12..12usize.checked_add(length)?)?))
        }
        b"text" => Some(clean(tag.get(8..)?)),
        // Version 4: the first language, in UTF-16.
        b"mluc" => {
            let length = be32(tag, 20)? as usize;
            let offset = be32(tag, 24)? as usize;
            let units: Vec<u16> = tag
                .get(offset..offset.checked_add(length)?)?
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| u16::from_be_bytes(*b))
                .collect();
            Some(clean_str(&String::from_utf16_lossy(&units)))
        }
        _ => None,
    }
}
