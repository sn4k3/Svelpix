//! Decode displayed APNG canvases and encode exact 8-bit APNG copies.

use std::collections::BTreeMap;

use super::super::{Metadata, conversion_metadata, write_conversion_metadata};
use super::{
    Apng, Error, INVALID, Image, Png, SIGNATURE, be32, body, check_cancel, chunk_bytes,
    comment_chunk,
};
use crate::lossless::animation::{Canvas, same_shown, shown_duration};
use crate::resize::from8;

#[derive(Debug)]
pub struct ApngCanvas {
    /// Unassociated RGBA on the 16-bit scale, even for an 8-bit source.
    pub rgba: Vec<u16>,
    pub delay_num: u16,
    /// The denominator with APNG's special zero value normalized to 100.
    pub delay_den: u16,
}

#[derive(Debug)]
pub struct ApngFrames<'a, 'data> {
    png: &'a Apng<'data>,
    frames: std::slice::Iter<'a, Image>,
    canvas: Vec<u16>,
    budget: u64,
    sixteen: bool,
    first: bool,
}

impl<'data> Apng<'data> {
    pub fn has_hidden_default(&self) -> bool {
        self.images[0].control.is_none()
    }

    pub fn is_grayscale(&self) -> bool {
        matches!(body(self.chunks[0])[9], 0 | 4)
    }

    /// Presentation delays of the animation frames, excluding a hidden IDAT image.
    pub fn delays(&self) -> impl Iterator<Item = (u16, u16)> + '_ {
        self.images
            .iter()
            .filter_map(|frame| frame.control)
            .map(|index| frame_delay(body(self.chunks[index])))
    }

    pub fn conversion_metadata(&self, strip: bool, budget: u64) -> Result<Metadata, Error> {
        if self.chunks.iter().any(|c| {
            c.kind[0].is_ascii_uppercase()
                && !matches!(&c.kind, b"IHDR" | b"PLTE" | b"IDAT" | b"IEND")
        }) {
            return Err(Error::Auxiliary("unknown critical APNG chunk"));
        }
        conversion_metadata(self.chunks.iter().copied(), strip, budget)
    }

    pub fn canvases(&self, budget: u64) -> Result<ApngFrames<'_, 'data>, Error> {
        if self.has_hidden_default() {
            return Err(Error::Unsupported("APNG has a hidden default image"));
        }
        let (w, h) = self.dimensions;
        let pixels = u64::from(w) * u64::from(h);
        // Composite canvas, saved previous canvas, and the returned canvas.
        let reserve = pixels.saturating_mul(24);
        if reserve >= budget {
            return Err(Error::Resource("APNG animation canvases"));
        }
        let len = usize::try_from(pixels * 4).map_err(|_| Error::Resource("APNG canvas"))?;
        Ok(ApngFrames {
            png: self,
            frames: self.images.iter(),
            canvas: vec![0; len],
            budget: budget - reserve,
            sixteen: body(self.chunks[0])[8] == 16,
            first: true,
        })
    }
}

fn frame_delay(control: &[u8]) -> (u16, u16) {
    let num = u16::from_be_bytes([control[20], control[21]]);
    let den = u16::from_be_bytes([control[22], control[23]]);
    (num, if den == 0 { 100 } else { den })
}

/// Straight-alpha Porter-Duff over. Retain the full intermediate precision
/// until dividing by the resulting alpha and rounding to the sample grid.
fn over(dst: [u16; 4], src: [u16; 4], max: u64) -> [u16; 4] {
    let a = u64::from(src[3]) * max;
    let b = u64::from(dst[3]) * (max - u64::from(src[3]));
    let sum = a + b;
    if sum == 0 {
        return [0; 4];
    }
    let channel =
        |i: usize| ((u64::from(src[i]) * a + u64::from(dst[i]) * b + sum / 2) / sum) as u16;
    [
        channel(0),
        channel(1),
        channel(2),
        ((sum + max / 2) / max) as u16,
    ]
}

