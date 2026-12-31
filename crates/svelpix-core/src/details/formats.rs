//! Lenient header readers for every format but JPEG. Each one returns `None`
//! where the file stops making sense; what it found before that stays.

use svelpix_codecs::lossless::{gif, jxl, tiff::TiffDocument};

use super::{
    Found, MAX_METADATA, MAX_METADATA_ITEMS, Text, Value, array, be16, be32, clean, density, exif,
    key, le16, le32, named, number, raw, row, yes_no,
};

/// Entries read of any list whose length the file states.
const MAX_ITEMS: usize = 4096;

fn text(name: &str) -> Option<Text> {
    Some(Text::Raw(name.into()))
}

/// The part of `data` before its first NUL, and the part after it.
fn split_nul(data: &[u8]) -> Option<(&[u8], &[u8])> {
    let end = data.iter().position(|&b| b == 0)?;
    Some((&data[..end], &data[end + 1..]))
}

pub fn png(data: &[u8], found: &mut Found) -> Option<()> {
    let mut at = 8usize;
    let mut coded = 0usize;
    // Where a run of image data chunks starts, its length and chunk count.
    let mut run: Option<(usize, usize, usize)> = None;
    let mut transparent = false;
    let mut pixels = None;
    let mut delays = 0.;
    while let Some(length) = be32(data, at) {
        let kind: [u8; 4] = array(data, at + 4)?;
        let whole = (length as usize).checked_add(12)?;
        let body = data.get(at + 8..at.checked_add(whole)?.checked_sub(4)?)?;
        if matches!(&kind, b"IDAT" | b"fdAT") {
            coded += body.len();
            let (start, bytes, count) = run.unwrap_or((at, 0, 0));
            run = Some((start, bytes + whole, count + 1));
        } else {
            if let Some((start, bytes, count)) = run.take() {
                found.part(format!("IDAT ({count})"), start, bytes);
            }
            found.part(clean(&kind), at, whole);
        }
        match &kind {
            b"IHDR" => {
                found.size = Some((be32(body, 0)?, be32(body, 4)?));
                let [depth, color, _, _, interlace] = array(body, 8)?;
                found.depth = Some(depth.into());
                let (name, channels) = match color {
                    0 => (Text::Key("inspect-gray"), 1),
                    2 => (Text::Raw("RGB".into()), 3),
                    3 => (Text::Key("inspect-indexed"), 1),
                    4 => (Text::Key("inspect-gray"), 2),
                    6 => (Text::Raw("RGB".into()), 4),
                    _ => (Text::Raw("?".into()), 1),
                };
                found.color = Some(name);
                found.channels = Some(channels);
                transparent = matches!(color, 4 | 6);
                found.method = text("Deflate");
                found.lossless = Some(true);
                found
                    .compression
                    .push(row("inspect-interlaced", yes_no(interlace != 0)));
            }
            b"PLTE" => found
                .image
                .push(row("inspect-palette", number((body.len() / 3) as u32))),
            b"tRNS" => transparent = true,
            b"acTL" => {
                found.frames = be32(body, 0);
                found.plays = be32(body, 4);
            }
            b"fcTL" => {
                let below = be16(body, 22).filter(|&n| n > 0).unwrap_or(100);
                delays += f64::from(be16(body, 20)?) / f64::from(below);
            }
            b"pHYs" => {
                let (x, y) = (be32(body, 0)?, be32(body, 4)?);
                pixels = if body.get(8) == Some(&1) {
                    let dpi = |n| (f64::from(n) * 0.0254).round() as u32;
                    density(dpi(x), dpi(y), Some("dpi"))
                } else {
                    density(x, y, None)
                };
            }
            b"gAMA" => found.image.push(named(
                "gAMA",
                raw(format!("{:.5}", f64::from(be32(body, 0)?) / 100_000.)),
            )),
            b"sRGB" => found.image.push(named("sRGB", yes_no(true))),
            b"cICP" => {
                let [primaries, transfer, matrix, range] = array(body, 0)?;
                cicp(
                    found,
                    [primaries.into(), transfer.into(), matrix.into()],
                    range != 0,
                );
            }
            b"tIME" => {
                let [mo, d, h, mi, s] = array(body, 2)?;
                let y = be16(body, 0)?;
                found.texts.push(named(
                    "tIME",
                    raw(format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02} UTC")),
                ));
            }
            b"eXIf" => found.exif = Some(body.to_vec()),
            b"iCCP" => {
                let (_, packed) = split_nul(body)?;
                found.icc = found.inflate(packed.get(1..)?);
            }
            b"tEXt" => {
                if let Some((name, value)) = split_nul(body) {
                    found.text(clean(name), value);
                }
            }
            b"zTXt" => {
                if let Some((name, packed)) = split_nul(body)
                    && let Some(value) = packed.get(1..).and_then(|p| found.inflate(p))
                {
                    found.text(clean(name), &value);
                }
            }
            b"iTXt" => {
                if let Some((name, value)) = international_text(body, found) {
                    if name == b"XML:com.adobe.xmp" {
                        found.xmp.push(value);
                    } else {
                        found.text(clean(name), &value);
                    }
                }
            }
            b"IEND" => break,
            _ => {}
        }
        at += whole;
    }
    found.coded = Some(coded as u64);
    found.alpha = Some(transparent);
    if found.frames.is_some() {
        found.seconds = Some(delays);
    }
    found.image.extend(pixels);
    Some(())
}

