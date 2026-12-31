//! A readable report about an image file: properties, compression, encoder,
//! metadata, tables and file structure.
//!
//! For people only. It reads as much as it can of any recognized format and
//! leaves out what it cannot read, so it also describes files that the engine
//! refuses. Nothing here decides whether or how a file is processed; that is
//! [`inspect`]'s job alone. No pixels are decoded.

mod exif;
mod formats;
mod jpeg;
mod text;

use svelpix_codecs::lossless::png;

use crate::inspect::{ImageFormat, inspect, sniff_format};
use crate::optimize::optimization_comment_prefix;
use crate::policy::ResourceLimits;
use crate::reason::ReasonCode;

/// Most rows one section shows.
const MAX_ROWS: usize = 2000;
/// Longest text value, in characters.
const MAX_TEXT: usize = 4000;
/// Most bytes [`clean`] looks at: enough for `MAX_TEXT` of any character.
const MAX_TEXT_BYTES: usize = 64 << 10;
/// Most decompressed or collected metadata of a file.
const MAX_METADATA: u64 = 4 << 20;
/// Metadata items read of a container that can point at the same bytes twice.
const MAX_METADATA_ITEMS: usize = 16;

/// A label or word: a catalog key, or a technical name that is the same in
/// every language (tag, marker and codec names).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Text {
    Key(&'static str),
    Raw(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Text(Text),
    Bytes(u64),
    Number {
        value: f64,
        decimals: usize,
    },
    /// Ratio, 1.0 being 100%.
    Percent(f64),
    Reason(ReasonCode),
    /// Part of the file: where it starts and its length.
    Part {
        offset: u64,
        bytes: u64,
    },
    /// A place on Earth in decimal degrees, always within their range.
    Location {
        latitude: f64,
        longitude: f64,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub label: Text,
    pub value: Value,
}

/// Numbers shown as a grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub label: Text,
    pub id: String,
    pub columns: usize,
    pub values: Vec<u16>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    /// Catalog key.
    pub title: &'static str,
    pub rows: Vec<Row>,
    pub tables: Vec<Table>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub format: ImageFormat,
    pub sections: Vec<Section>,
}

pub(crate) fn key(key: &'static str) -> Value {
    Value::Text(Text::Key(key))
}

pub(crate) fn raw(text: impl Into<String>) -> Value {
    Value::Text(Text::Raw(text.into()))
}

pub(crate) fn number(value: impl Into<f64>) -> Value {
    Value::Number {
        value: value.into(),
        decimals: 0,
    }
}

pub(crate) fn yes_no(yes: bool) -> Value {
    key(if yes { "inspect-yes" } else { "inspect-no" })
}

/// A row with a translated label.
pub(crate) fn row(label: &'static str, value: Value) -> Row {
    Row {
        label: Text::Key(label),
        value,
    }
}

/// A row whose label is a technical name.
pub(crate) fn named(label: impl Into<String>, value: Value) -> Row {
    Row {
        label: Text::Raw(label.into()),
        value,
    }
}

/// What a format reader found.
#[derive(Debug, Default)]
pub(crate) struct Found {
    pub(crate) size: Option<(u32, u32)>,
    /// The container shows the image turned by 90°.
    pub(crate) turned: bool,
    pub(crate) color: Option<Text>,
    pub(crate) channels: Option<u32>,
    /// Bits per channel.
    pub(crate) depth: Option<u32>,
    pub(crate) alpha: Option<bool>,
    pub(crate) frames: Option<u32>,
    /// Pixels and, when known, uncompressed bytes over pictures of different
    /// sizes, where the first size times the count would be wrong.
    pub(crate) totals: Option<(u64, Option<u64>)>,
    pub(crate) seconds: Option<f64>,
    /// How often an animation plays; 0 is endless.
    pub(crate) plays: Option<u32>,
    /// More rows for the image section.
    pub(crate) image: Vec<Row>,
    pub(crate) method: Option<Text>,
    pub(crate) lossless: Option<bool>,
    pub(crate) compression: Vec<Row>,
    /// Bytes of compressed pixels.
    pub(crate) coded: Option<u64>,
    pub(crate) encoder: Vec<Row>,
    pub(crate) hdr: Vec<Row>,
    /// Comments and named texts.
    pub(crate) texts: Vec<Row>,
    /// TIFF structures, without a container-specific prefix.
    pub(crate) exif: Option<Vec<u8>>,
    pub(crate) xmp: Vec<Vec<u8>>,
    /// Bytes decompressed so far.
    pub(crate) inflated: u64,
    pub(crate) icc: Option<Vec<u8>>,
    pub(crate) iptc: Option<Vec<u8>>,
    pub(crate) quant: Vec<Table>,
    pub(crate) huffman: Vec<Table>,
    pub(crate) structure: Vec<Row>,
}

impl Found {
    pub(crate) fn part(&mut self, name: impl Into<String>, offset: usize, bytes: usize) {
        if self.structure.len() < MAX_ROWS {
            self.structure.push(named(
                name,
                Value::Part {
                    offset: offset as u64,
                    bytes: bytes as u64,
                },
            ));
        }
    }

    pub(crate) fn text(&mut self, name: impl Into<String>, bytes: &[u8]) {
        if self.texts.len() >= MAX_ROWS {
            return;
        }
        let text = clean(bytes);
        if !text.is_empty() {
            self.texts.push(named(name, raw(text)));
        }
    }

    /// Decompress a zlib block within what is left of the file's budget, so
    /// that many small blocks cannot add up either.
    pub(crate) fn inflate(&mut self, packed: &[u8]) -> Option<Vec<u8>> {
        let left = MAX_METADATA.saturating_sub(self.inflated);
        if left == 0 {
            return None;
        }
        let block = png::inflate(packed, left);
        // A refused block has cost time too.
        self.inflated += block.as_ref().map_or(MAX_METADATA / 16, |b| b.len() as u64);
        block
    }
}

/// Bytes as one line of text: control characters become spaces.
fn clean(bytes: &[u8]) -> String {
    let bytes = &bytes[..bytes.len().min(MAX_TEXT_BYTES)];
    clean_str(&String::from_utf8_lossy(bytes))
}

fn clean_str(text: &str) -> String {
    let text = text.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    let mut out: String = text
        .chars()
        .take(MAX_TEXT)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if text.chars().nth(MAX_TEXT).is_some() {
        out.push('…');
    }
    out
}

fn array<const N: usize>(data: &[u8], at: usize) -> Option<[u8; N]> {
    data.get(at..at.checked_add(N)?)?.try_into().ok()
}

fn be16(data: &[u8], at: usize) -> Option<u16> {
    array(data, at).map(u16::from_be_bytes)
}

fn be32(data: &[u8], at: usize) -> Option<u32> {
    array(data, at).map(u32::from_be_bytes)
}

fn le16(data: &[u8], at: usize) -> Option<u16> {
    array(data, at).map(u16::from_le_bytes)
}

fn le32(data: &[u8], at: usize) -> Option<u32> {
    array(data, at).map(u32::from_le_bytes)
}

/// `16:9`, or a decimal ratio when no small whole numbers fit.
fn aspect((width, height): (u32, u32)) -> Value {
    let (mut a, mut b) = (width, height);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    let (w, h) = (width / a.max(1), height / a.max(1));
    if w <= 100 && h <= 100 {
        raw(format!("{w}:{h}"))
    } else {
        Value::Number {
            value: f64::from(width) / f64::from(height),
            decimals: 2,
        }
    }
}

/// Pixels per `unit`. Without a unit the numbers only give the shape of a
/// pixel, which is worth a row when it is not square.
fn density(x: u32, y: u32, unit: Option<&str>) -> Option<Row> {
    let value = match unit {
        Some(unit) => format!("{x} × {y} {unit}"),
        None if x != y => format!("{x}:{y}"),
        None => return None,
    };
    Some(row("inspect-density", raw(value)))
}

/// What a file name can say about an image.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    /// Size as shown, with its rotation applied.
    pub size: Option<(u32, u32)>,
    /// When the photo was taken by the camera's clock: year, month, day,
    /// hour, minute and second.
    pub taken: Option<[u16; 6]>,
    pub shot: Shot,
}

