//! PNG recompresses the IDAT run and applies the requested metadata policy.

use std::{
    borrow::Cow,
    io::{Cursor, Read, Write},
};

use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
pub const DEFAULT_LEVEL: u8 = 2;

use super::{Error, ExifRewrite, Metadata};
use crate::resize::{Samples, from8, to8};

const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const INVALID: Error = Error::Invalid("PNG");
/// Apple's map of where the image data is split, for decoding the parts on
/// separate cores. It holds positions of `IDAT` chunks, so it does not survive
/// a rewrite and is not carried into one.
const IDOT: [u8; 4] = *b"iDOT";
/// A Content Credential (C2PA). It signs the file as it is, so it is never
/// carried into a rewritten one.
const CABX: [u8; 4] = *b"caBX";

#[derive(Debug, Clone, Copy)]
struct Chunk<'a> {
    kind: [u8; 4],
    raw: &'a [u8],
}

impl<'a> Chunk<'a> {
    fn is_comment_with_prefix(self, prefix: &str) -> bool {
        comment_text(self).is_some_and(|text| text.starts_with(prefix))
    }

    fn has_removable_metadata(self, rewrite: ExifRewrite, prefix: &str) -> bool {
        !matches!(self.kind, IDOT | CABX)
            && self.retained(Some(rewrite)).as_deref() != Some(self.raw)
            && !self.is_comment_with_prefix(prefix)
    }

    fn retained(self, rewrite: Option<ExifRewrite>) -> Option<Cow<'a, [u8]>> {
        if matches!(self.kind, IDOT | CABX) {
            return None;
        }
        if let Some(rewrite) = rewrite {
            match &self.kind {
                b"tEXt" | b"zTXt" | b"iTXt" | b"tIME" => return None,
                b"eXIf" => {
                    let tiff = rewrite(&self.raw[8..self.raw.len() - 4])?;
                    let len = u32::try_from(tiff.len()).ok()?;
                    let mut raw = len.to_be_bytes().to_vec();
                    raw.extend_from_slice(b"eXIf");
                    raw.extend_from_slice(&tiff);
                    raw.extend_from_slice(&crc32fast::hash(&raw[4..]).to_be_bytes());
                    return Some(Cow::Owned(raw));
                }
                _ => {}
            }
        }
        Some(Cow::Borrowed(self.raw))
    }
}

fn without_comments<'a>(chunks: impl IntoIterator<Item = Chunk<'a>>, prefix: &str) -> Vec<u8> {
    let mut output = SIGNATURE.to_vec();
    for chunk in chunks {
        if !chunk.is_comment_with_prefix(prefix) {
            output.extend_from_slice(chunk.raw);
        }
    }
    output
}

/// Chunks a resized copy keeps: known colour, text, time and density
/// chunks, and unknown chunks marked safe to copy.
fn carried(kind: &[u8; 4]) -> bool {
    matches!(
        kind,
        b"cHRM"
            | b"gAMA"
            | b"iCCP"
            | b"sRGB"
            | b"cICP"
            | b"mDCV"
            | b"cLLI"
            | b"tIME"
            | b"pHYs"
            | b"sPLT"
            | b"eXIf"
            | b"tEXt"
            | b"zTXt"
            | b"iTXt"
    ) || (kind[0] & 0x20 != 0 && kind[3] & 0x20 != 0)
}

const COMMENT: &[u8] = b"Comment\0";
const XMP: &[u8] = b"XML:com.adobe.xmp\0";

fn chunk_bytes(kind: &[u8; 4], body: &[u8]) -> Result<Vec<u8>, Error> {
    let len = u32::try_from(body.len()).map_err(|_| INVALID)?;
    let mut raw = len.to_be_bytes().to_vec();
    raw.extend_from_slice(kind);
    raw.extend_from_slice(body);
    raw.extend_from_slice(&crc32fast::hash(&raw[4..]).to_be_bytes());
    Ok(raw)
}

fn inflate_metadata(data: &[u8], budget: u64) -> Result<Vec<u8>, Error> {
    let mut decoded = Vec::new();
    ZlibDecoder::new(data)
        .take(budget.saturating_add(1))
        .read_to_end(&mut decoded)
        .map_err(|_| INVALID)?;
    if decoded.len() as u64 > budget {
        return Err(Error::Layout("PNG compressed metadata exceeds limit"));
    }
    Ok(decoded)
}