fn international_text<'a>(body: &'a [u8], found: &mut Found) -> Option<(&'a [u8], Vec<u8>)> {
    let (name, rest) = split_nul(body)?;
    let (_language, translated) = split_nul(rest.get(2..)?)?;
    let (_, value) = split_nul(translated)?;
    let value = if rest[0] == 1 {
        found.inflate(value)?
    } else {
        value.to_vec()
    };
    Some((name, value))
}

/// Colour described by ITU-T H.273 code points.
fn cicp(found: &mut Found, [primaries, transfer, matrix]: [u16; 3], full: bool) {
    let name = match (primaries, transfer) {
        (1, 13) => " (sRGB)",
        (12, 13) => " (Display P3)",
        (9, 16) => " (BT.2020 PQ)",
        (9, 18) => " (BT.2020 HLG)",
        _ => "",
    };
    found.image.push(named(
        "CICP",
        raw(format!("{primaries}/{transfer}/{matrix}{name}")),
    ));
    found.image.push(row("inspect-full-range", yes_no(full)));
    // Perceptual quantizer and hybrid log-gamma are the HDR curves.
    if matches!(transfer, 16 | 18) {
        found.hdr.push(row(
            "inspect-hdr-curve",
            raw(if transfer == 16 { "PQ" } else { "HLG" }),
        ));
    }
}

pub fn webp(data: &[u8], found: &mut Found) -> Option<()> {
    let mut at = 12usize;
    let (mut coded, mut frames, mut milliseconds) = (0usize, 0u32, 0u64);
    let mut lossy = None;
    let mut alpha = false;
    found.color = text("RGB");
    found.depth = Some(8);
    while let Some(kind) = array::<4>(data, at) {
        let length = le32(data, at + 4)? as usize;
        let body = data.get(at + 8..at.checked_add(8)?.checked_add(length)?)?;
        found.part(clean(&kind), at, length + 8);
        match &kind {
            b"VP8X" => {
                alpha |= body.first()? & 0x10 != 0;
                let edge =
                    |at| Some(le32(&[array::<3>(body, at)?.as_slice(), &[0]].concat(), 0)? + 1);
                found.size = Some((edge(4)?, edge(7)?));
            }
            b"ANIM" => found.plays = le16(body, 4).map(u32::from),
            b"ANMF" => {
                frames += 1;
                milliseconds +=
                    u64::from(le32(&[array::<3>(body, 12)?.as_slice(), &[0]].concat(), 0)?);
                coded += body.len().saturating_sub(16);
                // The first chunk inside a frame says how it is coded.
                let frame = body.get(16..20)?;
                let this = frame != b"VP8L";
                lossy = Some(lossy.unwrap_or(false) || this);
            }
            b"VP8 " | b"VP8L" => {
                coded += body.len();
                lossy = Some(kind == *b"VP8 ");
                let size = if kind == *b"VP8 " {
                    let edge = |at| Some(u32::from(le16(body, at)? & 0x3FFF));
                    (edge(6)?, edge(8)?)
                } else {
                    let bits = le32(body, 1)?;
                    alpha |= bits >> 28 & 1 == 1;
                    ((bits & 0x3FFF) + 1, (bits >> 14 & 0x3FFF) + 1)
                };
                found.size.get_or_insert(size);
            }
            b"ALPH" => {
                coded += body.len();
                alpha = true;
            }
            b"ICCP" => found.icc = Some(body.to_vec()),
            b"EXIF" => {
                found.exif = Some(body.strip_prefix(b"Exif\0\0").unwrap_or(body).to_vec());
            }
            b"XMP " => found.xmp.push(body.to_vec()),
            _ => {}
        }
        // What the loop has seen so far counts even when the file is cut off.
        found.alpha = Some(alpha);
        found.channels = Some(if alpha { 4 } else { 3 });
        found.coded = Some(coded as u64);
        found.lossless = lossy.map(|lossy| !lossy);
        found.method = lossy.and_then(|lossy| text(if lossy { "VP8" } else { "VP8L" }));
        if frames > 0 {
            found.frames = Some(frames);
            found.seconds = Some(milliseconds as f64 / 1000.);
        }
        at += 8 + length.next_multiple_of(2);
    }
    Some(())
}