impl ApngFrames<'_, '_> {
    fn decode(&mut self, frame: &Image) -> Result<ApngCanvas, Error> {
        let control = body(self.png.chunks[frame.control.ok_or(INVALID)?]);
        let x = be32(&control[12..16])? as usize;
        let y = be32(&control[16..20])? as usize;
        let (delay_num, delay_den) = frame_delay(control);
        let dispose = if self.first && control[24] == 2 {
            1
        } else {
            control[24]
        };
        let saved = (dispose == 2).then(|| self.canvas.clone());

        let packed = self.png.chunks[frame.chunks.clone()]
            .iter()
            .map(|chunk| chunk.raw.len() as u64)
            .sum::<u64>();
        let budget = self
            .budget
            .checked_sub(packed.saturating_mul(2))
            .ok_or(Error::Resource("APNG compressed frame"))?;
        let (info, pixels) = {
            let png = self.png.checked_png(frame, budget)?;
            Png::parse(&png)?.decode(budget / 2)?
        };
        if !matches!(
            info.bit_depth,
            png::BitDepth::Eight | png::BitDepth::Sixteen
        ) || info.color_type == png::ColorType::Indexed
        {
            return Err(INVALID);
        }
        let channels = info.color_type.samples();
        let stride = channels * if self.sixteen { 2 } else { 1 };
        let (w, h) = (frame.size.0 as usize, frame.size.1 as usize);
        let width = self.png.dimensions.0 as usize;
        let max = if self.sixteen { u16::MAX } else { 255 };
        let canvas = self.canvas.as_chunks_mut::<4>().0;
        for (i, pixel) in pixels.chunks_exact(stride).enumerate() {
            let sample = |c: usize| {
                if self.sixteen {
                    u16::from_be_bytes([pixel[c * 2], pixel[c * 2 + 1]])
                } else {
                    u16::from(pixel[c])
                }
            };
            let rgb = if channels <= 2 {
                [sample(0); 3]
            } else {
                [sample(0), sample(1), sample(2)]
            };
            let alpha = if channels.is_multiple_of(2) {
                sample(channels - 1)
            } else {
                max
            };
            let src = [rgb[0], rgb[1], rgb[2], alpha];
            let dst = &mut canvas[(y + i / w) * width + x + i % w];
            *dst = if control[25] == 0 {
                src
            } else {
                over(*dst, src, u64::from(max))
            };
        }

        drop(pixels);
        let rgba = if self.sixteen {
            self.canvas.clone()
        } else {
            self.canvas.iter().map(|&v| from8(v as u8)).collect()
        };
        match (dispose, saved) {
            (1, _) => {
                for row in self.canvas.chunks_exact_mut(width * 4).skip(y).take(h) {
                    row[x * 4..(x + w) * 4].fill(0);
                }
            }
            (_, Some(saved)) => self.canvas = saved,
            _ => {}
        }
        self.first = false;
        Ok(ApngCanvas {
            rgba,
            delay_num,
            delay_den,
        })
    }
}

impl Iterator for ApngFrames<'_, '_> {
    type Item = Result<ApngCanvas, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        let frame = self.frames.next()?;
        let decoded = self.decode(frame);
        if decoded.is_err() {
            self.frames = [].iter();
        }
        Some(decoded)
    }
}

#[derive(Clone, Copy)]
struct Rect {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}

impl Rect {
    fn changed(width: usize, height: usize, before: Option<&[u8]>, after: &[u8]) -> Self {
        let Some(before) = before else {
            return Self {
                x: 0,
                y: 0,
                w: width,
                h: height,
            };
        };
        let (mut x, mut y, mut right, mut bottom) = (width, height, 0, 0);
        for (i, (a, b)) in before
            .as_chunks::<4>()
            .0
            .iter()
            .zip(after.as_chunks::<4>().0)
            .enumerate()
        {
            if !same_shown(a, b) {
                let (col, row) = (i % width, i / width);
                x = x.min(col);
                y = y.min(row);
                right = right.max(col + 1);
                bottom = bottom.max(row + 1);
            }
        }
        if right == 0 {
            Self {
                x: 0,
                y: 0,
                w: 1,
                h: 1,
            }
        } else {
            Self {
                x,
                y,
                w: right - x,
                h: bottom - y,
            }
        }
    }

    fn indices(self, width: usize) -> impl Iterator<Item = usize> {
        (self.y..self.y + self.h).flat_map(move |y| {
            let start = (y * width + self.x) * 4;
            (start..start + self.w * 4).step_by(4)
        })
    }
}

struct Coding {
    color: png::ColorType,
    palette: BTreeMap<[u8; 4], u8>,
    rgb: Vec<u8>,
    alpha: Vec<u8>,
}