/// Decompress a zlib-wrapped metadata block of at most `limit` bytes.
pub fn inflate(data: &[u8], limit: u64) -> Option<Vec<u8>> {
    inflate_metadata(data, limit).ok()
}

fn after_nul(data: &[u8]) -> Result<&[u8], Error> {
    let end = data.iter().position(|&byte| byte == 0).ok_or(INVALID)?;
    Ok(&data[end + 1..])
}

/// A `Comment` text chunk: `tEXt` for ASCII, uncompressed `iTXt` otherwise.
fn comment_chunk(text: &str) -> Result<Vec<u8>, Error> {
    let (kind, body): (&[u8; 4], Vec<u8>) = if text.is_ascii() {
        (b"tEXt", [COMMENT, text.as_bytes()].concat())
    } else {
        (b"iTXt", [COMMENT, b"\0\0\0\0", text.as_bytes()].concat())
    };
    if text.contains('\0') {
        return Err(Error::Encode("PNG comment contains NUL".into()));
    }
    chunk_bytes(kind, &body)
}

/// The text of an uncompressed `Comment` chunk.
fn comment_text(chunk: Chunk<'_>) -> Option<String> {
    let body = chunk
        .raw
        .get(8..chunk.raw.len() - 4)?
        .strip_prefix(COMMENT)?;
    match &chunk.kind {
        b"tEXt" => Some(body.iter().map(|&b| char::from(b)).collect()),
        b"iTXt" => {
            let rest = body.strip_prefix(b"\0\0")?;
            let (_, rest) = rest.split_at(rest.iter().position(|&b| b == 0)? + 1);
            let (_, text) = rest.split_at(rest.iter().position(|&b| b == 0)? + 1);
            String::from_utf8(text.to_vec()).ok()
        }
        _ => None,
    }
}

fn next_chunk<'a>(rest: &mut &'a [u8]) -> Result<Chunk<'a>, Error> {
    let (length, _) = rest.split_first_chunk::<8>().ok_or(INVALID)?;
    let len = u32::from_be_bytes(length[..4].try_into().map_err(|_| INVALID)?);
    if len > i32::MAX as u32 {
        return Err(INVALID);
    }
    let size = len as usize + 12;
    let (raw, tail) = rest.split_at_checked(size).ok_or(INVALID)?;
    *rest = tail;
    let kind = length[4..].try_into().map_err(|_| INVALID)?;
    let crc = u32::from_be_bytes(raw[size - 4..].try_into().map_err(|_| INVALID)?);
    if crc32fast::hash(&raw[4..size - 4]) != crc {
        return Err(INVALID);
    }
    Ok(Chunk { kind, raw })
}

/// ImageMagick's text form of a metadata block: its name, its size and the
/// bytes in hexadecimal.
fn raw_profile(text: &[u8]) -> Option<Vec<u8>> {
    let mut words = text
        .split(u8::is_ascii_whitespace)
        .filter(|word| !word.is_empty());
    words.next()?;
    let size: usize = std::str::from_utf8(words.next()?).ok()?.parse().ok()?;
    let digits: Option<Vec<u8>> = words
        .flatten()
        .map(|&b| {
            char::from(b)
                .to_digit(16)
                .and_then(|d| u8::try_from(d).ok())
        })
        .collect();
    let (pairs, []) = digits.as_deref()?.as_chunks::<2>() else {
        return None;
    };
    let bytes: Vec<u8> = pairs.iter().map(|[high, low]| high << 4 | low).collect();
    (bytes.len() == size).then_some(bytes)
}

