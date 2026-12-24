//! JPEG XL container framing, header inspection and guarded raster coding.
mod coding;

use std::{
    borrow::Cow,
    io::{Cursor, Read},
};

use jxl_bitstream::Bitstream;
use jxl_oxide::{ExtraChannelType, ImageHeader, color::ColourEncoding, image::BitDepth};
use jxl_oxide_common::Bundle;

use super::{
    Error, ExifRewrite, Metadata,
    bmff::{self, BoxRef},
};
pub use coding::Raster;

const INVALID: Error = Error::Invalid("JPEG XL");
const SIGNATURE: &[u8] = b"\0\0\0\x0cJXL \r\n\x87\n";
const MAX_BOXES: usize = 4096;
const MAX_EXIF: u64 = 4 << 20;

pub fn encode(
    image: &crate::Samples,
    depth: u32,
    distance: Option<f32>,
    metadata: &Metadata,
    cancel: &std::sync::atomic::AtomicBool,
    effort: Option<u8>,
) -> Result<Vec<u8>, Error> {
    let raster = Raster::from_samples(image, depth, metadata.icc.as_deref())?;
    let encoded = coding::encode(&raster, distance, cancel, effort)?;
    if metadata.exif.is_none() && metadata.xmp.is_none() {
        return Ok(encoded);
    }
    let parsed = Jxl::parse(&encoded)?;
    let mut output = SIGNATURE.to_vec();
    bmff::push(&mut output, b"ftyp", b"jxl \0\0\0\0jxl ").ok_or(INVALID)?;
    if parsed.level > 5 {
        bmff::push(&mut output, b"jxll", &[parsed.level]).ok_or(INVALID)?;
    }
    bmff::push(&mut output, b"jxlc", &parsed.codestream).ok_or(INVALID)?;
    if let Some(exif) = &metadata.exif {
        bmff::push(&mut output, b"Exif", &[&[0; 4], exif.as_slice()].concat()).ok_or(INVALID)?;
    }
    if let Some(xmp) = &metadata.xmp {
        bmff::push(&mut output, b"xml ", xmp).ok_or(INVALID)?;
    }
    Ok(output)
}

/// What a codestream header says, whether or not the engine supports it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeaderSummary {
    pub dimensions: (u32, u32),
    pub bits_per_sample: u32,
    pub float_samples: bool,
    /// XYB coding is lossy; without it the image is usually lossless.
    pub xyb: bool,
    pub gray: bool,
    pub alpha: bool,
    pub extra_channels: usize,
    pub orientation: u32,
    /// Plays, 0 being endless; `None` for a still image.
    pub animation_plays: Option<u32>,
    pub hdr: bool,
}

/// Read only the header of a bare codestream.
pub fn read_header(codestream: &[u8]) -> Option<HeaderSummary> {
    let header = ImageHeader::parse(&mut Bitstream::new(codestream), ()).ok()?;
    let metadata = &header.metadata;
    Some(HeaderSummary {
        dimensions: (header.size.width, header.size.height),
        bits_per_sample: metadata.bit_depth.bits_per_sample(),
        float_samples: matches!(metadata.bit_depth, BitDepth::FloatSample { .. }),
        xyb: metadata.xyb_encoded,
        gray: metadata.grayscale(),
        alpha: metadata
            .ec_info
            .iter()
            .any(|channel| matches!(channel.ty, ExtraChannelType::Alpha { .. })),
        extra_channels: metadata.ec_info.len(),
        orientation: metadata.orientation,
        animation_plays: metadata.animation.as_ref().map(|a| a.num_loops),
        hdr: metadata.tone_mapping.intensity_target > 255.0
            || matches!(&metadata.colour_encoding, ColourEncoding::Enum(c) if c.is_hdr()),
    })
}

/// Decompress the body of a `brob` box: the original kind and content.
pub fn unpack_box(body: &[u8]) -> Option<([u8; 4], Vec<u8>)> {
    let (kind, packed) = body.split_first_chunk::<4>()?;
    Some((*kind, unbrotli(packed).ok()?))
}

fn unbrotli(packed: &[u8]) -> Result<Vec<u8>, Error> {
    let mut decoded = Vec::new();
    brotli_decompressor::Decompressor::new(Cursor::new(packed), 4096)
        .take(MAX_EXIF + 1)
        .read_to_end(&mut decoded)
        .map_err(|_| Error::Layout("invalid compressed JPEG XL metadata"))?;
    if decoded.len() as u64 > MAX_EXIF {
        return Err(Error::Layout("compressed JPEG XL metadata exceeds limit"));
    }
    Ok(decoded)
}