/// The camera and its settings, as text from the file. Numbers have at most
/// one decimal and no unit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shot {
    /// Maker and model.
    pub camera: Option<String>,
    pub lens: Option<String>,
    pub iso: Option<String>,
    /// F-number.
    pub aperture: Option<String>,
    /// Focal length in millimetres, not converted to 35 mm.
    pub focal: Option<String>,
}

/// Read the [`Facts`] of `data`; what cannot be read is `None`.
pub fn facts(data: &[u8]) -> Facts {
    let (format, found) = read(data);
    let exif = found.exif.as_deref();
    let turned = match format {
        // Other containers store their rotation themselves.
        ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::Webp | ImageFormat::Tiff => {
            matches!(
                exif.and_then(svelpix_container::exif::orientation),
                Some(5..=8)
            )
        }
        _ => found.turned,
    };
    Facts {
        size: found
            .size
            .map(|(w, h)| if turned { (h, w) } else { (w, h) }),
        taken: exif.and_then(exif::taken),
        shot: exif.and_then(exif::shot).unwrap_or_default(),
    }
}

fn read(data: &[u8]) -> (ImageFormat, Found) {
    let format = sniff_format(data);
    let mut found = Found::default();
    // A reader stops where the file stops making sense and keeps the rest.
    let _ = match format {
        ImageFormat::Jpeg => jpeg::read(data, &mut found),
        ImageFormat::Png => formats::png(data, &mut found),
        ImageFormat::Webp => formats::webp(data, &mut found),
        ImageFormat::Gif => formats::gif(data, &mut found),
        ImageFormat::Bmp => formats::bmp(data, &mut found),
        ImageFormat::Tiff => formats::tiff(data, &mut found),
        ImageFormat::Avif | ImageFormat::Heif => formats::bmff(data, &mut found),
        ImageFormat::Jxl => formats::jxl(data, &mut found),
        ImageFormat::Svg => crate::formats::svg::details(data, &mut found),
        ImageFormat::Ico => crate::formats::ico::details(data, &mut found),
        ImageFormat::Icns => crate::formats::icns::details(data, &mut found),
        ImageFormat::Tga | ImageFormat::Qoi | ImageFormat::Pnm => {
            crate::formats::simple::details(format, data, &mut found)
        }
        ImageFormat::Unknown => None,
    };
    (format, found)
}

