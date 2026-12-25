//! Strict animated WebP envelope and standalone frame wrappers.

use super::{
    Error, ExifRewrite, INVALID, Webp, finish_riff, image_header, known_chunk, le24, le32,
    next_chunk, retained_chunk, write_chunk,
};

use crate::lossless::Metadata;
use crate::lossless::animation::Canvas;
use crate::resize::{Samples, from8};

const RIFF: &[u8] = b"RIFF\0\0\0\0WEBP";

/// Detect an animation before trying to decode its frame data.
pub fn has_animation_flag(data: &[u8]) -> bool {
    data.starts_with(b"RIFF")
        && data.get(8..16) == Some(b"WEBPVP8X")
        && data.get(20).is_some_and(|flags| flags & 2 != 0)
}

#[derive(Debug)]
pub struct Frame<'a> {
    raw: &'a [u8],
    pub dimensions: (u32, u32),
    pub lossless: bool,
    alpha: bool,
}

impl Frame<'_> {
    /// The ANMF delay in milliseconds.
    pub fn duration(&self) -> u32 {
        le24(&self.raw[20..23])
    }

    fn image(&self) -> &[u8] {
        &self.raw[24..]
    }

    fn standalone(&self) -> Result<Vec<u8>, Error> {
        let mut bytes = RIFF.to_vec();
        if self.alpha && !self.lossless {
            let mut canvas = [0; 10];
            canvas[0] = 16;
            canvas[4..7].copy_from_slice(&(self.dimensions.0 - 1).to_le_bytes()[..3]);
            canvas[7..10].copy_from_slice(&(self.dimensions.1 - 1).to_le_bytes()[..3]);
            write_chunk(&mut bytes, b"VP8X", &canvas)?;
        }
        bytes.extend_from_slice(self.image());
        finish_riff(&mut bytes)?;
        Ok(bytes)
    }

    pub fn decode(&self) -> Result<Vec<u8>, Error> {
        Webp::parse(&self.standalone()?)?.decode()
    }

    pub fn coding_equal(&self, other: &Self) -> bool {
        self.lossless == other.lossless && self.alpha == other.alpha
    }

    pub fn image_equal(&self, other: &Self) -> bool {
        self.image() == other.image()
    }
}

#[derive(Debug)]
pub struct AnimatedWebp<'a> {
    chunks: Vec<(&'a [u8], &'a [u8])>,
    pub dimensions: (u32, u32),
    pub frames: Vec<Frame<'a>>,
    pub icc: Option<&'a [u8]>,
}

fn parse_frame<'a>(
    raw: &'a [u8],
    payload: &'a [u8],
    canvas: (u32, u32),
) -> Result<Frame<'a>, Error> {
    let (header, mut rest) = payload.split_first_chunk::<16>().ok_or(INVALID)?;
    let x = le24(&header[..3]) * 2;
    let y = le24(&header[3..6]) * 2;
    let width = 1 + le24(&header[6..9]);
    let height = 1 + le24(&header[9..12]);
    if header[15] & !3 != 0 || x + width > canvas.0 || y + height > canvas.1 {
        return Err(INVALID);
    }
    let mut alpha = false;
    let mut coding = None;
    while !rest.is_empty() {
        let (chunk, body) = next_chunk(&mut rest)?;
        match &chunk[..4] {
            b"ALPH" => {
                if alpha || coding.is_some() || body.len() < 2 {
                    return Err(INVALID);
                }
                alpha = true;
            }
            kind @ (b"VP8 " | b"VP8L") => {
                let lossless = kind == b"VP8L";
                if coding.is_some() || (lossless && alpha) {
                    return Err(INVALID);
                }
                let (size, intrinsic_alpha) = image_header(kind, body)?;
                if size != (width, height) {
                    return Err(INVALID);
                }
                alpha |= intrinsic_alpha;
                coding = Some(lossless);
            }
            _ => return Err(Error::Auxiliary("unknown WebP frame chunk")),
        }
    }
    Ok(Frame {
        raw,
        dimensions: (width, height),
        lossless: coding.ok_or(INVALID)?,
        alpha,
    })
}