/// Skip GIF sub-blocks; returns their joined content's length and the end.
fn sub_blocks(data: &[u8], mut at: usize) -> Option<(usize, usize)> {
    let mut length = 0;
    loop {
        let size = usize::from(*data.get(at)?);
        at += 1 + size;
        length += size;
        if size == 0 {
            return Some((length, at));
        }
    }
}

pub fn gif(data: &[u8], found: &mut Found) -> Option<()> {
    found.method = text("LZW");
    found.lossless = Some(true);
    found.color = Some(Text::Key("inspect-indexed"));
    found.channels = Some(1);
    found.alpha = Some(false);
    found.size = Some((le16(data, 6)?.into(), le16(data, 8)?.into()));
    found
        .compression
        .push(row("inspect-version", raw(clean(data.get(..6)?))));
    let colors = |flags: u8| 2usize << (flags & 7);
    let flags = *data.get(10)?;
    // Palettes are always RGB888; the header field is only a hint about the source.
    found.depth = Some(8);
    found.part("Header", 0, 13);
    let mut at = 13;
    if flags & 0x80 != 0 {
        found
            .image
            .push(row("inspect-palette", number(colors(flags) as u32)));
        found.part("Global color table", at, colors(flags) * 3);
        at += colors(flags) * 3;
    }
    let (mut frames, mut coded, mut hundredths) = (0u32, 0usize, 0u32);
    let mut interlaced = false;
    // Without a loop extension an animation plays once.
    let mut plays = 1;
    if let Ok(parsed) = gif::Gif::parse(data)
        && let Ok(Some(xmp)) = parsed.xmp()
    {
        found.xmp.push(xmp.to_vec());
    }
    loop {
        let start = at;
        match *data.get(at)? {
            0x2C => {
                let flags = *data.get(at + 9)?;
                interlaced |= flags & 0x40 != 0;
                at += 10;
                if flags & 0x80 != 0 {
                    at += colors(flags) * 3;
                }
                let (length, end) = sub_blocks(data, at + 1)?;
                at = end;
                coded += length;
                frames += 1;
                found.part(format!("Image {frames}"), start, at - start);
            }
            0x21 => {
                let label = *data.get(at + 1)?;
                let (_, end) = sub_blocks(data, at + 2)?;
                let name = match label {
                    0xF9 => {
                        found.alpha = Some(found.alpha == Some(true) || data.get(at + 3)? & 1 == 1);
                        hundredths = hundredths.saturating_add(le16(data, at + 4)?.into());
                        "Graphic control".to_owned()
                    }
                    0xFE => {
                        let mut comment = Vec::new();
                        let mut block = at + 2;
                        while let Some(&size) = data.get(block).filter(|&&size| size > 0) {
                            let next = block + 1 + usize::from(size);
                            comment.extend_from_slice(data.get(block + 1..next)?);
                            block = next;
                        }
                        found.text("Comment", &comment);
                        "Comment".to_owned()
                    }
                    0xFF => {
                        let name = clean(data.get(at + 3..at + 14)?);
                        if name == "NETSCAPE2.0" {
                            let count = u32::from(le16(data, at + 16)?);
                            plays = if count == 0 { 0 } else { count + 1 };
                        }
                        format!("Application {name}")
                    }
                    0x01 => "Plain text".to_owned(),
                    other => format!("Extension 0x{other:02X}"),
                };
                at = end;
                found.part(name, start, at - start);
            }
            _ => break,
        }
    }
    found.part("Trailer", at, 1);
    found.coded = Some(coded as u64);
    found.frames = Some(frames);
    if frames > 1 {
        found.seconds = Some(f64::from(hundredths) / 100.);
        found.plays = Some(plays);
    }
    found
        .compression
        .push(row("inspect-interlaced", yes_no(interlaced)));
    Some(())
}

