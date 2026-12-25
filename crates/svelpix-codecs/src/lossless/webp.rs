//! Validate the RIFF envelope independently of the libwebp bitstream decoder.
use super::{Error, ExifRewrite, Metadata};
use crate::resize::{Samples, from8, to8};
use crate::{DecodedImage, PixelLayout};
use webp::{Decoder, Encoder, WebPConfig};

#[path = "animated_webp.rs"]
mod animated;
pub use animated::{AnimatedWebp, has_animation_flag};
pub use animated::{encode_webp_frames, with_animation_metadata};

const INVALID: Error = Error::Invalid("WebP");
const ANIMATION: Error = Error::Unsupported("animated WebP");
/// Lossless coding effort. 100 also tries every coding mode exhaustively,
/// which took about 20 times longer on photos for files 0.3-0.9% smaller.
const LOSSLESS_EFFORT: f32 = 75.0;

fn encode_pixels(
    image: &Samples,
    lossless: bool,
    quality: u8,
    sharp_yuv: bool,
) -> Result<Vec<u8>, Error> {
    let (width, height) = (image.width, image.height);
    if !(1..=16383).contains(&width) || !(1..=16383).contains(&height) {
        return Err(Error::Unsupported("libwebp dimension limit"));
    }
    if !matches!(
        (image.channels, image.alpha),
        (1, false) | (2, true) | (3, false) | (4, true)
    ) || image.data.len() != (width * height) as usize * image.channels
    {
        return Err(INVALID);
    }
    let rgba: Vec<u8> = image
        .data
        .chunks_exact(image.channels)
        .flat_map(|p| match p {
            [gray] => [to8(*gray), to8(*gray), to8(*gray), 255],
            [gray, a] => [to8(*gray), to8(*gray), to8(*gray), to8(*a)],
            [r, g, b] => [to8(*r), to8(*g), to8(*b), 255],
            [r, g, b, a] => [to8(*r), to8(*g), to8(*b), to8(*a)],
            _ => unreachable!("validated sample layout"),
        })
        .collect();
    let mut config = WebPConfig::new().map_err(|_| Error::Encode("WebP configuration".into()))?;
    config.lossless = i32::from(lossless);
    config.method = 6;
    config.exact = 1;
    config.alpha_quality = 100;
    config.use_sharp_yuv = i32::from(sharp_yuv && !lossless);
    config.quality = if lossless {
        LOSSLESS_EFFORT
    } else {
        f32::from(quality)
    };
    Encoder::from_rgba(&rgba, width, height)
        .encode_advanced(&config)
        .map(|bytes| bytes.to_vec())
        .map_err(|e| Error::Encode(format!("{e:?}")))
}

pub fn encode(
    image: &Samples,
    lossless: bool,
    quality: u8,
    metadata: &Metadata,
) -> Result<Vec<u8>, Error> {
    let bytes = encode_pixels(image, lossless, quality, true)?;
    let encoded = Webp::parse(&bytes)?;
    if metadata == &Metadata::default() {
        return Ok(bytes);
    }
    let fields = [
        (b"ICCP", 32, &metadata.icc),
        (b"EXIF", 8, &metadata.exif),
        (b"XMP ", 4, &metadata.xmp),
    ];
    let flags = fields
        .iter()
        .filter(|(_, _, bytes)| bytes.is_some())
        .fold(u8::from(encoded.alpha) * 16, |flags, (_, bit, _)| {
            flags | bit
        });
    let mut result = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0".to_vec();
    result.extend([flags, 0, 0, 0]);
    result.extend_from_slice(&(image.width - 1).to_le_bytes()[..3]);
    result.extend_from_slice(&(image.height - 1).to_le_bytes()[..3]);
    for (kind, bit, data) in fields {
        if bit == 8 {
            for chunk in encoded.image_chunks() {
                result.extend_from_slice(chunk);
            }
        }
        if let Some(data) = data {
            let len = u32::try_from(data.len()).map_err(|_| INVALID)?;
            result.extend_from_slice(kind);
            result.extend_from_slice(&len.to_le_bytes());
            result.extend_from_slice(data);
            if len % 2 != 0 {
                result.push(0);
            }
        }
    }
    let size = u32::try_from(result.len() - 8).map_err(|_| INVALID)?;
    result[4..8].copy_from_slice(&size.to_le_bytes());
    Ok(result)
}