/// Describe `data`. Never fails: what cannot be read is left out.
pub fn describe(data: &[u8]) -> Report {
    let (format, mut found) = read(data);
    let tags = found.exif.as_deref().map(exif::read).unwrap_or_default();
    let xmp: Vec<Row> = found.xmp.iter().flat_map(|x| text::xmp(x)).collect();
    let icc = found.icc.as_deref().map(text::icc).unwrap_or_default();
    let iptc = found.iptc.as_deref().map(text::iptc).unwrap_or_default();

    let mut sections = vec![
        Section::rows("inspect-section-image", image_rows(format, &found, &icc)),
        Section::rows(
            "inspect-section-compression",
            compression_rows(data.len(), &mut found),
        ),
        Section::rows(
            "inspect-section-encoder",
            encoder_rows(&mut found, &tags, &xmp),
        ),
        Section::rows("inspect-section-hdr", found.hdr),
        Section::rows("inspect-section-optimize", optimize_rows(data)),
        Section::rows("inspect-section-text", found.texts),
    ];
    sections.extend(
        tags.into_iter()
            .map(|group| Section::rows(group.title, group.rows)),
    );
    sections.push(Section::rows("inspect-section-xmp", xmp));
    sections.push(Section::rows("inspect-section-iptc", iptc));
    sections.push(Section::rows("inspect-section-icc", icc));
    sections.push(Section {
        title: "inspect-section-quant",
        rows: Vec::new(),
        tables: found.quant,
    });
    sections.push(Section {
        title: "inspect-section-huffman",
        rows: Vec::new(),
        tables: found.huffman,
    });
    sections.push(Section::rows("inspect-section-structure", found.structure));
    sections.retain(|s| !s.rows.is_empty() || !s.tables.is_empty());
    Report { format, sections }
}

impl Section {
    fn rows(title: &'static str, mut rows: Vec<Row>) -> Self {
        rows.truncate(MAX_ROWS);
        Self {
            title,
            rows,
            tables: Vec::new(),
        }
    }
}

fn image_rows(format: ImageFormat, found: &Found, icc: &[Row]) -> Vec<Row> {
    let name = if format == ImageFormat::Unknown {
        key("inspect-unknown")
    } else {
        raw(format.name())
    };
    let mut rows = vec![row("cli-inspect-format", name)];
    if let Some((width, height)) = found.size.filter(|s| s.0 > 0 && s.1 > 0) {
        rows.push(row(
            "cli-inspect-dimensions",
            raw(format!("{width} × {height}")),
        ));
        rows.push(row(
            "inspect-megapixels",
            Value::Number {
                value: f64::from(width) * f64::from(height) / 1e6,
                decimals: 2,
            },
        ));
        rows.push(row("inspect-aspect", aspect((width, height))));
    }
    if let Some(color) = &found.color {
        rows.push(row("inspect-color", Value::Text(color.clone())));
    }
    if let Some(channels) = found.channels {
        rows.push(row("inspect-channels", number(channels)));
    }
    if let Some(depth) = found.depth {
        rows.push(row("inspect-depth", number(depth)));
    }
    if let Some(alpha) = found.alpha {
        rows.push(row("inspect-alpha", yes_no(alpha)));
    }
    if let Some(profile) = icc
        .iter()
        .find(|r| r.label == Text::Key("inspect-icc-name"))
    {
        rows.push(row("inspect-section-icc", profile.value.clone()));
    }
    if let Some(frames) = found.frames {
        rows.push(row("inspect-frames", number(frames)));
    }
    if let Some(value) = found.seconds {
        rows.push(row(
            "inspect-duration",
            Value::Number { value, decimals: 2 },
        ));
    }
    match found.plays {
        Some(0) => rows.push(row("inspect-plays", key("inspect-endless"))),
        Some(plays) => rows.push(row("inspect-plays", number(plays))),
        None => {}
    }
    rows.extend(found.image.iter().cloned());
    rows
}