pub fn bmp(data: &[u8], found: &mut Found) -> Option<()> {
    let pixels = le32(data, 10)? as usize;
    let header = le32(data, 14)? as usize;
    found.part("Header", 0, 14 + header);
    let signed = |at| Some(le32(data, at)?.cast_signed().unsigned_abs());
    let (bits, method, used) = if header == 12 {
        found.size = Some((le16(data, 18)?.into(), le16(data, 20)?.into()));
        (le16(data, 24)?, 0, 0)
    } else {
        found.size = Some((signed(18)?, signed(22)?));
        (le16(data, 28)?, le32(data, 30)?, le32(data, 46)?)
    };
    let palette = if bits <= 8 && used == 0 {
        1 << bits
    } else {
        used
    };
    let (channels, depth) = match bits {
        1..=8 => (1, u32::from(bits)),
        16 => (3, 5),
        32 => (4, 8),
        _ => (3, 8),
    };
    found.color = Some(if bits <= 8 {
        Text::Key("inspect-indexed")
    } else {
        Text::Raw("RGB".into())
    });
    found.channels = Some(channels);
    found.depth = Some(depth);
    found.image.push(row("inspect-bits-stored", number(bits)));
    if palette > 0 {
        found.image.push(row("inspect-palette", number(palette)));
    }
    found.lossless = Some(!matches!(method, 4));
    found.method = Some(match method {
        0 | 3 | 6 => Text::Key("inspect-uncompressed"),
        1 => Text::Raw("RLE8".into()),
        2 => Text::Raw("RLE4".into()),
        4 => Text::Raw("JPEG".into()),
        5 => Text::Raw("PNG".into()),
        other => Text::Raw(other.to_string()),
    });
    let version = match header {
        12 => "BITMAPCOREHEADER",
        40 => "BITMAPINFOHEADER",
        108 => "BITMAPV4HEADER",
        124 => "BITMAPV5HEADER",
        _ => "",
    };
    if !version.is_empty() {
        found.compression.push(row("inspect-version", raw(version)));
    }
    let coded = data.len().checked_sub(pixels)?;
    found.structure.push(row(
        "inspect-pixel-data",
        Value::Part {
            offset: pixels as u64,
            bytes: coded as u64,
        },
    ));
    found.coded = Some(coded as u64);
    if header >= 40 {
        let dpi = |at| Some((f64::from(le32(data, at)?) * 0.0254).round());
        let (x, y) = (dpi(38)?, dpi(42)?);
        if x > 0. && y > 0. {
            found
                .image
                .push(row("inspect-density", raw(format!("{x} × {y} dpi"))));
        }
    }
    if header >= 124 {
        let start = 14 + le32(data, 14 + 112)? as usize;
        let size = le32(data, 14 + 116)? as usize;
        if size > 0 {
            found.icc = data
                .get(start..start.checked_add(size)?)
                .map(<[u8]>::to_vec);
        }
    }
    Some(())
}