/// `data` without chunks of unknown kind, and how many were
/// removed; `None` when there are none or the RIFF envelope is broken or
/// followed by other data. Unknown chunks are ignorable by the WebP
/// specification and nothing points to them by offset, so only the RIFF size
/// changes. The result still faces every usual rule.
pub fn without_unknown_chunks(data: &[u8]) -> Option<(Vec<u8>, usize)> {
    let (header, mut rest) = data.split_first_chunk::<12>()?;
    if &header[..4] != b"RIFF"
        || &header[8..] != b"WEBP"
        || le32(&header[4..8]).ok()? as usize != data.len() - 8
    {
        return None;
    }
    let mut out = header.to_vec();
    let mut dropped = 0;
    while !rest.is_empty() {
        let (raw, body) = next_chunk(&mut rest).ok()?;
        if &raw[..4] == b"ANMF" {
            let (header, mut frame) = body.split_first_chunk::<16>()?;
            let mut retained = header.to_vec();
            let before = dropped;
            while !frame.is_empty() {
                let (subchunk, _) = next_chunk(&mut frame).ok()?;
                if known_chunk(&subchunk[..4]) {
                    retained.extend_from_slice(subchunk);
                } else {
                    dropped += 1;
                }
            }
            if before == dropped {
                out.extend_from_slice(raw);
            } else {
                write_chunk(&mut out, b"ANMF", &retained).ok()?;
            }
        } else if known_chunk(&raw[..4]) {
            out.extend_from_slice(raw);
        } else {
            dropped += 1;
        }
    }
    finish_riff(&mut out).ok()?;
    (dropped > 0).then_some((out, dropped))
}

fn known_chunk(kind: &[u8]) -> bool {
    matches!(
        kind,
        b"VP8X" | b"ICCP" | b"ANIM" | b"ANMF" | b"EXIF" | b"XMP " | b"ALPH" | b"VP8 " | b"VP8L"
    )
}

/// Edit the EXIF and XMP chunks in place, of animations too; `None` when
/// nothing changed.
pub fn edit_metadata(data: &[u8], edit: super::MetadataEdit<'_>) -> Result<Option<Vec<u8>>, Error> {
    let (header, mut rest) = data.split_first_chunk::<12>().ok_or(INVALID)?;
    if &header[..4] != b"RIFF" || &header[8..] != b"WEBP" {
        return Err(INVALID);
    }
    let mut blocks = Vec::new();
    while !rest.is_empty() {
        let (head, _) = rest.split_first_chunk::<8>().ok_or(INVALID)?;
        let len = le32(&head[4..])? as usize;
        let size = len.checked_add(8 + len % 2).ok_or(INVALID)?;
        let (raw, tail) = rest.split_at_checked(size).ok_or(INVALID)?;
        rest = tail;
        let body = &raw[8..8 + len];
        match &head[..4] {
            b"EXIF" => blocks.push((super::Block::Exif, super::bare_exif(body))),
            b"XMP " => blocks.push((super::Block::Xmp, body)),
            _ => {}
        }
    }
    super::edit_slices(data, blocks, edit)
}

#[derive(Debug)]
pub struct Webp<'a> {
    data: &'a [u8],
    chunks: Vec<&'a [u8]>,
    pub dimensions: (u32, u32),
    pub lossless: bool,
    pub icc: Option<&'a [u8]>,
    alpha: bool,
}

fn le24(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], 0])
}

fn le32(bytes: &[u8]) -> Result<u32, Error> {
    Ok(u32::from_le_bytes(bytes.try_into().map_err(|_| INVALID)?))
}

fn next_chunk<'a>(rest: &mut &'a [u8]) -> Result<(&'a [u8], &'a [u8]), Error> {
    let (head, _) = rest.split_first_chunk::<8>().ok_or(INVALID)?;
    let len = le32(&head[4..])? as usize;
    let size = len.checked_add(8 + len % 2).ok_or(INVALID)?;
    let (raw, tail) = rest.split_at_checked(size).ok_or(INVALID)?;
    *rest = tail;
    Ok((raw, &raw[8..8 + len]))
}