fn compression_rows(file: usize, found: &mut Found) -> Vec<Row> {
    let mut rows = Vec::new();
    if let Some(method) = found.method.take() {
        rows.push(row("inspect-method", Value::Text(method)));
    }
    if let Some(lossless) = found.lossless {
        rows.push(row(
            "inspect-kind",
            key(if lossless {
                "inspect-lossless"
            } else {
                "inspect-lossy"
            }),
        ));
    }
    rows.append(&mut found.compression);
    if let Some(coded) = found.coded.filter(|&n| n > 0) {
        rows.push(row("inspect-coded-bytes", Value::Bytes(coded)));
        rows.push(row(
            "inspect-other-bytes",
            Value::Bytes((file as u64).saturating_sub(coded)),
        ));
    }
    if let Some((width, height)) = found.size.filter(|s| s.0 > 0 && s.1 > 0) {
        let pixels = found.totals.map_or_else(
            || f64::from(width) * f64::from(height) * f64::from(found.frames.unwrap_or(1).max(1)),
            |(pixels, _)| pixels as f64,
        );
        rows.push(row(
            "inspect-bits-per-pixel",
            Value::Number {
                value: file as f64 * 8. / pixels,
                decimals: 2,
            },
        ));
        let uniform = found
            .channels
            .zip(found.depth)
            .map(|(channels, depth)| pixels * f64::from(channels) * f64::from(depth) / 8.);
        let plain = found
            .totals
            .map_or(uniform, |(_, bytes)| bytes.map(|bytes| bytes as f64));
        if let Some(plain) = plain.filter(|&plain| plain > 0.) {
            rows.push(row("inspect-raw-bytes", Value::Bytes(plain as u64)));
            rows.push(row(
                "inspect-raw-ratio",
                Value::Percent(file as f64 / plain),
            ));
        }
    }
    rows
}

/// Who wrote the file, from every place that records it.
fn encoder_rows(found: &mut Found, tags: &[exif::Group], xmp: &[Row]) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut add = |label: &'static str, value: &Value| {
        let known = rows.iter().any(|r: &Row| r.value == *value);
        if !known {
            rows.push(row(label, value.clone()));
        }
    };
    let named_as = |r: &Row, name: &str| matches!(&r.label, Text::Raw(label) if label == name);
    for tag in tags.iter().flat_map(|group| &group.rows) {
        if named_as(tag, "Software") {
            add("inspect-software", &tag.value);
        }
    }
    for text in xmp.iter().chain(&found.texts) {
        if ["xmp:CreatorTool", "Software", "software"]
            .iter()
            .any(|name| named_as(text, name))
        {
            add("inspect-software", &text.value);
        }
    }
    let own = optimization_comment_prefix();
    for text in &found.texts {
        if matches!(&text.value, Value::Text(Text::Raw(t)) if t.starts_with(&own)) {
            add("inspect-optimized-by", &text.value);
        }
    }
    rows.append(&mut found.encoder);
    if rows.is_empty() {
        rows.push(row("inspect-software", key("inspect-not-recorded")));
    }
    rows
}

/// What the engine says about the file with its default policy.
fn optimize_rows(data: &[u8]) -> Vec<Row> {
    let capability = inspect(data, &ResourceLimits::default()).capability;
    let mut rows = vec![row(
        "cli-inspect-optimizable",
        yes_no(capability.optimize_same_format),
    )];
    if let Some(reason) = capability.reason {
        rows.push(row("inspect-reason", Value::Reason(reason)));
    }
    if let Some(detail) = capability.detail {
        rows.push(row("inspect-detail", raw(detail)));
    }
    rows
}

#[cfg(test)]
mod tests;
