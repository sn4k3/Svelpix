//! PNG recompresses the IDAT run and applies the requested metadata policy.

use std::{borrow::Cow, io::Cursor};

pub const DEFAULT_LEVEL: u8 = 2;

use super::{Error, ExifRewrite};
use crate::resize::{Samples, from8, to8};

const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const INVALID: Error = Error::Invalid("PNG");

#[derive(Debug, Clone, Copy)]
struct Chunk<'a> {
    kind: [u8; 4],
    raw: &'a [u8],
}

impl<'a> Chunk<'a> {
    fn retained(self, rewrite: Option<ExifRewrite>) -> Option<Cow<'a, [u8]>> {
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
    let len = u32::try_from(body.len()).map_err(|_| Error::Encode("PNG comment".into()))?;
    let mut raw = len.to_be_bytes().to_vec();
    raw.extend_from_slice(kind);
    raw.extend_from_slice(&body);
    raw.extend_from_slice(&crc32fast::hash(&raw[4..]).to_be_bytes());
    Ok(raw)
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
                b"acTL" => animated = true,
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

    /// Whether `candidate` carries exactly this file's retained chunks, in
    /// order, plus the `comment` chunk before `IEND` when one is given.
    pub fn retained_chunks_equal(
        self,
        candidate: Png<'_>,
        rewrite: Option<ExifRewrite>,
        comment: Option<&str>,
    ) -> bool {
        let Ok(stamp) = comment.map(comment_chunk).transpose() else {
            return false;
        };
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
            .filter(|chunk| chunk.kind != *b"IDAT")
            .map(|chunk| Cow::Borrowed(chunk.raw)))
    }

    /// The text of every uncompressed `Comment` chunk, in file order.
    pub fn comments(self) -> Vec<String> {
        self.chunks().filter_map(comment_text).collect()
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
        let limits = png::Limits {
            bytes: usize::try_from(budget).unwrap_or(usize::MAX),
        };
        let mut decoder = png::Decoder::new_with_limits(Cursor::new(self.data), limits);
        decoder.set_ignore_text_chunk(true);
        decoder.set_ignore_iccp_chunk(true);
        decoder.set_transformations(png::Transformations::EXPAND);
        let decode_err = |e: png::DecodingError| Error::Decode(e.to_string());
        let mut reader = decoder.read_info().map_err(decode_err)?;
        let len = reader.output_buffer_size().ok_or(INVALID)?;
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
        let options = oxipng::Options {
            optimize_alpha: false,
            ..oxipng::Options::from_preset(level.min(6))
        };
        let encoded = raw
            .create_optimized_png(&options)
            .map_err(|e| Error::Encode(e.to_string()))?;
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