fn image_header(kind: &[u8], body: &[u8]) -> Result<((u32, u32), bool), Error> {
    match kind {
        b"VP8 " if body.len() >= 10 && body[0] & 1 == 0 && body[3..6] == [0x9d, 1, 0x2a] => {
            let size = |a, b| u32::from(u16::from_le_bytes([a, b]) & 0x3fff);
            Ok(((size(body[6], body[7]), size(body[8], body[9])), false))
        }
        b"VP8L" if body.len() >= 5 && body[0] == 0x2f && body[4] & 0xe0 == 0 => {
            let bits = le32(&body[1..5])?;
            Ok((
                (1 + (bits & 0x3fff), 1 + ((bits >> 14) & 0x3fff)),
                bits & (1 << 28) != 0,
            ))
        }
        _ => Err(INVALID),
    }
}

fn finish_riff(result: &mut [u8]) -> Result<(), Error> {
    let size = u32::try_from(result.len() - 8).map_err(|_| INVALID)?;
    result[4..8].copy_from_slice(&size.to_le_bytes());
    Ok(())
}

fn write_chunk(result: &mut Vec<u8>, kind: &[u8; 4], bytes: &[u8]) -> Result<(), Error> {
    let len = u32::try_from(bytes.len()).map_err(|_| INVALID)?;
    result.extend_from_slice(kind);
    result.extend_from_slice(&len.to_le_bytes());
    result.extend_from_slice(bytes);
    if !len.is_multiple_of(2) {
        result.push(0);
    }
    Ok(())
}

fn retained_chunk(
    result: &mut Vec<u8>,
    chunk: &[u8],
    strip: bool,
    exif: Option<&[u8]>,
) -> Result<(), Error> {
    match &chunk[..4] {
        b"VP8X" if strip => {
            let start = result.len();
            result.extend_from_slice(chunk);
            result[start + 8] = (result[start + 8] & !12) | if exif.is_some() { 8 } else { 0 };
        }
        b"EXIF" if strip => {
            if let Some(tiff) = exif {
                write_chunk(result, b"EXIF", tiff)?;
            }
        }
        b"XMP " if strip => {}
        _ => result.extend_from_slice(chunk),
    }
    Ok(())
}