impl Coding {
    fn scan(
        len: usize,
        frames: impl Iterator<Item = Result<Canvas, Error>>,
        cancelled: &impl Fn() -> bool,
    ) -> Result<Self, Error> {
        let mut palette = BTreeMap::new();
        let mut opaque = true;
        for frame in frames {
            check_cancel(cancelled)?;
            let frame = frame?;
            if frame.rgba.len() != len {
                return Err(INVALID);
            }
            for &pixel in frame.rgba.as_chunks::<4>().0 {
                opaque &= pixel[3] == 255;
                if palette.len() <= 256 {
                    let index = palette.len() as u8;
                    palette.entry(pixel).or_insert(index);
                }
            }
        }
        if palette.is_empty() {
            return Err(INVALID);
        }
        if palette.len() > 256 {
            return Ok(Self {
                color: if opaque {
                    png::ColorType::Rgb
                } else {
                    png::ColorType::Rgba
                },
                palette: BTreeMap::new(),
                rgb: Vec::new(),
                alpha: Vec::new(),
            });
        }
        let mut rgb = vec![0; palette.len() * 3];
        let mut alpha = vec![255; palette.len()];
        for (pixel, &index) in &palette {
            let i = usize::from(index);
            rgb[i * 3..i * 3 + 3].copy_from_slice(&pixel[..3]);
            alpha[i] = pixel[3];
        }
        alpha.truncate(alpha.iter().rposition(|&a| a != 255).map_or(0, |i| i + 1));
        Ok(Self {
            color: png::ColorType::Indexed,
            palette,
            rgb,
            alpha,
        })
    }

    fn transparent(&self) -> Option<[u8; 4]> {
        match self.color {
            png::ColorType::Indexed => self.palette.keys().find(|p| p[3] == 0).copied(),
            png::ColorType::Rgba => Some([0; 4]),
            _ => None,
        }
    }

    fn pack(
        &self,
        rect: Rect,
        pixels: impl Iterator<Item = [u8; 4]>,
        level: u8,
    ) -> Result<Vec<u8>, Error> {
        let mut data = Vec::with_capacity(rect.w * rect.h * self.color.samples());
        for pixel in pixels {
            match self.color {
                png::ColorType::Indexed => data.push(*self.palette.get(&pixel).ok_or(INVALID)?),
                png::ColorType::Rgb => data.extend_from_slice(&pixel[..3]),
                _ => data.extend_from_slice(&pixel),
            }
        }
        let encode_error = |e: png::EncodingError| Error::Encode(e.to_string());
        let mut standalone = Vec::new();
        let mut encoder = png::Encoder::new(&mut standalone, rect.w as u32, rect.h as u32);
        encoder.set_color(self.color);
        if !self.rgb.is_empty() {
            encoder.set_palette(self.rgb.as_slice());
        }
        if !self.alpha.is_empty() {
            encoder.set_trns(self.alpha.as_slice());
        }
        let mut writer = encoder.write_header().map_err(encode_error)?;
        writer.write_image_data(&data).map_err(encode_error)?;
        writer.finish().map_err(encode_error)?;
        let packed = Png::parse(&standalone)?.optimize_with_level(None, level, None)?;
        Ok(Png::parse(&packed)?
            .chunks()
            .filter(|chunk| chunk.kind == *b"IDAT")
            .flat_map(body)
            .copied()
            .collect())
    }
}

fn delay(ms: u32) -> Result<(u16, u16), Error> {
    for den in [1000u16, 100, 10, 1] {
        let unit = 1000 / u32::from(den);
        if ms.is_multiple_of(unit)
            && let Ok(num) = u16::try_from(ms / unit)
        {
            return Ok((num, den));
        }
    }
    // The usual denominators were insufficient. The reduced fraction
    // determines whether any other exact representation can fit.
    let (mut rem, mut divisor) = (ms, 1000);
    while divisor != 0 {
        (rem, divisor) = (divisor, rem % divisor);
    }
    let num = u16::try_from(ms / rem)
        .map_err(|_| Error::Unsupported("frame duration cannot be stored exactly in APNG"))?;
    Ok((num, (1000 / rem) as u16))
}

fn merged_duration(a: u32, b: u32) -> Option<u32> {
    let sum = a.checked_add(b)?;
    (u64::from(shown_duration(sum)) == u64::from(shown_duration(a)) + u64::from(shown_duration(b))
        && delay(sum).is_ok())
    .then_some(sum)
}

struct Writer {
    output: Vec<u8>,
    coding: Coding,
    width: usize,
    height: usize,
    count: u32,
    sequence: u32,
    level: u8,
}