impl<'a> AnimatedWebp<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, Error> {
        let (header, mut rest) = data.split_first_chunk::<12>().ok_or(INVALID)?;
        if &header[..4] != b"RIFF" || &header[8..] != b"WEBP" {
            return Err(INVALID);
        }
        let declared = le32(&header[4..8])? as usize;
        if declared != data.len() - 8 {
            return Err(if declared < data.len() - 8 {
                Error::Auxiliary("data after the WebP payload")
            } else {
                INVALID
            });
        }
        let (extended, canvas) = next_chunk(&mut rest)?;
        if !known_chunk(&extended[..4]) {
            return Err(Error::Auxiliary("unknown WebP chunk"));
        }
        if &extended[..4] != b"VP8X"
            || canvas.len() != 10
            || canvas[0] & 2 == 0
            || canvas[0] & 0xc1 != 0
            || canvas[1..4] != [0; 3]
        {
            return Err(INVALID);
        }
        let dimensions = (1 + le24(&canvas[4..7]), 1 + le24(&canvas[7..10]));
        if dimensions.0.checked_mul(dimensions.1).is_none() {
            return Err(INVALID);
        }
        let mut chunks = vec![(extended, canvas)];
        let mut frames = Vec::new();
        let mut icc = None;
        let mut animation = false;
        let mut flags = 2;
        let mut metadata = false;
        while !rest.is_empty() {
            let (raw, body) = next_chunk(&mut rest)?;
            match &raw[..4] {
                b"ICCP" => {
                    if icc.is_some() || animation {
                        return Err(INVALID);
                    }
                    icc = Some(body);
                    flags |= 32;
                }
                b"ANIM" => {
                    if animation || body.len() != 6 {
                        return Err(INVALID);
                    }
                    animation = true;
                }
                b"ANMF" => {
                    if !animation || metadata {
                        return Err(INVALID);
                    }
                    let frame = parse_frame(raw, body, dimensions)?;
                    if frame.alpha {
                        flags |= 16;
                    }
                    frames.push(frame);
                }
                b"EXIF" | b"XMP " => {
                    let bit = if &raw[..4] == b"EXIF" { 8 } else { 4 };
                    if frames.is_empty() || flags & bit != 0 {
                        return Err(INVALID);
                    }
                    flags |= bit;
                    metadata = true;
                }
                b"VP8X" | b"ALPH" | b"VP8 " | b"VP8L" => return Err(INVALID),
                _ => return Err(Error::Auxiliary("unknown WebP chunk")),
            }
            chunks.push((raw, body));
        }
        if frames.is_empty() || flags & !16 != canvas[0] & !16 || flags & 16 > canvas[0] & 16 {
            return Err(INVALID);
        }
        Ok(Self {
            chunks,
            dimensions,
            frames,
            icc,
        })
    }

    fn stripped_exif(&self, rewrite: Option<ExifRewrite>) -> Option<Vec<u8>> {
        let rewrite = rewrite?;
        let (_, body) = self.chunks.iter().find(|(raw, _)| &raw[..4] == b"EXIF")?;
        rewrite(body)
    }

    /// Validate every source bitstream before starting the search.
    pub fn check_images(&self, cancelled: impl Fn() -> bool) -> Result<(), Error> {
        for frame in &self.frames {
            if cancelled() {
                return Err(Error::Cancelled);
            }
            frame.decode()?;
        }
        Ok(())
    }

    /// Recompress VP8L frames when quality is absent, or VP8 frames at the given quality.
    pub fn optimize(
        &self,
        quality: Option<u8>,
        rewrite: Option<ExifRewrite>,
        cancelled: impl Fn() -> bool,
    ) -> Result<Vec<u8>, Error> {
        let exif = self.stripped_exif(rewrite);
        let mut result = RIFF.to_vec();
        let mut frames = self.frames.iter();
        for &(chunk, body) in &self.chunks {
            if &chunk[..4] != b"ANMF" {
                retained_chunk(&mut result, chunk, rewrite.is_some(), exif.as_deref())?;
                continue;
            }
            if cancelled() {
                return Err(Error::Cancelled);
            }
            let frame = frames.next().ok_or(INVALID)?;
            if frame.lossless == quality.is_none() {
                let standalone = frame.standalone()?;
                let source = Webp::parse(&standalone)?;
                let bytes = source.encode(&source.decode()?, quality.unwrap_or(100), None)?;
                let candidate = Webp::parse(&bytes)?;
                let size = candidate.image_chunks().map(<[u8]>::len).sum::<usize>();
                if size < frame.image().len() && candidate.has_alpha() == frame.alpha {
                    let mut payload = body[..16].to_vec();
                    for image in candidate.image_chunks() {
                        payload.extend_from_slice(image);
                    }
                    write_chunk(&mut result, b"ANMF", &payload)?;
                    continue;
                }
            }
            result.extend_from_slice(chunk);
        }
        finish_riff(&mut result)?;
        Ok(result)
    }

    pub fn retained_chunks_equal(&self, other: &Self, rewrite: Option<ExifRewrite>) -> bool {
        let exif = self.stripped_exif(rewrite);
        let mut expected = Vec::new();
        let mut actual = other.chunks.iter();
        for &(raw, body) in &self.chunks {
            if &raw[..4] == b"ANMF" {
                if !actual
                    .next()
                    .is_some_and(|(raw, other)| &raw[..4] == b"ANMF" && body[..16] == other[..16])
                {
                    return false;
                }
            } else {
                expected.clear();
                if retained_chunk(&mut expected, raw, rewrite.is_some(), exif.as_deref()).is_err() {
                    return false;
                }
                if !expected.is_empty() && !actual.next().is_some_and(|(raw, _)| *raw == expected) {
                    return false;
                }
            }
        }
        actual.next().is_none()
    }
}