/// Whether `edit` would change a metadata block stored as text.
fn raw_profile_changes(text: &[u8], edit: super::MetadataEdit<'_>) -> Result<bool, Error> {
    const XMP_ID: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
    let mut bytes = raw_profile(text).ok_or(Error::Layout("unreadable PNG raw profile"))?;
    let skip = |prefix: &[u8]| bytes.starts_with(prefix).then_some(prefix.len());
    let (block, start) = if let Some(start) = skip(b"Exif\0\0") {
        (super::Block::Exif, start)
    } else if skip(b"II*\0").or(skip(b"MM\0*")).is_some() {
        (super::Block::Exif, 0)
    } else if skip(b"8BIM").is_some() {
        (super::Block::Photoshop, 0)
    } else if let Some(start) = skip(b"Photoshop 3.0\0") {
        (super::Block::Photoshop, start)
    } else {
        (super::Block::Xmp, skip(XMP_ID).unwrap_or(0))
    };
    edit(block, &mut bytes[start..]).map_err(Error::Layout)
}

/// Edit the metadata chunks; `None` when nothing changed. Compressed XMP
/// that changes is written uncompressed, and ImageMagick's `exif:GPS…` text
/// chunks are dropped when `drop_text` accepts their keyword. A block stored
/// as hexadecimal text is only checked: one that would change is an error.
pub fn edit_metadata(
    data: &[u8],
    budget: u64,
    drop_text: fn(&[u8]) -> bool,
    edit: super::MetadataEdit<'_>,
) -> Result<Option<Vec<u8>>, Error> {
    const RAW: &[u8] = b"Raw profile type ";
    let mut out = SIGNATURE.to_vec();
    let mut changed = false;
    let chunks: Vec<_> = match Png::parse(data) {
        Ok(png) => png.chunks().collect(),
        Err(Error::Unsupported("animated PNG")) => Apng::parse(data)?.chunks,
        Err(error) => return Err(error),
    };
    for chunk in chunks {
        let body = &chunk.raw[8..chunk.raw.len() - 4];
        let text = matches!(&chunk.kind, b"tEXt" | b"zTXt" | b"iTXt");
        let keyword = body.split(|&b| b == 0).next().unwrap_or_default();
        let replaced = if chunk.kind == *b"eXIf" {
            let mut exif = body.to_vec();
            let start = body.len() - super::bare_exif(body).len();
            edit(super::Block::Exif, &mut exif[start..])
                .map_err(Error::Layout)?
                .then_some(exif)
        } else if text && drop_text(keyword) {
            changed = true;
            continue;
        } else if let (b"iTXt", Some(rest)) = (&chunk.kind, body.strip_prefix(XMP)) {
            let (flags, fields) = rest.split_first_chunk::<2>().ok_or(INVALID)?;
            let packet = after_nul(after_nul(fields)?)?;
            let names = &fields[..fields.len() - packet.len()];
            let mut xmp = match flags {
                [0, 0] => packet.to_vec(),
                [1, 0] => inflate_metadata(packet, budget)?,
                _ => return Err(INVALID),
            };
            edit(super::Block::Xmp, &mut xmp)
                .map_err(Error::Layout)?
                .then(|| [XMP, &[0, 0], names, &xmp].concat())
        } else {
            if text && keyword.starts_with(RAW) && !keyword[RAW.len()..].starts_with(b"ic") {
                let value = after_nul(body)?;
                let changes = match &chunk.kind {
                    b"tEXt" => raw_profile_changes(value, edit)?,
                    b"zTXt" => {
                        let packed = value.strip_prefix(&[0]).ok_or(INVALID)?;
                        raw_profile_changes(&inflate_metadata(packed, budget)?, edit)?
                    }
                    _ => return Err(Error::Layout("PNG raw profile in an iTXt chunk")),
                };
                if changes {
                    return Err(Error::Layout("PNG raw profile text cannot be edited"));
                }
            }
            None
        };
        match replaced {
            Some(body) => {
                changed = true;
                out.extend(chunk_bytes(&chunk.kind, &body)?);
            }
            None => out.extend_from_slice(chunk.raw),
        }
    }
    Ok(changed.then_some(out))
}

#[derive(Debug, Clone, Copy)]
pub struct Png<'a> {
    data: &'a [u8],
    idat: &'a [u8],
    pub width: u32,
    pub height: u32,
}