impl Writer {
    fn frame(&mut self, before: Option<&[u8]>, frame: &Canvas) -> Result<(), Error> {
        let rect = Rect::changed(self.width, self.height, before, &frame.rgba);
        let read_pixel = |i: usize| {
            let p = &frame.rgba[i..i + 4];
            [p[0], p[1], p[2], p[3]]
        };
        let mut stream =
            self.coding
                .pack(rect, rect.indices(self.width).map(read_pixel), self.level)?;
        let mut blend = 0;
        if let (Some(before), Some(clear)) = (before, self.coding.transparent())
            && rect.indices(self.width).all(|i| {
                let a = &before[i..i + 4];
                let b = read_pixel(i);
                same_shown(a, &b) || b[3] == 255 || a[3] == 0
            })
        {
            let over = self.coding.pack(
                rect,
                rect.indices(self.width).map(|i| {
                    let pixel = read_pixel(i);
                    if same_shown(&before[i..i + 4], &pixel) {
                        clear
                    } else {
                        pixel
                    }
                }),
                self.level,
            )?;
            if over.len() < stream.len() {
                stream = over;
                blend = 1;
            }
        }
        let mut control = Vec::with_capacity(26);
        control.extend(self.sequence.to_be_bytes());
        for value in [rect.w, rect.h, rect.x, rect.y] {
            control.extend((value as u32).to_be_bytes());
        }
        let (num, den) = delay(frame.duration)?;
        control.extend(num.to_be_bytes());
        control.extend(den.to_be_bytes());
        control.extend([0, blend]);
        self.output.extend(chunk_bytes(b"fcTL", &control)?);
        self.sequence = self.sequence.checked_add(1).ok_or(INVALID)?;
        if self.count == 0 {
            self.output.extend(chunk_bytes(b"IDAT", &stream)?);
        } else {
            let payload = [self.sequence.to_be_bytes().as_slice(), &stream].concat();
            self.output.extend(chunk_bytes(b"fdAT", &payload)?);
            self.sequence = self.sequence.checked_add(1).ok_or(INVALID)?;
        }
        self.count += 1;
        Ok(())
    }
}

/// Write canvases replayed by `frames` with a single colour layout and
/// palette for the entire animation. Keep only the preceding and pending
/// canvases while encoding each changed rectangle.
#[allow(clippy::too_many_arguments)]
pub fn encode<I: Iterator<Item = Result<Canvas, Error>>>(
    (width, height): (u32, u32),
    plays: u32,
    level: u8,
    budget: u64,
    metadata: &Metadata,
    comment: Option<&str>,
    frames: impl Fn() -> Result<I, Error>,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<u8>, Error> {
    let pixels = u64::from(width) * u64::from(height);
    if pixels == 0 || pixels.saturating_mul(32) > budget {
        return Err(Error::Resource("APNG encoder canvases"));
    }
    let len = usize::try_from(pixels * 4).map_err(|_| Error::Resource("APNG canvas"))?;
    let coding = Coding::scan(len, frames()?, &cancelled)?;
    let mut output = SIGNATURE.to_vec();
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend(width.to_be_bytes());
    ihdr.extend(height.to_be_bytes());
    ihdr.extend([8, coding.color as u8, 0, 0, 0]);
    output.extend(chunk_bytes(b"IHDR", &ihdr)?);
    let actl = output.len();
    output.extend(chunk_bytes(b"acTL", &[0; 8])?);
    write_conversion_metadata(&mut output, metadata)?;
    if !coding.rgb.is_empty() {
        output.extend(chunk_bytes(b"PLTE", &coding.rgb)?);
    }
    if !coding.alpha.is_empty() {
        output.extend(chunk_bytes(b"tRNS", &coding.alpha)?);
    }
    let mut writer = Writer {
        output,
        coding,
        width: width as usize,
        height: height as usize,
        count: 0,
        sequence: 0,
        level,
    };
    let mut previous: Option<Vec<u8>> = None;
    let mut frames = frames()?;
    let mut pending = frames.next().transpose()?.ok_or(INVALID)?;
    for frame in frames {
        check_cancel(&cancelled)?;
        let frame = frame?;
        if frame.rgba.len() != len || pending.rgba.len() != len {
            return Err(INVALID);
        }
        if same_shown(&pending.rgba, &frame.rgba)
            && let Some(duration) = merged_duration(pending.duration, frame.duration)
        {
            pending.duration = duration;
        } else {
            writer.frame(previous.as_deref(), &pending)?;
            previous = Some(pending.rgba);
            pending = frame;
        }
    }
    check_cancel(&cancelled)?;
    if pending.rgba.len() != len {
        return Err(INVALID);
    }
    writer.frame(previous.as_deref(), &pending)?;
    let mut payload = [0; 8];
    payload[..4].copy_from_slice(&writer.count.to_be_bytes());
    payload[4..].copy_from_slice(&plays.to_be_bytes());
    writer.output[actl..actl + 20].copy_from_slice(&chunk_bytes(b"acTL", &payload)?);
    if let Some(comment) = comment {
        writer.output.extend(comment_chunk(comment)?);
    }
    writer.output.extend(chunk_bytes(b"IEND", &[])?);
    Ok(writer.output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn over_retains_16_bit_precision() {
        assert_eq!(
            over([40000, 0, 0, 32768], [0, 0, 40000, 32768], 65535),
            [13333, 0, 26667, 49152],
        );
    }
}