/// Box kinds [`Jxl::parse`] recognises, compressed (`brob`) or not.
fn known_box(kind: &[u8; 4]) -> bool {
    matches!(
        kind,
        b"ftyp"
            | b"jxlc"
            | b"jxlp"
            | b"jbrd"
            | b"jhgm"
            | b"jumb"
            | b"jxll"
            | b"Exif"
            | b"xml "
            | b"free"
            | b"skip"
    )
}

/// A container without top-level boxes of unknown kind (plain or
/// compressed), and how many were removed; `None` for a bare codestream,
/// when there are none, or when the boxes cannot be walked. The codestream
/// lives in its own boxes and nothing refers to a box by offset. The result
/// still faces every rule of [`Jxl::parse`].
pub fn without_unknown_boxes(data: &[u8]) -> Option<(Vec<u8>, usize)> {
    let mut rest = data.strip_prefix(SIGNATURE)?;
    let mut out = SIGNATURE.to_vec();
    let mut dropped = 0;
    while !rest.is_empty() {
        let frame = bmff::take(&mut rest)?;
        let known = if frame.kind == *b"brob" {
            matches!(
                frame.body.first_chunk::<4>()?,
                b"Exif" | b"xml " | b"jumb" | b"jbrd"
            )
        } else {
            known_box(&frame.kind)
        };
        if known {
            out.extend_from_slice(frame.raw);
        } else {
            dropped += 1;
        }
    }
    (dropped > 0).then_some((out, dropped))
}

/// Edit the EXIF and XMP boxes; `None` when nothing changed. A compressed
/// box that changes is written uncompressed. Nothing refers to a box by
/// offset, so its size may change.
pub fn edit_metadata(data: &[u8], edit: super::MetadataEdit<'_>) -> Result<Option<Vec<u8>>, Error> {
    let Some(mut rest) = data.strip_prefix(SIGNATURE) else {
        return Ok(None); // a bare codestream has no metadata
    };
    let mut out = SIGNATURE.to_vec();
    let mut changed = false;
    while !rest.is_empty() {
        let frame = bmff::take(&mut rest).ok_or(INVALID)?;
        let kind = if frame.kind == *b"brob" {
            *frame.body.first_chunk::<4>().ok_or(INVALID)?
        } else {
            frame.kind
        };
        if !matches!(&kind, b"Exif" | b"xml ") {
            out.extend_from_slice(frame.raw);
            continue;
        }
        let entry = BoxEntry { frame, kind };
        let mut body = entry.payload()?.into_owned();
        let edited = if kind == *b"xml " {
            edit(super::Block::Xmp, &mut body)
        } else {
            let offset = body
                .first_chunk::<4>()
                .and_then(|b| 4usize.checked_add(u32::from_be_bytes(*b) as usize))
                .filter(|&offset| offset <= body.len())
                .ok_or(INVALID)?;
            let prefix = body.len() - offset - super::bare_exif(&body[offset..]).len();
            edit(super::Block::Exif, &mut body[offset + prefix..])
        };
        if edited.map_err(Error::Layout)? {
            changed = true;
            bmff::push(&mut out, &kind, &body).ok_or(INVALID)?;
        } else {
            out.extend_from_slice(frame.raw);
        }
    }
    Ok(changed.then_some(out))
}

#[derive(Debug)]
struct BoxEntry<'a> {
    frame: BoxRef<'a>,
    kind: [u8; 4],
}

#[derive(Debug)]
pub struct Jxl<'a> {
    data: &'a [u8],
    codestream: Cow<'a, [u8]>,
    boxes: Vec<BoxEntry<'a>>,
    fragments: usize,
    level: u8,
    header: ImageHeader,
    pub dimensions: (u32, u32),
    pub credentials: bool,
}