impl<'a> Png<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, Error> {
        let mut rest = data.strip_prefix(SIGNATURE).ok_or(INVALID)?;
        let header = next_chunk(&mut rest)?;
        if header.kind != *b"IHDR" || header.raw.len() != 25 {
            return Err(INVALID);
        }
        let width = u32::from_be_bytes(header.raw[8..12].try_into().map_err(|_| INVALID)?);
        let height = u32::from_be_bytes(header.raw[12..16].try_into().map_err(|_| INVALID)?);
        if width == 0 || height == 0 || width > i32::MAX as u32 || height > i32::MAX as u32 {
            return Err(INVALID);
        }
        let mut idat_start = None;
        let mut idat_end = 0;
        let mut animated = false;
        loop {
            let start = data.len() - rest.len();
            let chunk = next_chunk(&mut rest)?;
            match &chunk.kind {
                b"IHDR" => return Err(INVALID),
                b"acTL" | b"fcTL" | b"fdAT" => animated = true,
                b"IDAT" => {
                    if idat_start.is_some() && start != idat_end {
                        return Err(INVALID);
                    }
                    idat_start.get_or_insert(start);
                    idat_end = data.len() - rest.len();
                }
                b"IEND" if chunk.raw.len() == 12 && rest.is_empty() => break,
                b"IEND" => return Err(INVALID),
                _ => {}
            }
        }
        if animated {
            return Err(Error::Unsupported("animated PNG"));
        }
        let idat = &data[idat_start.ok_or(INVALID)?..idat_end];
        Ok(Self {
            data,
            idat,
            width,
            height,
        })
    }

    fn chunks(self) -> impl Iterator<Item = Chunk<'a>> {
        let mut rest = &self.data[SIGNATURE.len()..];
        std::iter::from_fn(move || next_chunk(&mut rest).ok())
    }

    /// Whether an `iDOT` chunk no longer fits the image data, as in a copy
    /// written by a version that kept it. The chunk lists, for each part of
    /// the picture, its first row, its row count and the offset of its first
    /// `IDAT` chunk from the `iDOT` chunk itself.
    pub fn has_outdated_idot(self) -> bool {
        let mut position = 0;
        let (mut maps, mut data) = (Vec::new(), Vec::new());
        for chunk in self.chunks() {
            match chunk.kind {
                IDOT => maps.push((position, &chunk.raw[8..chunk.raw.len() - 4])),
                [b'I', b'D', b'A', b'T'] => data.push(position),
                _ => {}
            }
            position += chunk.raw.len() as u64;
        }
        maps.into_iter().any(|(start, body)| {
            let Some((count, segments)) = body.split_first_chunk::<4>() else {
                return true;
            };
            let (segments, rest) = segments.as_chunks::<12>();
            if !rest.is_empty() || u32::from_be_bytes(*count) as usize != segments.len() {
                return true;
            }
            let mut from = 0;
            segments.iter().any(|segment| {
                let offset = u32::from_be_bytes([segment[8], segment[9], segment[10], segment[11]]);
                let target = start + u64::from(offset);
                let found = target > from && data.binary_search(&target).is_ok();
                from = target;
                !found
            })
        })
    }

    /// Whether `candidate` carries exactly this file's retained chunks, in
    /// order, plus the `comment` chunk before `IEND` when one is given. An
    /// `iDOT` chunk may be missing, and may stay only with the same image data.
    pub fn retained_chunks_equal(
        self,
        candidate: Png<'_>,
        rewrite: Option<ExifRewrite>,
        comment: Option<&str>,
    ) -> bool {
        let Ok(stamp) = comment.map(comment_chunk).transpose() else {
            return false;
        };
        let same_data = self.idat == candidate.idat;
        let mut expected: Vec<Cow<'_, [u8]>> = self
            .chunks()
            .filter(|chunk| chunk.kind != *b"IDAT")
            .filter_map(|chunk| chunk.retained(rewrite))
            .collect();
        if let Some(stamp) = stamp {
            expected.insert(expected.len().saturating_sub(1), Cow::Owned(stamp));
        }
        expected.into_iter().eq(candidate
            .chunks()
            .filter(|chunk| chunk.kind != *b"IDAT" && !(same_data && chunk.kind == IDOT))
            .map(|chunk| Cow::Borrowed(chunk.raw)))
    }

    /// Whether the file carries a Content Credential.
    pub fn has_credentials(self) -> bool {
        self.chunks().any(|chunk| chunk.kind == CABX)
    }

    /// The text of every uncompressed `Comment` chunk, in file order.
    pub fn comments(self) -> Vec<String> {
        self.chunks().filter_map(comment_text).collect()
    }

    pub fn has_removable_metadata(self, rewrite: ExifRewrite, prefix: &str) -> bool {
        self.chunks()
            .any(|chunk| chunk.has_removable_metadata(rewrite, prefix))
    }

    pub fn without_comments(self, prefix: &str) -> Vec<u8> {
        without_comments(self.chunks(), prefix)
    }

    /// The text of the `Comment` chunk right before `IEND`, where an
    /// optimizer stamp goes.
    pub fn last_comment(self) -> Option<String> {
        let chunks: Vec<_> = self.chunks().collect();
        let [.., last, _end] = chunks.as_slice() else {
            return None;
        };
        comment_text(*last)
    }

    pub fn decode(self, budget: u64) -> Result<(png::OutputInfo, Vec<u8>), Error> {
        self.decode_with(budget, png::Transformations::EXPAND)
    }

    fn decode_with(
        self,
        budget: u64,
        transformations: png::Transformations,
    ) -> Result<(png::OutputInfo, Vec<u8>), Error> {
        let limits = png::Limits {
            bytes: usize::try_from(budget).unwrap_or(usize::MAX),
        };
        let mut decoder = png::Decoder::new_with_limits(Cursor::new(self.data), limits);
        decoder.set_ignore_text_chunk(true);
        decoder.set_ignore_iccp_chunk(true);
        decoder.set_transformations(transformations);
        let decode_err = |e: png::DecodingError| Error::Decode(e.to_string());
        let mut reader = decoder.read_info().map_err(decode_err)?;
        let len = reader.output_buffer_size().ok_or(INVALID)?;
        if len as u64 > budget {
            return Err(Error::Resource("PNG image buffer"));
        }
        let mut pixels = vec![0; len];
        let info = reader.next_frame(&mut pixels).map_err(decode_err)?;
        pixels.truncate(info.buffer_size());
        reader.finish().map_err(decode_err)?;
        Ok((info, pixels))
    }

    /// The eXIf payload (a TIFF structure), if any.
    pub fn exif(self) -> Option<&'a [u8]> {
        self.chunks()
            .find(|c| c.kind == *b"eXIf")
            .and_then(|c| c.raw.get(8..c.raw.len() - 4))
    }

    pub fn conversion_metadata(self, strip: bool, budget: u64) -> Result<Metadata, Error> {
        conversion_metadata(self.chunks(), strip, budget)
    }

    /// Decoded samples on the 16-bit scale and the stored depth (8 or 16).
    /// Palettes and transparency keys are expanded to colour and alpha.
    pub fn samples(self, budget: u64) -> Result<(Samples, u32), Error> {
        let (info, pixels) = self.decode(budget)?;
        let (channels, alpha) = match info.color_type {
            png::ColorType::Grayscale => (1, false),
            png::ColorType::GrayscaleAlpha => (2, true),
            png::ColorType::Rgb => (3, false),
            png::ColorType::Rgba => (4, true),
            png::ColorType::Indexed => return Err(INVALID),
        };
        let (depth, data) = match info.bit_depth {
            png::BitDepth::Eight => (8, pixels.iter().map(|&v| from8(v)).collect()),
            png::BitDepth::Sixteen => (
                16,
                pixels
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&b| u16::from_be_bytes(b))
                    .collect(),
            ),
            _ => return Err(Error::Unsupported("PNG sample depth")),
        };
        let samples = Samples {
            width: info.width,
            height: info.height,
            channels,
            alpha,
            data,
        };
        Ok((samples, depth))
    }

    /// A PNG of `image` (already at `depth`) that carries this file's colour
    /// and metadata chunks. Chunks that describe the old palette, sample
    /// layout or unknown image data are dropped.
    pub fn resized(
        self,
        image: &Samples,
        depth: u32,
        level: u8,
        rewrite: Option<ExifRewrite>,
    ) -> Result<Vec<u8>, Error> {
        let encoded = encode_samples(image, depth, level, false)?;
        let encoded = Png::parse(&encoded)?;
        let coding: Vec<Chunk<'_>> = encoded
            .chunks()
            .filter(|c| matches!(&c.kind, b"PLTE" | b"tRNS" | b"IDAT"))
            .collect();
        let header = encoded.chunks().next().ok_or(INVALID)?;
        let mut output = SIGNATURE.to_vec();
        output.extend_from_slice(header.raw);
        let mut wrote_image = false;
        for chunk in self.chunks() {
            match &chunk.kind {
                b"IHDR" | b"PLTE" | b"tRNS" | b"bKGD" | b"hIST" | b"sBIT" => {}
                b"IDAT" | b"IEND" if !wrote_image => {
                    for c in &coding {
                        output.extend_from_slice(c.raw);
                    }
                    wrote_image = true;
                    if chunk.kind == *b"IEND" {
                        output.extend_from_slice(chunk.raw);
                    }
                }
                b"IDAT" => {}
                b"IEND" => output.extend_from_slice(chunk.raw),
                kind if carried(kind) => {
                    if let Some(raw) = chunk.retained(rewrite) {
                        output.extend_from_slice(&raw);
                    }
                }
                _ => {}
            }
        }
        Ok(output)
    }
}

