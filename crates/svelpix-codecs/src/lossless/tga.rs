//! Checked TGA decoding, including legacy files without a signature.

use std::io::Read;

use image::codecs::tga::TgaDecoder;

use super::Error;
use super::simple::{self, Header};
use crate::Samples;

const SIGNATURE: &[u8] = b"TRUEVISION-XFILE.\0";
const INVALID: Error = Error::Invalid("TGA");

/// Run after every signature-based detector. Without a footer, require a
/// consistent header and a raster that accounts for every byte.
pub fn sniff(data: &[u8]) -> bool {
    has_footer(data) || Layout::parse(data).is_ok_and(|layout| layout.walk(|_, _| Ok(())).is_ok())
}

fn has_footer(data: &[u8]) -> bool {
    data.len() >= 18 + 26 && data.ends_with(SIGNATURE)
}

#[derive(Debug)]
struct Layout<'a> {
    header: Header,
    descriptor: u8,
    palette: &'a [u8],
    map_origin: usize,
    entry_bytes: usize,
    raster: &'a [u8],
    pixel_bytes: usize,
    rle: bool,
    indexed: bool,
    stored_channels: usize,
    packed_alpha: bool,
    extension_alpha: Option<u8>,
}

impl<'a> Layout<'a> {
    fn parse(data: &'a [u8]) -> Result<Self, Error> {
        let &[
            id,
            map,
            kind,
            m0,
            m1,
            n0,
            n1,
            entry,
            _,
            _,
            _,
            _,
            w0,
            w1,
            h0,
            h1,
            depth,
            desc,
        ] = data.first_chunk::<18>().ok_or(INVALID)?;
        let indexed = matches!(kind, 1 | 9);
        let gray = matches!(kind, 3 | 11);
        if !matches!(kind, 1..=3 | 9..=11) || desc & 0xc0 != 0 {
            return Err(INVALID);
        }
        let map_origin = usize::from(u16::from_le_bytes([m0, m1]));
        let entries = usize::from(u16::from_le_bytes([n0, n1]));
        let entry_bytes = usize::from(entry).div_ceil(8);
        match map {
            0 if !indexed && [m0, m1, n0, n1, entry] == [0; 5] => (),
            1 if matches!(entry, 15 | 16 | 24 | 32)
                && entries != 0
                && map_origin + entries <= 65_536 => {}
            _ => return Err(INVALID),
        }
        if indexed && !matches!(depth, 8 | 16) {
            return Err(INVALID);
        }
        let alpha = desc & 15;
        let (channels, stored_channels, bits, packed_alpha) =
            match (gray, if indexed { entry } else { depth }, alpha) {
                (true, 8, 0) => (1, 1, 8, false),
                (true, 16, 8) => (2, 2, 8, false),
                (false, 15 | 16, 0) => (3, 3, 5, false),
                (false, 16, 1) => (4, 3, 5, true),
                (false, 24, 0) => (3, 3, 8, false),
                (false, 32, 0) => (3, 4, 8, false),
                (false, 32, 8) => (4, 4, 8, false),
                _ => return Err(INVALID),
            };
        let header = Header {
            width: u32::from(u16::from_le_bytes([w0, w1])),
            height: u32::from(u16::from_le_bytes([h0, h1])),
            channels,
            depth: bits,
        };
        let map_start = 18 + usize::from(id);
        let raster_start = map_start + entries * entry_bytes;
        let (end, extension_alpha) = footer(data, raster_start)?;
        Ok(Self {
            header,
            descriptor: desc,
            palette: data.get(map_start..raster_start).ok_or(INVALID)?,
            map_origin,
            entry_bytes,
            raster: data.get(raster_start..end).ok_or(INVALID)?,
            pixel_bytes: usize::from(depth).div_ceil(8),
            rle: kind >= 9,
            indexed,
            stored_channels,
            packed_alpha,
            extension_alpha,
        })
    }

    fn walk(&self, mut packet: impl FnMut(&[u8], usize) -> Result<(), Error>) -> Result<(), Error> {
        let mut left = self.header.pixels();
        if left == 0 {
            return Err(INVALID);
        }
        if !self.rle {
            if (self.raster.len() as u64) < left * self.pixel_bytes as u64 {
                return Err(INVALID);
            }
            if self.raster.len() as u64 != left * self.pixel_bytes as u64 {
                return Err(Error::Auxiliary("data after TGA raster"));
            }
            return packet(self.raster, 1);
        }
        let mut rest = self.raster;
        while left > 0 {
            let (&op, tail) = rest.split_first().ok_or(INVALID)?;
            let count = usize::from(op & 127) + 1;
            left = left.checked_sub(count as u64).ok_or(INVALID)?;
            let repeat = op & 128 != 0;
            let stored = if repeat { 1 } else { count };
            let (pixels, tail) = tail
                .split_at_checked(stored * self.pixel_bytes)
                .ok_or(INVALID)?;
            packet(pixels, if repeat { count } else { 1 })?;
            rest = tail;
        }
        if !rest.is_empty() {
            return Err(Error::Auxiliary("data after TGA raster"));
        }
        Ok(())
    }

