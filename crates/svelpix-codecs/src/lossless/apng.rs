//! Recompress APNG image streams without changing their frame controls.

use super::{
    Chunk, Error, ExifRewrite, Png, SIGNATURE, chunk_bytes, comment_chunk, comment_text, next_chunk,
};
use std::{borrow::Cow, ops::Range};

#[path = "apng/conversion.rs"]
mod conversion;
pub use conversion::{ApngCanvas, ApngFrames, encode};

const INVALID: Error = Error::Invalid("APNG");

#[derive(Debug)]
struct Image {
    size: (u32, u32),
    chunks: Range<usize>,
    control: Option<usize>,
}

#[derive(Debug)]
pub struct Apng<'a> {
    pub(super) chunks: Vec<Chunk<'a>>,
    images: Vec<Image>,
    palette: Option<Chunk<'a>>,
    transparency: Option<Chunk<'a>>,
    pub dimensions: (u32, u32),
    pub frames: u32,
    pub plays: u32,
}

fn body<'a>(chunk: Chunk<'a>) -> &'a [u8] {
    &chunk.raw[8..chunk.raw.len() - 4]
}

fn be32(bytes: &[u8]) -> Result<u32, Error> {
    Ok(u32::from_be_bytes(bytes.try_into().map_err(|_| INVALID)?))
}

fn sequence(next: &mut u64, bytes: &[u8]) -> Result<(), Error> {
    if u64::from(be32(bytes)?) != *next {
        return Err(INVALID);
    }
    *next += 1;
    Ok(())
}