fn encode_samples(
    image: &Samples,
    depth: u32,
    level: u8,
    keep_color_type: bool,
) -> Result<Vec<u8>, Error> {
    let mut options = oxipng::Options {
        optimize_alpha: false,
        ..oxipng::Options::from_preset(level.min(6))
    };
    options.grayscale_reduction &= !keep_color_type;
    encode_raw(image, depth, &options)
}

fn encode_raw(image: &Samples, depth: u32, options: &oxipng::Options) -> Result<Vec<u8>, Error> {
    let color_type = match (image.channels, image.alpha) {
        (1, false) => oxipng::ColorType::Grayscale {
            transparent_shade: None,
        },
        (2, true) => oxipng::ColorType::GrayscaleAlpha,
        (3, false) => oxipng::ColorType::RGB {
            transparent_color: None,
        },
        (4, true) => oxipng::ColorType::RGBA,
        _ => return Err(INVALID),
    };
    let (bit_depth, data) = if depth == 16 {
        (
            oxipng::BitDepth::Sixteen,
            image.data.iter().flat_map(|v| v.to_be_bytes()).collect(),
        )
    } else {
        (
            oxipng::BitDepth::Eight,
            image.data.iter().map(|&v| to8(v)).collect(),
        )
    };
    let raw = oxipng::RawImage::new(image.width, image.height, color_type, bit_depth, data)
        .map_err(|e| Error::Encode(e.to_string()))?;
    raw.create_optimized_png(options)
        .map_err(|e| Error::Encode(e.to_string()))
}