pub fn tiff(data: &[u8], found: &mut Found) -> Option<()> {
    let document = TiffDocument::has_pages(data)
        .then(|| TiffDocument::parse(data).ok())
        .flatten();
    if let Some(document) = &document {
        found.image.push(row(
            "inspect-pages",
            number(document.page_info().len() as u32),
        ));
        found.size = document.page_info().next().map(|(size, _)| size);
        let totals = document.totals();
        found.totals = Some((totals.pixels, Some(totals.sample_bytes)));
        // The report is not virtualized, so a long scan lists its first pages.
        for (index, (_, method)) in document.page_info().take(64).enumerate() {
            let method = match exif::compression(method) {
                Some("Uncompressed") => key("inspect-uncompressed"),
                Some(name) => raw(name),
                None => number(method),
            };
            found
                .compression
                .push(named((index + 1).to_string(), method));
        }
    }
    let Some((tiff, first)) = exif::Tiff::new(data) else {
        found
            .compression
            .push(row("inspect-version", raw("BigTIFF")));
        return None;
    };
    let (entries, _) = tiff.ifd(first)?;
    let find = |tag| entries.iter().find(|e| e.tag == tag);
    let get = |tag| find(tag)?.number();
    found.size = get(256).zip(get(257));
    found.depth = get(258).or(Some(1));
    let samples = get(277).unwrap_or(1);
    found.channels = Some(samples);
    found.color = Some(match get(262) {
        Some(0 | 1) => Text::Key("inspect-gray"),
        Some(3) => Text::Key("inspect-indexed"),
        Some(5) => Text::Raw("CMYK".into()),
        Some(6) => Text::Raw("YCbCr".into()),
        Some(8 | 9) => Text::Raw("CIELab".into()),
        Some(32803) => Text::Raw("CFA (RAW)".into()),
        Some(34892) => Text::Raw("LinearRaw".into()),
        _ => Text::Raw("RGB".into()),
    });
    // Extra samples of kind 1 or 2 are transparency.
    found.alpha = Some(get(338).is_some_and(|kind| matches!(kind, 1 | 2)));
    let method = get(259).unwrap_or(1);
    found.method = Some(match exif::compression(method) {
        Some("Uncompressed") => Text::Key("inspect-uncompressed"),
        Some(name) => Text::Raw(name.into()),
        None => Text::Raw(method.to_string()),
    });
    // JPEG 2000, WebP and JPEG XL can be either.
    found.lossless = match method {
        1..=5 | 8 | 32773 | 32946 | 34925 | 50000 => Some(true),
        6 | 7 | 34892 => Some(false),
        _ => None,
    };
    if let Some(predictor) = get(317) {
        found.compression.push(row(
            "inspect-predictor",
            match predictor {
                1 => key("inspect-no"),
                2 => raw("Horizontal"),
                3 => raw("Floating point"),
                other => number(other),
            },
        ));
    }
    let sizes = find(325).or_else(|| find(279));
    if let Some(sizes) = sizes {
        // The first directory only holds the first page.
        let totals = document.as_ref().map(TiffDocument::totals);
        let parts = sizes.numbers();
        let count = totals.map_or(parts.len() as u64, |totals| totals.chunks);
        found.compression.push(row(
            if sizes.tag == 325 {
                "inspect-tiles"
            } else {
                "inspect-strips"
            },
            number(count as u32),
        ));
        found.coded = Some(totals.map_or_else(
            || sizes.numbers().sum::<f64>() as u64,
            |totals| totals.coded_bytes,
        ));
    }
    if let (Some(x), Some(y)) = (find(282), find(283)) {
        let unit = match get(296) {
            Some(3) => Some("dpcm"),
            Some(1) => None,
            _ => Some("dpi"),
        };
        if let (Some(x), Some(y)) = (x.numbers().next(), y.numbers().next()) {
            found
                .image
                .extend(density(x.round() as u32, y.round() as u32, unit));
        }
    }
    let copy = |tag| find(tag).map(|e| e.bytes.to_vec());
    found.icc = copy(34675);
    found.xmp.extend(copy(700));
    found.iptc = copy(33723).or_else(|| copy(34377));
    // The directories themselves are TIFF tags, read like EXIF.
    found.exif = Some(data.to_vec());
    // Pages: directories in the main chain.
    let mut seen = Vec::new();
    let mut next = first;
    while next != 0 && !seen.contains(&next) && seen.len() < MAX_ITEMS {
        seen.push(next);
        let Some((entries, following)) = tiff.ifd(next) else {
            break;
        };
        found.part(
            format!("IFD {}", seen.len() - 1),
            next,
            entries.len() * 12 + 6,
        );
        next = following;
    }
    if document.is_none() && seen.len() > 1 {
        found
            .image
            .push(row("inspect-pages", number(seen.len() as u32)));
    }
    Some(())
}

/// One ISO base media box.
#[derive(Clone, Copy)]
struct Bmff<'a> {
    kind: [u8; 4],
    offset: usize,
    length: usize,
    body: &'a [u8],
}

/// The boxes of `data`, which starts at `base` in the file. Ends at the
/// first damaged one.
fn boxes(data: &[u8], base: usize) -> impl Iterator<Item = Bmff<'_>> {
    let mut at = 0usize;
    std::iter::from_fn(move || {
        let size = be32(data, at)?;
        let kind = array(data, at + 4)?;
        let (header, length) = match size {
            0 => (8, data.len() - at),
            1 => (
                16,
                usize::try_from(u64::from_be_bytes(array(data, at + 8)?)).ok()?,
            ),
            n => (8, n as usize),
        };
        let body = data.get(at.checked_add(header)?..at.checked_add(length)?)?;
        let found = Bmff {
            kind,
            offset: base + at,
            length,
            body,
        };
        at += length;
        Some(found)
    })
    .take(MAX_ITEMS)
}

/// A cursor over big-endian fields.
struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(head)
    }

    /// An unsigned number of up to eight bytes; none reads as 0.
    fn uint(&mut self, bytes: usize) -> Option<u64> {
        let bytes = self.take(bytes)?;
        (bytes.len() <= 8).then(|| bytes.iter().fold(0, |n, &b| n << 8 | u64::from(b)))
    }

    /// Version and flags of a full box.
    fn version(&mut self) -> Option<(u8, u32)> {
        let word = self.uint(4)? as u32;
        Some(((word >> 24) as u8, word & 0xFF_FFFF))
    }
}