    fn pixel<'b>(&'b self, stored: &'b [u8]) -> Result<&'b [u8], Error> {
        if !self.indexed {
            return Ok(stored);
        }
        let index = match *stored {
            [lo] => usize::from(lo),
            [lo, hi] => usize::from(u16::from_le_bytes([lo, hi])),
            _ => return Err(INVALID),
        };
        let entry = index.checked_sub(self.map_origin).ok_or(INVALID)? * self.entry_bytes;
        self.palette
            .get(entry..entry + self.entry_bytes)
            .ok_or(INVALID)
    }
}

fn footer(data: &[u8], raster_start: usize) -> Result<(usize, Option<u8>), Error> {
    if !has_footer(data) {
        return Ok((data.len(), None));
    }
    let footer = data.len() - 26;
    let [a, b, c, d, e, f, g, h] = *data[footer..].first_chunk::<8>().ok_or(INVALID)?;
    if u32::from_le_bytes([e, f, g, h]) != 0 {
        return Err(Error::Auxiliary("TGA developer area"));
    }
    let extension = u32::from_le_bytes([a, b, c, d]) as usize;
    if extension == 0 {
        return Ok((footer, None));
    }
    let ext = data.get(extension..footer).ok_or(INVALID)?;
    if extension < raster_start || ext.len() < 495 || ext[..2] != 495u16.to_le_bytes() {
        return Err(INVALID);
    }
    if ext.len() != 495 || ext[482..494] != [0; 12] {
        return Err(Error::Auxiliary("TGA extension references auxiliary data"));
    }
    if ext[478..482] != [0; 4] {
        return Err(Error::Color("TGA extension declares a gamma"));
    }
    Ok((extension, Some(ext[494])))
}

#[derive(Debug)]
pub struct Source<'a> {
    layout: Layout<'a>,
    data: &'a [u8],
}

impl<'a> Source<'a> {
    pub fn parse(data: &'a [u8], max_pixels: u64) -> Result<Self, Error> {
        let layout = Layout::parse(data)?;
        layout.header.check(max_pixels)?;
        let declared = layout.descriptor & 15 != 0;
        match (layout.extension_alpha, declared) {
            (None, _) | (Some(0..=2), false) | (Some(3), true) => (),
            (Some(4), _) => return Err(Error::Unsupported("premultiplied TGA alpha")),
            _ => return Err(Error::Unsupported("ambiguous TGA alpha attributes")),
        }
        layout.walk(|stored, _| {
            if layout.indexed || (layout.stored_channels == 4 && !declared) {
                for pixel in stored.chunks_exact(layout.pixel_bytes) {
                    if let [_, _, _, a] = *layout.pixel(pixel)?
                        && !declared
                        && a != 255
                    {
                        return Err(Error::Unsupported("undeclared TGA alpha"));
                    }
                }
            }
            Ok(())
        })?;
        Ok(Self { layout, data })
    }

    pub fn header(&self) -> Header {
        self.layout.header
    }

    pub fn decode(&self, budget: u64) -> Result<Samples, Error> {
        let layout = &self.layout;
        let mut bytes = *self.data.first_chunk::<18>().ok_or(INVALID)?;
        // The upstream decoder handles either value as 5-bit RGB, but its
        // indexed path requires the entry bit count to cover the index width.
        if layout.indexed && bytes[16] == 16 && bytes[7] == 15 {
            bytes[7] = 16;
        }
        let decoder = TgaDecoder::new(bytes.as_slice().chain(&self.data[18..]))
            .map_err(simple::decode_error)?;
        let header = layout.header;
        let mut samples = simple::decode(
            decoder,
            Header {
                channels: layout.stored_channels,
                ..header
            },
            budget,
        )?;
        if layout.packed_alpha {
            // image decodes this layout as RGB. Restore the declared attribute
            // bit with exactly the same origin transform applied to the colors.
            let (width, height) = (header.width as usize, header.height as usize);
            let mut alpha = vec![0; width * height];
            let mut pos = 0;
            layout.walk(|stored, repeat| {
                for pixel in stored.chunks_exact(layout.pixel_bytes) {
                    let bit = layout.pixel(pixel)?[1] & 128;
                    for _ in 0..repeat {
                        let (mut x, mut y) = (pos % width, pos / width);
                        if layout.descriptor & 16 != 0 {
                            x = width - 1 - x;
                        }
                        if layout.descriptor & 32 == 0 {
                            y = height - 1 - y;
                        }
                        alpha[y * width + x] = if bit != 0 { u16::MAX } else { 0 };
                        pos += 1;
                    }
                }
                Ok(())
            })?;
            let data = samples
                .data
                .as_chunks::<3>()
                .0
                .iter()
                .zip(alpha)
                .flat_map(|(rgb, a)| [rgb[0], rgb[1], rgb[2], a])
                .collect();
            samples = header.samples(data);
        } else if header.channels != layout.stored_channels {
            let data = samples
                .data
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[1], p[2]])
                .collect();
            samples = header.samples(data);
        }
        Ok(samples)
    }
}