/// Write individual full-frame WebP images into an animation. This preserves
/// delays when the animation encoder would merge frames or emit a still image.
pub fn encode_webp_frames(
    width: u32,
    height: u32,
    plays: u16,
    lossless: bool,
    quality: u8,
    frames: impl Iterator<Item = Result<Canvas, Error>>,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<u8>, Error> {
    let (Some(w), Some(h)) = (width.checked_sub(1), height.checked_sub(1)) else {
        return Err(INVALID);
    };
    let mut out = RIFF.to_vec();
    let mut header = vec![2, 0, 0, 0];
    header.extend(&w.to_le_bytes()[..3]);
    header.extend(&h.to_le_bytes()[..3]);
    write_chunk(&mut out, b"VP8X", &header)?;
    let anim = [[0; 4].as_slice(), &plays.to_le_bytes()].concat();
    write_chunk(&mut out, b"ANIM", &anim)?;
    for frame in frames {
        if cancelled() {
            return Err(Error::Cancelled);
        }
        let Canvas { rgba, duration } = frame?;
        if duration > 0xff_ffff {
            return Err(Error::Unsupported("frame longer than WebP allows"));
        }
        if rgba.len() as u64 != u64::from(width) * u64::from(height) * 4 {
            return Err(INVALID);
        }
        let opaque = rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255);
        let image = Samples {
            width,
            height,
            channels: if opaque { 3 } else { 4 },
            alpha: !opaque,
            data: rgba
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| p[..if opaque { 3 } else { 4 }].iter().copied().map(from8))
                .collect(),
        };
        let encoded = super::encode_pixels(&image, lossless, quality, true)?;
        let still = Webp::parse(&encoded)?;
        if still.has_alpha() {
            out[20] |= 16;
        }
        let mut payload = vec![0; 6];
        for value in [w, h, duration] {
            payload.extend(&value.to_le_bytes()[..3]);
        }
        payload.push(2); // Replace the canvas and retain it after display.
        for chunk in still.image_chunks() {
            payload.extend_from_slice(chunk);
        }
        write_chunk(&mut out, b"ANMF", &payload)?;
    }
    finish_riff(&mut out)?;
    AnimatedWebp::parse(&out)?;
    Ok(out)
}

pub fn with_animation_metadata(webp: Vec<u8>, metadata: &Metadata) -> Result<Vec<u8>, Error> {
    let animation = AnimatedWebp::parse(&webp)?;
    if metadata == &Metadata::default() {
        return Ok(webp);
    }
    let mut chunks = animation.chunks.iter();
    let (_, header) = chunks.next().ok_or(INVALID)?;
    let mut header = header.to_vec();
    let mut out = RIFF.to_vec();
    for (flag, field) in [(32, &metadata.icc), (8, &metadata.exif), (4, &metadata.xmp)] {
        if header[0] & flag != 0 {
            return Err(INVALID);
        }
        if field.is_some() {
            header[0] |= flag;
        }
    }
    write_chunk(&mut out, b"VP8X", &header)?;
    if let Some(icc) = &metadata.icc {
        write_chunk(&mut out, b"ICCP", icc)?;
    }
    for (raw, _) in chunks {
        out.extend_from_slice(raw);
    }
    if let Some(exif) = &metadata.exif {
        write_chunk(&mut out, b"EXIF", exif)?;
    }
    if let Some(xmp) = &metadata.xmp {
        write_chunk(&mut out, b"XMP ", xmp)?;
    }
    finish_riff(&mut out)?;
    Ok(out)
}