struct Item {
    id: u64,
    kind: [u8; 4],
    xmp: bool,
}

fn items(body: &[u8]) -> Option<Vec<Item>> {
    let mut fields = Fields(body);
    let (version, _) = fields.version()?;
    fields.uint(if version == 0 { 2 } else { 4 })?;
    Some(
        boxes(fields.0, 0)
            .filter(|b| b.kind == *b"infe")
            .filter_map(|entry| {
                let mut fields = Fields(entry.body);
                let (version, _) = fields.version()?;
                let id = fields.uint(if version < 3 { 2 } else { 4 })?;
                fields.uint(2)?;
                let kind = fields.take(4)?.try_into().ok()?;
                let xmp = kind == *b"mime"
                    && split_nul(fields.0)
                        .is_some_and(|(_, rest)| rest.starts_with(b"application/rdf+xml"));
                Some(Item { id, kind, xmp })
            })
            .collect(),
    )
}

/// The bytes of an item, from the file or the `idat` box.
fn item_bytes(data: &[u8], iloc: &[u8], idat: &[u8], wanted: u64) -> Option<Vec<u8>> {
    let mut fields = Fields(iloc);
    let (version, _) = fields.version()?;
    let sizes = fields.uint(2)? as usize;
    let (offset, length) = (sizes >> 12, sizes >> 8 & 15);
    let (base, index) = (sizes >> 4 & 15, if version > 0 { sizes & 15 } else { 0 });
    let id_size = if version < 2 { 2 } else { 4 };
    for _ in 0..fields.uint(id_size)?.min(MAX_ITEMS as u64) {
        let id = fields.uint(id_size)?;
        let from_idat = version > 0 && fields.uint(2)? & 15 == 1;
        fields.uint(2)?;
        let start = fields.uint(base)?;
        let mut bytes = Vec::new();
        // Extents without any fields take no bytes; one says it all.
        let extents = fields.uint(2)?;
        let extents = if index + offset + length == 0 {
            extents.min(1)
        } else {
            extents
        };
        for _ in 0..extents {
            fields.uint(index)?;
            let at = usize::try_from(start.checked_add(fields.uint(offset)?)?).ok()?;
            let size = usize::try_from(fields.uint(length)?).ok()?;
            if id == wanted {
                let source = if from_idat { idat } else { data };
                bytes.extend_from_slice(source.get(at..at.checked_add(size)?)?);
                if bytes.len() as u64 > MAX_METADATA {
                    return None;
                }
            }
        }
        if id == wanted {
            return Some(bytes);
        }
    }
    None
}

/// Zero-based positions of an item's properties.
fn associations(ipma: &[u8], wanted: u64) -> Option<Vec<usize>> {
    let mut fields = Fields(ipma);
    let (version, flags) = fields.version()?;
    for _ in 0..fields.uint(4)?.min(MAX_ITEMS as u64) {
        let id = fields.uint(if version < 1 { 2 } else { 4 })?;
        let wide = flags & 1 == 1;
        let mut list = Vec::new();
        for _ in 0..fields.uint(1)? {
            let entry = fields.uint(if wide { 2 } else { 1 })? as usize;
            let index = entry & if wide { 0x7FFF } else { 0x7F };
            list.extend(index.checked_sub(1));
        }
        if id == wanted {
            return Some(list);
        }
    }
    None
}

/// Coded chroma layout from the two subsampling flags.
fn chroma(mono: bool, x: bool, y: bool) -> &'static str {
    match (mono, x, y) {
        (true, ..) => "4:0:0",
        (_, true, true) => "4:2:0",
        (_, true, false) => "4:2:2",
        _ => "4:4:4",
    }
}