impl<'a> Apng<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, Error> {
        let mut rest = data.strip_prefix(SIGNATURE).ok_or(INVALID)?;
        let header = next_chunk(&mut rest)?;
        let ihdr = body(header);
        if header.kind != *b"IHDR" || ihdr.len() != 13 {
            return Err(INVALID);
        }
        let dimensions = (be32(&ihdr[..4])?, be32(&ihdr[4..8])?);
        if [dimensions.0, dimensions.1]
            .iter()
            .any(|&v| v == 0 || v > i32::MAX as u32)
        {
            return Err(INVALID);
        }
        let mut chunks = vec![header];
        let mut images: Vec<Image> = Vec::new();
        let mut animation = None;
        let mut controls = 0u32;
        let mut next = 0;
        let mut pending = None;
        let mut in_frame = false;
        let mut palette = None;
        let mut transparency = None;
        loop {
            let chunk = next_chunk(&mut rest)?;
            let payload = body(chunk);
            let index = chunks.len();
            match &chunk.kind {
                b"IHDR" => return Err(INVALID),
                b"acTL" => {
                    if animation.is_some() || !images.is_empty() || payload.len() != 8 {
                        return Err(INVALID);
                    }
                    animation = Some((be32(&payload[..4])?, be32(&payload[4..])?));
                }
                b"PLTE" | b"tRNS" => {
                    if !images.is_empty() || (chunk.kind == *b"PLTE" && transparency.is_some()) {
                        return Err(INVALID);
                    }
                    let seen = if chunk.kind == *b"PLTE" {
                        &mut palette
                    } else {
                        &mut transparency
                    };
                    if seen.replace(chunk).is_some() {
                        return Err(INVALID);
                    }
                }
                b"fcTL" => {
                    if pending.is_some() || payload.len() != 26 {
                        return Err(INVALID);
                    }
                    sequence(&mut next, &payload[..4])?;
                    let size = (be32(&payload[4..8])?, be32(&payload[8..12])?);
                    let x = be32(&payload[12..16])?;
                    let y = be32(&payload[16..20])?;
                    if size.0 == 0
                        || size.1 == 0
                        || x.checked_add(size.0).is_none_or(|end| end > dimensions.0)
                        || y.checked_add(size.1).is_none_or(|end| end > dimensions.1)
                        || (images.is_empty() && (size != dimensions || x != 0 || y != 0))
                        || payload[24] > 2
                        || payload[25] > 1
                    {
                        return Err(INVALID);
                    }
                    controls = controls.checked_add(1).ok_or(INVALID)?;
                    pending = Some((size, index));
                    in_frame = false;
                }
                b"IDAT" => {
                    if animation.is_none() {
                        return Err(INVALID);
                    }
                    if images.is_empty() {
                        let control = pending.take().map(|(_, index)| index);
                        images.push(Image {
                            size: dimensions,
                            control,
                            chunks: index..index + 1,
                        });
                    } else if images.len() == 1 && images[0].chunks.end == index {
                        images[0].chunks.end += 1;
                    } else {
                        return Err(INVALID);
                    }
                }
                b"fdAT" => {
                    if images.is_empty() || payload.len() < 4 {
                        return Err(INVALID);
                    }
                    sequence(&mut next, &payload[..4])?;
                    if let Some((size, control)) = pending.take() {
                        images.push(Image {
                            size,
                            control: Some(control),
                            chunks: index..index + 1,
                        });
                        in_frame = true;
                    } else if in_frame {
                        let frame = images.last_mut().ok_or(INVALID)?;
                        if frame.chunks.end != index {
                            return Err(Error::Layout("split APNG frame data"));
                        }
                        frame.chunks.end += 1;
                    } else {
                        return Err(INVALID);
                    }
                }
                b"IEND" => {
                    if !payload.is_empty()
                        || !rest.is_empty()
                        || pending.is_some()
                        || images.is_empty()
                    {
                        return Err(INVALID);
                    }
                    chunks.push(chunk);
                    break;
                }
                _ => {}
            }
            chunks.push(chunk);
        }
        let (frames, plays) = animation.ok_or(INVALID)?;
        if frames == 0 || frames != controls {
            return Err(INVALID);
        }
        Ok(Self {
            chunks,
            images,
            palette,
            transparency,
            dimensions,
            frames,
            plays,
        })
    }

    /// Whether the file carries a Content Credential.
    pub fn has_credentials(&self) -> bool {
        self.chunks.iter().any(|chunk| chunk.kind == super::CABX)
    }

    pub fn comments(&self) -> Vec<String> {
        self.chunks
            .iter()
            .copied()
            .filter_map(comment_text)
            .collect()
    }

    pub fn has_removable_metadata(&self, rewrite: ExifRewrite, prefix: &str) -> bool {
        self.chunks
            .iter()
            .any(|chunk| chunk.has_removable_metadata(rewrite, prefix))
    }

    pub fn without_comments(&self, prefix: &str) -> Vec<u8> {
        super::without_comments(self.chunks.iter().copied(), prefix)
    }

    pub fn last_comment(&self) -> Option<String> {
        let [.., last, _] = self.chunks.as_slice() else {
            return None;
        };
        comment_text(*last)
    }

    fn stream(&self, image: &Image) -> Vec<u8> {
        self.chunks[image.chunks.clone()]
            .iter()
            .flat_map(|&chunk| &body(chunk)[if chunk.kind == *b"fdAT" { 4 } else { 0 }..])
            .copied()
            .collect()
    }

    fn standalone(&self, image: &Image, stream: &[u8]) -> Result<Vec<u8>, Error> {
        let mut header = body(self.chunks[0]).to_vec();
        header[..4].copy_from_slice(&image.size.0.to_be_bytes());
        header[4..8].copy_from_slice(&image.size.1.to_be_bytes());
        let mut png = SIGNATURE.to_vec();
        png.extend(chunk_bytes(b"IHDR", &header)?);
        for chunk in [self.palette, self.transparency].into_iter().flatten() {
            png.extend_from_slice(chunk.raw);
        }
        png.extend(chunk_bytes(b"IDAT", stream)?);
        png.extend(chunk_bytes(b"IEND", &[])?);
        Ok(png)
    }

    /// The full-canvas default image, whether or not it participates in playback.
    pub fn default_png(&self) -> Result<Vec<u8>, Error> {
        let image = &self.images[0];
        self.standalone(image, &self.stream(image))
    }

    fn checked_png(&self, image: &Image, budget: u64) -> Result<Vec<u8>, Error> {
        let coding = body(self.chunks[0]);
        let (w, h) = (u64::from(image.size.0), u64::from(image.size.1));
        let color = png::ColorType::from_u8(coding[9]).ok_or(INVALID)?;
        let depth = png::BitDepth::from_u8(coding[8]).ok_or(INVALID)? as u64;
        let bits_per_pixel = depth * color.samples() as u64;
        let passes: &[(u64, u64, u64, u64)] = if coding[12] == 1 {
            &[
                (0, 0, 8, 8),
                (4, 0, 8, 8),
                (0, 4, 4, 8),
                (2, 0, 4, 4),
                (0, 2, 2, 4),
                (1, 0, 2, 2),
                (0, 1, 1, 2),
            ]
        } else {
            &[(0, 0, 1, 1)]
        };
        let expected = passes.iter().fold(0u64, |total, &(x, y, dx, dy)| {
            let columns = w.saturating_sub(x).div_ceil(dx);
            let rows = h.saturating_sub(y).div_ceil(dy);
            if columns == 0 {
                total
            } else {
                total.saturating_add(
                    ((columns * bits_per_pixel).div_ceil(8) + 1).saturating_mul(rows),
                )
            }
        });
        if expected > budget {
            return Err(Error::Resource("APNG scanline data"));
        }
        let stream = self.stream(image);
        check_stream(&stream, expected)?;
        self.standalone(image, &stream)
    }

    fn samples(&self, image: &Image, budget: u64) -> Result<Vec<u8>, Error> {
        let coding = body(self.chunks[0]);
        let color = png::ColorType::from_u8(coding[9]).ok_or(INVALID)?;
        let bits = u64::from(image.size.0) * u64::from(coding[8]) * color.samples() as u64;
        let png = self.checked_png(image, budget)?;
        let (info, mut samples) =
            Png::parse(&png)?.decode_with(budget, png::Transformations::IDENTITY)?;
        if !bits.is_multiple_of(8) {
            for row in samples.chunks_exact_mut(info.line_size) {
                row[info.line_size - 1] &= 0xff << (8 - bits % 8);
            }
        }
        Ok(samples)
    }

    pub fn optimize(
        &self,
        budget: u64,
        rewrite: Option<ExifRewrite>,
        level: u8,
        comment: Option<&str>,
        cancelled: impl Fn() -> bool,
    ) -> Result<Vec<u8>, Error> {
        for image in &self.images {
            check_cancel(&cancelled)?;
            self.samples(image, budget)?;
        }
        let stamp = comment.map(comment_chunk).transpose()?;
        let mut output = SIGNATURE.to_vec();
        let mut next = 0u32;
        let mut images = self.images.iter().peekable();
        let mut indices = 0..self.chunks.len();
        while let Some(index) = indices.next() {
            let chunk = self.chunks[index];
            if let Some(image) = images.next_if(|image| image.chunks.start == index) {
                check_cancel(&cancelled)?;
                let stream = self.stream(image);
                let standalone = self.standalone(image, &stream)?;
                let encoded = Png::parse(&standalone)?.optimize_with_level(None, level, None)?;
                let mut packed = Vec::new();
                for idat in Png::parse(&encoded)?
                    .chunks()
                    .filter(|c| c.kind == *b"IDAT")
                {
                    packed.extend_from_slice(body(idat));
                }
                let packed = if packed.len() < stream.len() {
                    &packed
                } else {
                    &stream
                };
                if chunk.kind == *b"IDAT" {
                    output.extend(chunk_bytes(b"IDAT", packed)?);
                } else {
                    let payload = [next.to_be_bytes().as_slice(), packed].concat();
                    output.extend(chunk_bytes(b"fdAT", &payload)?);
                    next = next.checked_add(1).ok_or(INVALID)?;
                }
                indices.start = image.chunks.end;
            } else if chunk.kind == *b"fcTL" {
                let payload = [next.to_be_bytes().as_slice(), &body(chunk)[4..]].concat();
                output.extend(chunk_bytes(b"fcTL", &payload)?);
                next = next.checked_add(1).ok_or(INVALID)?;
            } else {
                if chunk.kind == *b"IEND"
                    && let Some(stamp) = &stamp
                {
                    output.extend_from_slice(stamp);
                }
                if let Some(raw) = chunk.retained(rewrite) {
                    output.extend_from_slice(&raw);
                }
            }
        }
        Ok(output)
    }

    fn retained(&self, rewrite: Option<ExifRewrite>) -> Vec<([u8; 4], Cow<'a, [u8]>)> {
        let mut images = self.images.iter().peekable();
        self.chunks
            .iter()
            .enumerate()
            .filter_map(|(i, &chunk)| {
                let value = match &chunk.kind {
                    b"IDAT" | b"fdAT" => {
                        images.next_if(|image| image.chunks.start == i)?;
                        Cow::Borrowed(&[][..])
                    }
                    b"fcTL" => Cow::Borrowed(&body(chunk)[4..]),
                    _ => chunk.retained(rewrite)?,
                };
                Some((chunk.kind, value))
            })
            .collect()
    }

    pub fn retained_chunks_equal(
        &self,
        other: &Self,
        rewrite: Option<ExifRewrite>,
        comment: Option<&str>,
    ) -> bool {
        let mut expected = self.retained(rewrite);
        if let Some(comment) = comment {
            let Ok(stamp) = comment_chunk(comment) else {
                return false;
            };
            let Ok(kind) = stamp[4..8].try_into() else {
                return false;
            };
            expected.insert(expected.len() - 1, (kind, Cow::Owned(stamp)));
        }
        expected == other.retained(None)
    }

    pub fn samples_equal(
        &self,
        other: &Self,
        budget: u64,
        cancelled: impl Fn() -> bool,
    ) -> Result<bool, Error> {
        if self.images.len() != other.images.len() {
            return Ok(false);
        }
        for (a, b) in self.images.iter().zip(&other.images) {
            check_cancel(&cancelled)?;
            if a.size != b.size || self.samples(a, budget)? != other.samples(b, budget)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

fn check_cancel(cancelled: impl FnOnce() -> bool) -> Result<(), Error> {
    if cancelled() {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

/// Check the complete zlib stream, including its checksum and exact scanline length.
fn check_stream(stream: &[u8], expected: u64) -> Result<(), Error> {
    use flate2::{Decompress, FlushDecompress, Status};
    let mut decoder = Decompress::new(true);
    let mut buffer = [0; 8192];
    let error = || Error::Decode("invalid APNG image data".into());
    loop {
        let (input, output) = (decoder.total_in(), decoder.total_out());
        let status = decoder
            .decompress(
                &stream[input as usize..],
                &mut buffer,
                FlushDecompress::None,
            )
            .map_err(|_| error())?;
        if status == Status::StreamEnd
            && decoder.total_in() == stream.len() as u64
            && decoder.total_out() == expected
        {
            return Ok(());
        }
        if status == Status::StreamEnd
            || decoder.total_out() > expected
            || (decoder.total_in(), decoder.total_out()) == (input, output)
        {
            return Err(error());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lossless::Metadata;
    use crate::lossless::animation::Canvas;
    use crate::resize::{from8, to8};

    fn rgba_stream(width: u32, rgba: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, width, 1);
        encoder.set_color(png::ColorType::Rgba);
        let mut writer = encoder.write_header().expect("header");
        writer.write_image_data(rgba).expect("pixels");
        writer.finish().expect("finish");
        Png::parse(&out)
            .expect("PNG")
            .chunks()
            .filter(|c| c.kind == *b"IDAT")
            .flat_map(body)
            .copied()
            .collect()
    }

    fn composite_fixture(first_dispose: u8, dispose: u8, blend: u8) -> Vec<u8> {
        let mut png = SIGNATURE.to_vec();
        png.extend(chunk_bytes(b"IHDR", &[0, 0, 0, 2, 0, 0, 0, 1, 8, 6, 0, 0, 0]).expect("IHDR"));
        png.extend(chunk_bytes(b"acTL", &[0, 0, 0, 3, 0, 0, 0, 0]).expect("acTL"));
        let red = [200, 0, 0, 128];
        let green = [0, 200, 0, 255];
        for (sequence, x, dispose, blend, pixels) in [
            (0u32, 0, first_dispose, 0, [red, green].concat()),
            (1, 0, dispose, blend, vec![0, 0, 200, 128]),
            (3, 1, 0, 0, vec![0, 0, 0, 0]),
        ] {
            let width = (pixels.len() / 4) as u32;
            let mut ctl = Vec::new();
            for value in [sequence, width, 1, x, 0] {
                ctl.extend(value.to_be_bytes());
            }
            ctl.extend([0, 1, 0, 30, dispose, blend]);
            png.extend(chunk_bytes(b"fcTL", &ctl).expect("fcTL"));
            let stream = rgba_stream(width, &pixels);
            if sequence == 0 {
                png.extend(chunk_bytes(b"IDAT", &stream).expect("IDAT"));
            } else {
                let payload = [(sequence + 1).to_be_bytes().as_slice(), &stream].concat();
                png.extend(chunk_bytes(b"fdAT", &payload).expect("fdAT"));
            }
        }
        png.extend(chunk_bytes(b"IEND", &[]).expect("IEND"));
        png
    }

    #[test]
    fn apng_composites_every_disposal_and_blend() {
        for first_dispose in [0, 2] {
            for dispose in 0..=2 {
                for blend in 0..=1 {
                    let bytes = composite_fixture(first_dispose, dispose, blend);
                    let png = Apng::parse(&bytes).expect("APNG");
                    let mut frames = png.canvases(1 << 20).expect("canvases");
                    let red = [200, 0, 0, 128];
                    let green = [0, 200, 0, 255];
                    let clear = [0; 4];
                    let first = frames.next().expect("first").expect("canvas");
                    assert_eq!(
                        first.rgba,
                        [red, green]
                            .concat()
                            .into_iter()
                            .map(from8)
                            .collect::<Vec<_>>()
                    );

                    let left = if blend == 1 && first_dispose == 0 {
                        [66, 0, 134, 192]
                    } else {
                        [0, 0, 200, 128]
                    };
                    let right = if first_dispose == 0 { green } else { clear };
                    let second = frames.next().expect("second").expect("canvas");
                    assert_eq!(
                        second.rgba,
                        [left, right]
                            .concat()
                            .into_iter()
                            .map(from8)
                            .collect::<Vec<_>>()
                    );

                    let left = match dispose {
                        0 => left,
                        2 if first_dispose == 0 => red,
                        _ => clear,
                    };
                    let third = frames.next().expect("third").expect("canvas");
                    assert_eq!(
                        third.rgba,
                        [left, clear]
                            .concat()
                            .into_iter()
                            .map(from8)
                            .collect::<Vec<_>>()
                    );
                    assert!(frames.next().is_none());
                }
            }
        }
    }

    #[test]
    fn apng_writer_keeps_short_delays_and_uses_changed_rectangles() {
        let red = [200, 0, 0, 255];
        let clear = [0; 4];
        let rgba = [red, clear, red, clear].concat();
        let changed = [red, clear, clear, clear].concat();
        let frames = || {
            Ok([
                (rgba.clone(), 10),
                (rgba.clone(), 10),
                (changed.clone(), 30),
                (changed.clone(), 40),
            ]
            .into_iter()
            .map(|(rgba, duration)| Ok(Canvas { rgba, duration })))
        };
        let bytes = encode(
            (2, 2),
            0,
            1,
            1 << 20,
            &Metadata::default(),
            None,
            frames,
            || false,
        )
        .expect("encode");
        let parsed = Apng::parse(&bytes).expect("APNG");
        assert_eq!(parsed.frames, 3);
        assert_eq!(body(parsed.chunks[0])[9], 3);
        assert!(parsed.transparency.is_some());
        assert_eq!(parsed.images[2].size, (1, 1));
        let displayed = parsed
            .canvases(1 << 20)
            .expect("canvases")
            .map(|f| f.expect("canvas"))
            .map(|f| {
                (
                    f.rgba.into_iter().map(to8).collect::<Vec<_>>(),
                    u32::from(f.delay_num) * 1000 / u32::from(f.delay_den),
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(displayed, [(rgba.clone(), 10), (rgba, 10), (changed, 70)]);
        let invalid = || {
            Ok([Ok(Canvas {
                rgba: red.repeat(4),
                duration: 65_537,
            })]
            .into_iter())
        };
        assert!(matches!(
            encode(
                (2, 2),
                0,
                1,
                1 << 20,
                &Metadata::default(),
                None,
                invalid,
                || false
            ),
            Err(Error::Unsupported(_))
        ));
    }

    #[test]
    fn apng_writer_uses_rgb_or_rgba_above_the_palette_capacity() {
        for (alpha, color_type) in [(255, 2), (128, 6)] {
            let rgba: Vec<_> = (0..=256u16)
                .flat_map(|i| [i as u8, (i >> 8) as u8, 40, alpha])
                .collect();
            let frames = || {
                Ok([Ok(Canvas {
                    rgba: rgba.clone(),
                    duration: 30,
                })]
                .into_iter())
            };
            let bytes = encode(
                (257, 1),
                1,
                1,
                1 << 20,
                &Metadata::default(),
                None,
                frames,
                || false,
            )
            .expect("encode");
            let parsed = Apng::parse(&bytes).expect("APNG");
            assert_eq!(body(parsed.chunks[0])[9], color_type);
            let decoded = parsed
                .canvases(1 << 20)
                .expect("canvases")
                .next()
                .expect("frame")
                .expect("pixels");
            assert!(decoded.rgba.into_iter().map(to8).eq(rgba));
        }
    }
}