impl<'a> Webp<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, Error> {
        let (header, mut rest) = data.split_first_chunk::<12>().ok_or(INVALID)?;
        if &header[..4] != b"RIFF"
            || &header[8..] != b"WEBP"
            || le32(&header[4..8])? as usize != data.len() - 8
        {
            return Err(INVALID);
        }
        let mut chunks = Vec::new();
        let mut flags = None;
        let mut canvas = None;
        let mut dimensions = None;
        let mut icc = None;
        let mut metadata = 0;
        let mut alpha = false;
        let mut lossless = false;
        while !rest.is_empty() {
            let (raw, body) = next_chunk(&mut rest)?;
            let len = body.len();
            match &raw[..4] {
                b"ANIM" | b"ANMF" => return Err(ANIMATION),
                b"VP8X" => {
                    if !chunks.is_empty()
                        || len != 10
                        || body[0] & 0xc1 != 0
                        || body[1..4] != [0; 3]
                    {
                        return Err(INVALID);
                    }
                    if body[0] & 2 != 0 {
                        return Err(ANIMATION);
                    }
                    flags = Some(body[0]);
                    canvas = Some((1 + le24(&body[4..7]), 1 + le24(&body[7..10])));
                }
                b"ICCP" => {
                    if icc.is_some() || dimensions.is_some() || alpha {
                        return Err(INVALID);
                    }
                    icc = Some(body);
                    metadata |= 32;
                }
                b"EXIF" | b"XMP " => {
                    let flag = if &raw[..4] == b"EXIF" { 8 } else { 4 };
                    if dimensions.is_none() || metadata & flag != 0 {
                        return Err(INVALID);
                    }
                    metadata |= flag;
                }
                b"ALPH" => {
                    if dimensions.is_some() || alpha || len < 2 {
                        return Err(INVALID);
                    }
                    alpha = true;
                }
                b"VP8 " => {
                    if dimensions.is_some() {
                        return Err(INVALID);
                    }
                    dimensions = Some(image_header(b"VP8 ", body)?.0);
                }
                b"VP8L" => {
                    if dimensions.is_some() || alpha {
                        return Err(INVALID);
                    }
                    let (size, has_alpha) = image_header(b"VP8L", body)?;
                    dimensions = Some(size);
                    lossless = true;
                    alpha = has_alpha;
                }
                _ => return Err(Error::Auxiliary("unknown WebP chunk")),
            }
            chunks.push(raw);
        }
        let dimensions = dimensions.ok_or(INVALID)?;
        if dimensions.0 == 0
            || dimensions.1 == 0
            || canvas.is_some_and(|c| c != dimensions)
            || flags.unwrap_or(0) & 0x2c != metadata
            || flags.is_some_and(|f| (f & 16 != 0) != alpha)
            || (alpha && !lossless && flags.is_none())
        {
            return Err(INVALID);
        }
        Ok(Self {
            data,
            chunks,
            dimensions,
            lossless,
            icc,
            alpha,
        })
    }

    pub fn decode(&self) -> Result<Vec<u8>, Error> {
        let decoded = Decoder::new(self.data)
            .decode()
            .ok_or_else(|| Error::Decode("WebP".into()))?;
        if (decoded.width(), decoded.height()) != self.dimensions {
            return Err(INVALID);
        }
        Ok(if decoded.is_alpha() {
            decoded.to_vec()
        } else {
            decoded
                .as_chunks::<3>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[1], p[2], 255])
                .collect()
        })
    }

    pub fn rgb(&self, rgba: &[u8]) -> DecodedImage {
        DecodedImage {
            width: self.dimensions.0 as u16,
            height: self.dimensions.1 as u16,
            layout: PixelLayout::Rgb,
            pixels: rgba
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[1], p[2]])
                .collect(),
        }
    }

    fn image_chunks(&self) -> impl Iterator<Item = &'a [u8]> + '_ {
        self.chunks
            .iter()
            .copied()
            .filter(|c| matches!(&c[..4], b"VP8 " | b"VP8L" | b"ALPH"))
    }

    // Only the metadata flags can change. Keep the original VP8X canvas,
    // ancillary data, ordering and padding even if the encoder omits them.
    fn rebuild(&self, encoded: &Webp<'_>, rewrite: Option<ExifRewrite>) -> Result<Vec<u8>, Error> {
        if self.lossless != encoded.lossless || self.dimensions != encoded.dimensions {
            return Err(INVALID);
        }
        let exif = rewrite
            .zip(self.exif())
            .and_then(|(rewrite, tiff)| rewrite(tiff));
        let mut result = self.data[..12].to_vec();
        for chunk in &self.chunks {
            match &chunk[..4] {
                // libwebp can omit an all-opaque alpha plane. In that case
                // retain the source ALPH so the original VP8X stays valid.
                b"ALPH" if !encoded.image_chunks().any(|c| &c[..4] == b"ALPH") => {
                    result.extend_from_slice(chunk)
                }
                b"ALPH" => {}
                b"VP8 " | b"VP8L" => {
                    for image in encoded.image_chunks() {
                        result.extend_from_slice(image)
                    }
                }
                _ => retained_chunk(&mut result, chunk, rewrite.is_some(), exif.as_deref())?,
            }
        }
        finish_riff(&mut result)?;
        Ok(result)
    }

    pub fn metadata_equal(&self, other: &Webp<'_>, rewrite: Option<ExifRewrite>) -> bool {
        self.rebuild(other, rewrite)
            .is_ok_and(|bytes| bytes == other.data)
    }

    /// The EXIF chunk payload, if any.
    pub fn exif(&self) -> Option<&'a [u8]> {
        self.metadata_chunk(b"EXIF")
    }

    pub fn xmp(&self) -> Option<&'a [u8]> {
        self.metadata_chunk(b"XMP ")
    }

    fn metadata_chunk(&self, kind: &[u8; 4]) -> Option<&'a [u8]> {
        let chunk = self.chunks.iter().find(|c| &c[..4] == kind)?;
        let len = le32(&chunk[4..8]).ok()? as usize;
        chunk.get(8..8 + len)
    }

    /// Whether the container signals alpha. The decoder also synthesizes
    /// opaque alpha samples for RGB images.
    pub fn has_alpha(&self) -> bool {
        self.alpha
    }

    /// Decoded RGBA on the 16-bit scale.
    pub fn samples(&self) -> Result<Samples, Error> {
        Ok(Samples {
            width: self.dimensions.0,
            height: self.dimensions.1,
            channels: 4,
            alpha: true,
            data: self.decode()?.iter().map(|&v| from8(v)).collect(),
        })
    }

    /// Encode `image` (RGBA) with this file's coding (lossy or lossless) and
    /// carry its colour profile and metadata into a canvas of the new size.
    pub fn resized(
        &self,
        image: &Samples,
        quality: u8,
        rewrite: Option<ExifRewrite>,
    ) -> Result<Vec<u8>, Error> {
        let (width, height) = (image.width, image.height);
        let bytes = encode_pixels(image, self.lossless, quality, false)?;
        let encoded = Webp::parse(&bytes)?;
        if encoded.dimensions != (width, height) || encoded.lossless != self.lossless {
            return Err(INVALID);
        }
        // Without VP8X the source has no colour profile or metadata to carry.
        if !self.chunks.iter().any(|c| &c[..4] == b"VP8X") {
            return Ok(bytes);
        }
        let exif = match (rewrite, self.chunks.iter().find(|c| &c[..4] == b"EXIF")) {
            (Some(rewrite), Some(chunk)) => {
                let len = le32(&chunk[4..8])? as usize;
                rewrite(&chunk[8..8 + len])
            }
            _ => None,
        };
        let mut result = self.data[..12].to_vec();
        for chunk in &self.chunks {
            match &chunk[..4] {
                b"VP8X" => {
                    let offset = result.len();
                    result.extend_from_slice(chunk);
                    let flags = &mut result[offset + 8];
                    *flags &= !0x10;
                    if encoded.alpha {
                        *flags |= 0x10;
                    }
                    if rewrite.is_some() {
                        *flags = (*flags & !12) | if exif.is_some() { 8 } else { 0 };
                    }
                    let w = (width - 1).to_le_bytes();
                    let h = (height - 1).to_le_bytes();
                    result[offset + 12..offset + 15].copy_from_slice(&w[..3]);
                    result[offset + 15..offset + 18].copy_from_slice(&h[..3]);
                }
                b"EXIF" if rewrite.is_some() => {
                    if let Some(tiff) = &exif {
                        let len = u32::try_from(tiff.len()).map_err(|_| INVALID)?;
                        result.extend_from_slice(b"EXIF");
                        result.extend_from_slice(&len.to_le_bytes());
                        result.extend_from_slice(tiff);
                        if !len.is_multiple_of(2) {
                            result.push(0);
                        }
                    }
                }
                b"XMP " if rewrite.is_some() => {}
                b"ALPH" => {}
                b"VP8 " | b"VP8L" => {
                    for image in encoded.image_chunks() {
                        result.extend_from_slice(image)
                    }
                }
                _ => result.extend_from_slice(chunk),
            }
        }
        let size = u32::try_from(result.len() - 8).map_err(|_| INVALID)?;
        result[4..8].copy_from_slice(&size.to_le_bytes());
        Webp::parse(&result)?;
        Ok(result)
    }

    pub fn encode(
        &self,
        rgba: &[u8],
        quality: u8,
        rewrite: Option<ExifRewrite>,
    ) -> Result<Vec<u8>, Error> {
        let (width, height) = self.dimensions;
        if rgba.len() != (width * height * 4) as usize {
            return Err(INVALID);
        }
        if width > 16383 || height > 16383 {
            return Err(Error::Unsupported("libwebp dimension limit"));
        }
        let mut config =
            WebPConfig::new().map_err(|_| Error::Encode("WebP configuration".into()))?;
        config.lossless = i32::from(self.lossless);
        config.method = 6;
        config.exact = 1;
        config.alpha_quality = 100;
        config.quality = if self.lossless {
            LOSSLESS_EFFORT
        } else {
            f32::from(quality)
        };
        let bytes = Encoder::from_rgba(rgba, width, height)
            .encode_advanced(&config)
            .map_err(|e| Error::Encode(format!("{e:?}")))?;
        let encoded = Webp::parse(&bytes)?;
        self.rebuild(&encoded, rewrite)
    }
}