pub fn bmff(data: &[u8], found: &mut Found) -> Option<()> {
    let mut meta = None;
    for top in boxes(data, 0) {
        found.part(clean(&top.kind), top.offset, top.length);
        match &top.kind {
            b"ftyp" => {
                let mut brands: Vec<String> = top
                    .body
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|b| clean(b))
                    .collect();
                if brands.len() > 1 {
                    brands.remove(1);
                }
                brands.dedup();
                found
                    .compression
                    .push(row("inspect-brands", raw(brands.join(", "))));
            }
            b"meta" => meta = top.body.get(4..),
            b"mdat" => {
                *found.coded.get_or_insert(0) += top.body.len() as u64;
            }
            _ => {}
        }
    }
    let inner: Vec<_> = boxes(meta?, 0).collect();
    let find = |kind: &[u8; 4]| inner.iter().find(|b| b.kind == *kind).map(|b| b.body);
    let items = items(find(b"iinf")?)?;
    let mut kinds: Vec<(String, usize)> = Vec::new();
    for item in &items {
        let name = clean(&item.kind);
        match kinds.iter_mut().find(|(kind, _)| *kind == name) {
            Some((_, count)) => *count += 1,
            None => kinds.push((name, 1)),
        }
    }
    let kinds: Vec<_> = kinds.iter().map(|(k, n)| format!("{k} × {n}")).collect();
    found
        .compression
        .push(row("inspect-items", raw(kinds.join(", "))));

    if let Some(iloc) = find(b"iloc") {
        let idat = find(b"idat").unwrap_or_default();
        // Items may share their bytes, so their number needs a limit too.
        for item in items
            .iter()
            .filter(|item| item.xmp || item.kind == *b"Exif")
            .take(MAX_METADATA_ITEMS)
        {
            if item.kind == *b"Exif" {
                let bytes = item_bytes(data, iloc, idat, item.id);
                found.exif = bytes.as_deref().and_then(exif_payload);
            } else {
                found.xmp.extend(item_bytes(data, iloc, idat, item.id));
            }
        }
    }
    if items.iter().any(|item| item.kind == *b"tmap") {
        found.hdr.push(row("cli-inspect-hdr", yes_no(true)));
    }

    let mut primary = Fields(find(b"pitm")?);
    let (version, _) = primary.version()?;
    let primary = primary.uint(if version == 0 { 2 } else { 4 })?;
    let iprp: Vec<_> = boxes(find(b"iprp")?, 0).collect();
    let properties: Vec<_> = boxes(iprp.iter().find(|b| b.kind == *b"ipco")?.body, 0).collect();
    let own = iprp
        .iter()
        .filter(|b| b.kind == *b"ipma")
        .find_map(|b| associations(b.body, primary))
        .unwrap_or_default();
    let own: Vec<_> = own.iter().filter_map(|&i| properties.get(i)).collect();
    // Tiles of a grid carry the codec settings, not the grid itself.
    for property in own.iter().copied().chain(&properties) {
        if found.method.is_some() {
            break;
        }
        codec(property, found);
    }
    let mut mono = false;
    for property in &own {
        let body = property.body;
        match &property.kind {
            b"ispe" => found.size = be32(body, 4).zip(be32(body, 8)),
            b"pixi" => {
                found.channels = body.get(4).map(|&n| n.into());
                found.depth = body.get(5).map(|&n| n.into());
                mono = body.get(4) == Some(&1);
            }
            b"colr" if body.starts_with(b"nclx") => {
                let full = body.get(10).is_some_and(|b| b & 0x80 != 0);
                if let (Some(p), Some(t), Some(m)) = (be16(body, 4), be16(body, 6), be16(body, 8)) {
                    cicp(found, [p, t, m], full);
                }
            }
            b"colr"
                if found.icc.is_none()
                    && (body.starts_with(b"prof") || body.starts_with(b"rICC")) =>
            {
                found.icc = Some(body[4..].to_vec());
            }
            b"irot" => {
                let turns = body.first().map_or(0, |b| b & 3);
                found.turned = turns & 1 == 1;
                found.image.push(row(
                    "inspect-rotation",
                    raw(format!("{}°", (4 - u32::from(turns)) % 4 * 90)),
                ));
            }
            b"imir" => found.image.push(row("inspect-mirrored", yes_no(true))),
            _ => {}
        }
    }
    found.color = Some(if mono {
        Text::Key("inspect-gray")
    } else {
        Text::Raw("YCbCr".into())
    });
    let auxiliary = |name: &[u8]| {
        properties
            .iter()
            .filter(|p| p.kind == *b"auxC")
            .any(|p| p.body.get(4..).is_some_and(|text| text.starts_with(name)))
    };
    found.alpha = Some(
        auxiliary(b"urn:mpeg:mpegB:cicp:systems:auxiliary:alpha")
            || auxiliary(b"urn:mpeg:hevc:2015:auxid:1"),
    );
    if auxiliary(b"urn:com:apple:photo:2020:aux:hdrgainmap") {
        found.hdr.push(row("cli-inspect-hdr", yes_no(true)));
        found
            .hdr
            .push(row("inspect-gain-map-format", raw("Apple HDR gain map")));
    }
    Some(())
}