impl<'a> Jxl<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, Error> {
        let mut boxes = Vec::new();
        let mut fragments = 0;
        let mut level = None;
        let mut credentials = false;
        let codestream = if let Some(mut rest) = data.strip_prefix(SIGNATURE) {
            let frame = bmff::take(&mut rest).ok_or(INVALID)?;
            if frame.kind != *b"ftyp"
                || !frame.body.starts_with(b"jxl ")
                || frame.body.len() < 12
                || !frame.body.len().is_multiple_of(4)
            {
                return Err(INVALID);
            }
            boxes.push(BoxEntry {
                frame,
                kind: frame.kind,
            });
            let mut single = None;
            let mut parts = Vec::new();
            let mut last = false;
            while !rest.is_empty() {
                if boxes.len() >= MAX_BOXES {
                    return Err(Error::Layout("too many JPEG XL boxes"));
                }
                let frame = bmff::take(&mut rest).ok_or(INVALID)?;
                let kind = if frame.kind == *b"brob" {
                    let kind = *frame.body.first_chunk::<4>().ok_or(INVALID)?;
                    match &kind {
                        b"Exif" | b"xml " | b"jumb" | b"jbrd" => kind,
                        _ => return Err(Error::Auxiliary("unknown compressed JPEG XL box")),
                    }
                } else {
                    frame.kind
                };
                match &kind {
                    b"jxlc" if single.is_none() && fragments == 0 => single = Some(frame.body),
                    b"jxlp" if single.is_none() && !last => {
                        let (seq, piece) = frame.body.split_first_chunk::<4>().ok_or(INVALID)?;
                        let seq = u32::from_be_bytes(*seq);
                        if (seq & 0x7fff_ffff) as usize != fragments || piece.is_empty() {
                            return Err(INVALID);
                        }
                        last = seq >> 31 != 0;
                        fragments += 1;
                        parts.extend_from_slice(piece);
                    }
                    b"jxlc" | b"jxlp" => return Err(INVALID),
                    b"jbrd" => return Err(Error::Unsupported("JPEG reconstruction data")),
                    b"jhgm" => return Err(Error::Hdr("JPEG XL gain map")),
                    b"jumb" => credentials = true,
                    b"jxll" => {
                        let [value @ (5 | 10)] = frame.body else {
                            return Err(INVALID);
                        };
                        if level.replace(*value).is_some() {
                            return Err(INVALID);
                        }
                    }
                    b"Exif" | b"xml " | b"free" | b"skip" => {}
                    _ => return Err(Error::Auxiliary("unknown JPEG XL box")),
                }
                boxes.push(BoxEntry { frame, kind });
            }
            match single {
                Some(stream) => Cow::Borrowed(stream),
                None if last => Cow::Owned(parts),
                _ => return Err(INVALID),
            }
        } else {
            Cow::Borrowed(data)
        };
        let header =
            ImageHeader::parse(&mut Bitstream::new(&codestream), ()).map_err(|_| INVALID)?;
        let metadata = &header.metadata;
        if metadata.animation.is_some() {
            return Err(Error::Unsupported("animated JPEG XL"));
        }
        if metadata.preview.is_some() {
            return Err(Error::Unsupported("JPEG XL preview frames"));
        }
        if metadata.tone_mapping.intensity_target > 255.0
            || matches!(&metadata.colour_encoding, ColourEncoding::Enum(c) if c.is_hdr())
        {
            return Err(Error::Hdr("HDR JPEG XL"));
        }
        if metadata.orientation != 1 || metadata.intrinsic_size.is_some() {
            return Err(Error::Unsupported(
                "JPEG XL codestream orientation or intrinsic size",
            ));
        }
        if !matches!(
            metadata.bit_depth,
            BitDepth::IntegerSample {
                bits_per_sample: 1..=16
            }
        ) {
            return Err(Error::Unsupported("JPEG XL sample depth"));
        }
        if metadata.ec_info.len() > 1
            || metadata.ec_info.iter().any(|channel| {
                !matches!(
                    channel.ty,
                    ExtraChannelType::Alpha {
                        alpha_associated: false
                    }
                ) || channel.bit_depth != metadata.bit_depth
                    || channel.dim_shift != 0
            })
        {
            return Err(Error::Unsupported("JPEG XL extra channels or alpha layout"));
        }
        let dimensions = (header.size.width, header.size.height);
        if dimensions.0 == 0 || dimensions.1 == 0 {
            return Err(INVALID);
        }
        Ok(Self {
            data,
            codestream,
            boxes,
            fragments,
            level: level.unwrap_or(5),
            header,
            dimensions,
            credentials,
        })
    }

    /// XYB codestreams require scored optimization.
    pub fn uses_xyb(&self) -> bool {
        self.header.metadata.xyb_encoded
    }

    /// The caller checks the header's dimensions and budget before decoding.
    pub fn encode(
        &self,
        raster: &Raster,
        distance: Option<f32>,
        rewrite: Option<ExifRewrite>,
        unsigned: bool,
        cancelled: &std::sync::atomic::AtomicBool,
    ) -> Result<Vec<u8>, Error> {
        self.encode_with_effort(raster, distance, rewrite, unsigned, cancelled, None)
    }

    pub fn encode_with_effort(
        &self,
        raster: &Raster,
        distance: Option<f32>,
        rewrite: Option<ExifRewrite>,
        unsigned: bool,
        cancelled: &std::sync::atomic::AtomicBool,
        effort: Option<u8>,
    ) -> Result<Vec<u8>, Error> {
        let encoded = coding::encode(raster, distance, cancelled, effort)?;
        let candidate = Jxl::parse(&encoded)?;
        if candidate.level > self.level {
            return Err(Error::Unsupported(
                "JPEG XL encoder needs a higher codestream level",
            ));
        }
        self.rebuild(&candidate.codestream, rewrite, unsigned)
    }

    pub fn metadata_equal(
        &self,
        candidate: &Jxl<'_>,
        rewrite: Option<ExifRewrite>,
        unsigned: bool,
    ) -> Result<bool, Error> {
        Ok(self.rebuild(&candidate.codestream, rewrite, unsigned)? == candidate.data)
    }

    pub fn tiff_orientation(&self, read: fn(&[u8]) -> Option<u16>) -> Result<Option<u16>, Error> {
        for entry in &self.boxes {
            if entry.kind == *b"Exif"
                && let Some(value) = entry.exif()?.as_deref().and_then(read)
            {
                return Ok(Some(value));
            }
        }
        Ok(None)
    }

    pub fn conversion_metadata(&self, strip: bool) -> Result<Metadata, Error> {
        let mut metadata = Metadata::default();
        for entry in &self.boxes {
            let (field, bytes) = match &entry.kind {
                b"Exif" => (&mut metadata.exif, entry.exif()?.ok_or(INVALID)?),
                b"xml " if !strip => (&mut metadata.xmp, entry.payload()?),
                _ => continue,
            };
            if field.replace(bytes.into_owned()).is_some() {
                return Err(Error::Layout(
                    "multiple JPEG XL metadata boxes of the same kind",
                ));
            }
        }
        Ok(metadata)
    }

    fn rebuild(
        &self,
        stream: &[u8],
        rewrite: Option<ExifRewrite>,
        unsigned: bool,
    ) -> Result<Vec<u8>, Error> {
        if self.boxes.is_empty() {
            return Ok(stream.to_vec());
        }
        let mut output = SIGNATURE.to_vec();
        let mut fragment = 0;
        let mut remainder = stream;
        let fragment_count = self.fragments.min(stream.len());
        let mut orientation_written = false;
        for entry in &self.boxes {
            match &entry.kind {
                b"jxlc" => bmff::push(&mut output, b"jxlc", stream).ok_or(INVALID)?,
                b"jxlp" if fragment < fragment_count => {
                    let remaining = fragment_count - fragment;
                    let seq = fragment as u32 | if remaining == 1 { 1 << 31 } else { 0 };
                    let (piece, rest) = remainder.split_at(remainder.len().div_ceil(remaining));
                    remainder = rest;
                    let body = [&seq.to_be_bytes(), piece].concat();
                    bmff::push(&mut output, b"jxlp", &body).ok_or(INVALID)?;
                    fragment += 1;
                }
                b"jxlp" => {}
                b"jumb" if unsigned => {}
                b"Exif" if rewrite.is_some() => {
                    let rewrite = rewrite.ok_or(INVALID)?;
                    if let Some(tiff) = entry.exif()?.as_deref().and_then(rewrite) {
                        if orientation_written {
                            return Err(Error::Layout("multiple JPEG XL orientation boxes"));
                        }
                        bmff::push(&mut output, b"Exif", &[&[0; 4], tiff.as_slice()].concat())
                            .ok_or(INVALID)?;
                        orientation_written = true;
                    }
                }
                b"xml " | b"free" | b"skip" if rewrite.is_some() => {}
                _ => output.extend_from_slice(entry.frame.raw),
            }
        }
        Ok(output)
    }
}

impl BoxEntry<'_> {
    fn payload(&self) -> Result<Cow<'_, [u8]>, Error> {
        Ok(if self.frame.kind == *b"brob" {
            Cow::Owned(unbrotli(&self.frame.body[4..])?)
        } else {
            Cow::Borrowed(self.frame.body)
        })
    }

    fn exif(&self) -> Result<Option<Cow<'_, [u8]>>, Error> {
        let bytes = self.payload()?;
        let Some(offset) = bytes
            .first_chunk::<4>()
            .and_then(|b| 4usize.checked_add(u32::from_be_bytes(*b) as usize))
        else {
            return Ok(None);
        };
        Ok(match bytes {
            Cow::Borrowed(bytes) => bytes.get(offset..).map(Cow::Borrowed),
            Cow::Owned(mut bytes) if offset <= bytes.len() => {
                Some(Cow::Owned(bytes.split_off(offset)))
            }
            _ => None,
        })
    }
}