/// Windows icons require newly encoded PNGs to stay 8-bit RGBA.
pub(super) fn encode_icon(image: &Samples, level: u8, density: [u8; 9]) -> Result<Vec<u8>, Error> {
    let options = oxipng::Options {
        bit_depth_reduction: false,
        color_type_reduction: false,
        palette_reduction: false,
        grayscale_reduction: false,
        optimize_alpha: false,
        ..oxipng::Options::from_preset(level.min(3))
    };
    let mut bytes = encode_raw(image, 8, &options)?;
    if density[..8] != [0; 8] {
        // Insert immediately after the fixed-size IHDR, before IDAT.
        bytes.splice(33..33, chunk_bytes(b"pHYs", &density)?);
    }
    Ok(bytes)
}

impl Png<'_> {
    /// Bounds specific to PNGs embedded in an icon. Metadata remains opaque
    /// during pixel decoding and recompression.
    pub(super) fn check_icon(self) -> Result<(), Error> {
        for (index, chunk) in self.chunks().enumerate() {
            if index >= 2048 {
                return Err(Error::Resource("too many chunks in an icon PNG entry"));
            }
            match &chunk.kind {
                b"mDCV" | b"cLLI" => return Err(Error::Hdr("PNG HDR metadata")),
                b"cICP" if matches!(chunk.raw.get(9), Some(16 | 18)) => {
                    return Err(Error::Hdr("PNG HDR transfer"));
                }
                b"IHDR" | b"PLTE" | b"IDAT" | b"IEND" | b"tRNS" | b"bKGD" | b"hIST" | b"sBIT" => {}
                // Never copied into a rewritten picture.
                b"iDOT" | b"caBX" => {}
                kind if !carried(kind) => {
                    return Err(Error::Auxiliary(
                        "unrecognized icon PNG chunk unsafe to copy",
                    ));
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub fn edit_icon_location(
        self,
        edit: super::MetadataEdit<'_>,
    ) -> Result<Option<Vec<u8>>, Error> {
        const LIMIT: u64 = 256 << 10;
        // A compressed location chunk can expand up to LIMIT, so bound the
        // number of metadata chunks before the editor starts inflating them.
        let mut metadata_chunks = 0;
        for chunk in self
            .chunks()
            .filter(|chunk| matches!(&chunk.kind, b"eXIf" | b"tEXt" | b"iTXt" | b"zTXt"))
        {
            metadata_chunks += 1;
            if metadata_chunks > 16 || chunk.raw.len() as u64 > LIMIT {
                return Err(Error::Resource("icon location metadata exceeds limits"));
            }
        }
        edit_metadata(
            self.data,
            LIMIT,
            |keyword| keyword.windows(3).any(|w| w.eq_ignore_ascii_case(b"gps")),
            edit,
        )
    }

    pub(super) fn matches_icon_bitmap(self, density: [u8; 9]) -> bool {
        let mut found_density = false;
        self.chunks().all(|chunk| match &chunk.kind {
            b"IHDR" => chunk.raw[16..21] == [8, 6, 0, 0, 0],
            b"IDAT" | b"IEND" => true,
            b"pHYs" if !found_density && density[..8] != [0; 8] => {
                found_density = true;
                chunk.raw[8..chunk.raw.len() - 4] == density
            }
            _ => false,
        }) && found_density == (density[..8] != [0; 8])
    }
}

pub fn encode(
    image: &Samples,
    depth: u32,
    level: u8,
    metadata: &Metadata,
    comment: Option<&str>,
) -> Result<Vec<u8>, Error> {
    let encoded = encode_samples(image, depth, level, metadata.icc.is_some())?;
    let png = Png::parse(&encoded)?;
    let mut chunks = png.chunks();
    let mut output = SIGNATURE.to_vec();
    output.extend_from_slice(chunks.next().ok_or(INVALID)?.raw);
    write_conversion_metadata(&mut output, metadata)?;
    let stamp = comment.map(comment_chunk).transpose()?;
    for chunk in chunks {
        if chunk.kind == *b"IEND"
            && let Some(stamp) = &stamp
        {
            output.extend_from_slice(stamp);
        }
        output.extend_from_slice(chunk.raw);
    }
    Ok(output)
}

fn conversion_metadata<'a>(
    chunks: impl Iterator<Item = Chunk<'a>>,
    strip: bool,
    budget: u64,
) -> Result<Metadata, Error> {
    let mut metadata = Metadata::default();
    for chunk in chunks {
        let body = &chunk.raw[8..chunk.raw.len() - 4];
        match &chunk.kind {
            b"mDCV" | b"cLLI" => return Err(Error::Hdr("PNG HDR metadata")),
            b"cICP" if matches!(body.get(1), Some(16 | 18)) => {
                return Err(Error::Hdr("PNG HDR transfer function"));
            }
            b"eXIf" if metadata.exif.is_none() => metadata.exif = Some(body.to_vec()),
            b"iCCP" => {
                let compressed = after_nul(body)?;
                let compressed = compressed.strip_prefix(&[0]).ok_or(INVALID)?;
                if metadata
                    .icc
                    .replace(inflate_metadata(compressed, budget)?)
                    .is_some()
                {
                    return Err(Error::Layout("multiple PNG ICC profiles"));
                }
            }
            b"iTXt" if !strip => {
                let Some(rest) = body.strip_prefix(XMP) else {
                    continue;
                };
                let (flags, fields) = rest.split_first_chunk::<2>().ok_or(INVALID)?;
                let text = after_nul(after_nul(fields)?)?;
                let xmp = match flags {
                    [0, 0] => text.to_vec(),
                    [1, 0] => inflate_metadata(text, budget)?,
                    _ => return Err(INVALID),
                };
                if metadata.xmp.replace(xmp).is_some() {
                    return Err(Error::Layout("multiple PNG XMP packets"));
                }
            }
            _ => {}
        }
    }
    Ok(metadata)
}

fn write_conversion_metadata(output: &mut Vec<u8>, metadata: &Metadata) -> Result<(), Error> {
    if let Some(icc) = &metadata.icc {
        let mut zlib = ZlibEncoder::new(b"ICC\0\0".to_vec(), Compression::default());
        let body = zlib
            .write_all(icc)
            .and_then(|_| zlib.finish())
            .map_err(|e| Error::Encode(e.to_string()))?;
        output.extend_from_slice(&chunk_bytes(b"iCCP", &body)?);
    }
    if let Some(exif) = &metadata.exif {
        output.extend_from_slice(&chunk_bytes(b"eXIf", exif)?);
    }
    if let Some(xmp) = &metadata.xmp {
        std::str::from_utf8(xmp).map_err(|_| Error::Layout("PNG XMP must be UTF-8"))?;
        output.extend_from_slice(&chunk_bytes(b"iTXt", &[XMP, b"\0\0\0\0", xmp].concat())?);
    }
    Ok(())
}

impl Png<'_> {
    pub fn optimize(self, rewrite: Option<ExifRewrite>) -> Result<Vec<u8>, Error> {
        self.optimize_with_level(rewrite, DEFAULT_LEVEL, None)
    }

    /// Recompress the image data at `level`, keeping the other chunks in
    /// order, and add `comment` as a `Comment` chunk before `IEND`.
    pub fn optimize_with_level(
        self,
        rewrite: Option<ExifRewrite>,
        level: u8,
        comment: Option<&str>,
    ) -> Result<Vec<u8>, Error> {
        let stamp = comment.map(comment_chunk).transpose()?;
        // Only feed the image coding chunks to the compressor. Metadata never
        // passes through its parser or serializer and keeps its original order.
        let mut coding = SIGNATURE.to_vec();
        for chunk in self
            .chunks()
            .filter(|c| matches!(&c.kind, b"IHDR" | b"PLTE" | b"tRNS" | b"IDAT" | b"IEND"))
        {
            coding.extend_from_slice(chunk.raw);
        }
        let options = oxipng::Options {
            bit_depth_reduction: false,
            color_type_reduction: false,
            palette_reduction: false,
            grayscale_reduction: false,
            optimize_alpha: false,
            interlace: None,
            ..oxipng::Options::from_preset(level.min(6))
        };
        let recompressed = oxipng::optimize_from_memory(&coding, &options)
            .map_err(|error| Error::Encode(error.to_string()))?;
        let recompressed = Png::parse(&recompressed)?;
        let original = Png::parse(&coding)?;
        let idat = if recompressed.idat.len() < self.idat.len()
            && original.retained_chunks_equal(recompressed, None, None)
        {
            recompressed.idat
        } else {
            self.idat
        };
        let mut output = SIGNATURE.to_vec();
        let mut wrote_idat = false;
        for chunk in self.chunks() {
            if chunk.kind == *b"IDAT" {
                if !wrote_idat {
                    output.extend_from_slice(idat);
                    wrote_idat = true;
                }
                continue;
            }
            if chunk.kind == *b"IEND"
                && let Some(stamp) = &stamp
            {
                output.extend_from_slice(stamp);
            }
            if let Some(raw) = chunk.retained(rewrite) {
                output.extend_from_slice(&raw);
            }
        }
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::{Chunk, comment_chunk, comment_text};

    #[test]
    fn comment_chunks_round_trip_ascii_and_unicode() {
        for (text, kind) in [
            ("Optimized by A 1.0", b"tEXt"),
            ("Otimizado por Ç 1.0", b"iTXt"),
        ] {
            let raw = comment_chunk(text).expect("comment chunk");
            assert_eq!(&raw[4..8], kind);
            let chunk = Chunk {
                kind: *kind,
                raw: &raw,
            };
            assert_eq!(comment_text(chunk).as_deref(), Some(text));
        }
        assert!(comment_chunk("a\0b").is_err());
    }
}
#[path = "apng.rs"]
mod apng;
pub use apng::{Apng, ApngCanvas, ApngFrames, encode as encode_animation};