/// EXIF items start with the offset of the TIFF header.
fn exif_payload(bytes: &[u8]) -> Option<Vec<u8>> {
    let start = 4usize.checked_add(be32(bytes, 0)? as usize)?;
    bytes.get(start..).map(<[u8]>::to_vec)
}

fn codec(property: &Bmff<'_>, found: &mut Found) -> Option<()> {
    let body = property.body;
    let (name, profile, level, sampling, depth) = match &property.kind {
        b"av1C" => {
            let (first, flags) = (*body.get(1)?, *body.get(2)?);
            let depth = match (flags & 0x40 != 0, flags & 0x20 != 0) {
                (true, true) => 12,
                (true, false) => 10,
                _ => 8,
            };
            let profile = match first >> 5 {
                0 => "Main",
                1 => "High",
                _ => "Professional",
            };
            let level = first & 31;
            (
                "AV1",
                profile.to_owned(),
                format!("{}.{}", 2 + (level >> 2), level & 3),
                chroma(flags & 16 != 0, flags & 8 != 0, flags & 4 != 0),
                depth,
            )
        }
        b"hvcC" => {
            let profile = match body.get(1)? & 31 {
                1 => "Main".to_owned(),
                2 => "Main 10".to_owned(),
                3 => "Main Still Picture".to_owned(),
                4 => "Range Extensions".to_owned(),
                other => other.to_string(),
            };
            let layout = body.get(16)? & 3;
            (
                "HEVC",
                profile,
                format!("{:.1}", f64::from(*body.get(12)?) / 30.),
                chroma(layout == 0, matches!(layout, 1 | 2), layout == 1),
                u32::from(body.get(17)? & 7) + 8,
            )
        }
        _ => return None,
    };
    found.method = text(name);
    found.depth.get_or_insert(depth);
    found
        .compression
        .push(row("inspect-codec-profile", raw(profile)));
    found
        .compression
        .push(row("inspect-codec-level", raw(level)));
    found
        .compression
        .push(row("inspect-subsampling", raw(sampling)));
    Some(())
}

pub fn jxl(data: &[u8], found: &mut Found) -> Option<()> {
    found.method = text("JPEG XL");
    let mut stream = Vec::new();
    if data.starts_with(&[0xFF, 0x0A]) {
        stream = data.to_vec();
        found.part("Codestream", 0, data.len());
    } else {
        let mut packed = 0;
        for part in boxes(data, 0) {
            packed += usize::from(part.kind == *b"brob");
            let unpacked = (part.kind == *b"brob" && packed <= MAX_METADATA_ITEMS)
                .then(|| jxl::unpack_box(part.body))
                .flatten();
            let (kind, body) = match &unpacked {
                Some((kind, body)) => (*kind, body.as_slice()),
                None => (part.kind, part.body),
            };
            let name = if unpacked.is_some() {
                format!("brob {}", clean(&kind))
            } else {
                clean(&kind)
            };
            found.part(name, part.offset, part.length);
            match &kind {
                b"jxlc" => stream.extend_from_slice(body),
                b"jxlp" => stream.extend_from_slice(body.get(4..)?),
                b"Exif" => found.exif = exif_payload(body),
                b"xml " => found.xmp.push(body.to_vec()),
                b"jbrd" => found
                    .compression
                    .push(row("inspect-jpeg-rebuild", yes_no(true))),
                b"jhgm" => found.hdr.push(row("cli-inspect-hdr", yes_no(true))),
                b"jxll" => {
                    if let Some(&level) = body.first() {
                        found
                            .compression
                            .push(row("inspect-codec-level", number(level)));
                    }
                }
                _ => {}
            }
        }
    }
    found.coded = Some(stream.len() as u64);
    let header = jxl::read_header(&stream)?;
    found.size = Some(header.dimensions);
    found.depth = Some(header.bits_per_sample);
    found.alpha = Some(header.alpha);
    found.channels = Some(if header.gray { 1 } else { 3 } + header.extra_channels as u32);
    found.color = Some(if header.gray {
        Text::Key("inspect-gray")
    } else {
        Text::Raw("RGB".into())
    });
    found
        .compression
        .push(row("inspect-xyb", yes_no(header.xyb)));
    if header.float_samples {
        found.image.push(row("inspect-float-samples", yes_no(true)));
    }
    // Without XYB the pixels are usually exact, but the header cannot prove it.
    found.lossless = header.xyb.then_some(false);
    found.plays = header.animation_plays;
    if header.hdr {
        found.hdr.push(row("inspect-hdr-image", yes_no(true)));
    }
    Some(())
}
