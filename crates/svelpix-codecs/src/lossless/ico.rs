//! ICO directory, embedded PNGs and uncompressed Windows icon bitmaps.

use std::borrow::Cow;

use super::{
    Error,
    png::{self, Png},
};
use crate::{
    ColorProfile,
    resize::{Samples, from8, to8},
};

const HEADER: &[u8] = &[0, 0, 1, 0];
const INVALID: Error = Error::Invalid("ICO");
const MAX_FILE_BYTES: usize = 32 << 20;
const MAX_ENTRY_BYTES: usize = 8 << 20;
const MAX_TOTAL_PIXELS: u64 = 8 << 20;

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// Whether `data` starts like an icon file (not a cursor) with a complete
/// directory of 1 to 256 entries.
pub fn sniff(data: &[u8]) -> bool {
    let Some(&[0, 0, 1, 0, low, high]) = data.first_chunk::<6>() else {
        return false;
    };
    let count = usize::from(u16::from_le_bytes([low, high]));
    (1..=256).contains(&count) && data.len() >= 6 + 16 * count
}

#[derive(Debug)]
pub struct Icon<'a> {
    entries: Vec<Entry<'a>>,
}

#[derive(Debug, Clone, Copy)]
pub struct Entry<'a> {
    /// Directory fields other than the length and offset.
    pub fields: [u8; 8],
    pub data: &'a [u8],
    pub picture: Picture<'a>,
}

#[derive(Debug, Clone, Copy)]
pub enum Picture<'a> {
    Png(Png<'a>),
    Dib(Dib<'a>),
}

impl<'a> Icon<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, Error> {
        if !sniff(data) {
            return Err(INVALID);
        }
        if data.len() > MAX_FILE_BYTES {
            return Err(Error::Resource("ICO file exceeds 32 MiB"));
        }
        let count = usize::from(u16::from_le_bytes([data[4], data[5]]));
        let end = 6 + 16 * count;
        let mut ranges = Vec::with_capacity(count);
        for field in data[6..end].as_chunks::<16>().0 {
            let len = le32(field, 8)? as usize;
            let start = le32(field, 12)? as usize;
            if len > MAX_ENTRY_BYTES {
                return Err(Error::Resource("ICO entry exceeds 8 MiB"));
            }
            let stop = start
                .checked_add(len)
                .filter(|&stop| stop <= data.len())
                .ok_or(INVALID)?;
            if len == 0 || start < end || field[3] != 0 {
                return Err(INVALID);
            }
            ranges.push((start, stop));
        }
        let mut physical = ranges.clone();
        physical.sort_unstable();
        let mut position = end;
        for (start, stop) in physical {
            if start < position {
                return Err(INVALID);
            }
            if data[position..start].iter().any(|&byte| byte != 0) {
                return Err(Error::Auxiliary("nonzero data between ICO entries"));
            }
            position = stop;
        }
        if position != data.len() {
            return Err(Error::Auxiliary("data after the last ICO entry"));
        }

        let mut pixels = 0;
        let mut entries = Vec::with_capacity(count);
        for (field, (start, stop)) in data[6..end].as_chunks::<16>().0.iter().zip(ranges) {
            let data = &data[start..stop];
            let picture = if data.starts_with(PNG_SIGNATURE) {
                let png = Png::parse(data)?;
                if png.width > 1024 || png.height > 1024 {
                    return Err(Error::Resource("ICO PNG exceeds 1024 by 1024"));
                }
                png.check_icon()?;
                Picture::Png(png)
            } else {
                Picture::Dib(Dib::parse(data)?)
            };
            let (width, height) = picture.dimensions();
            if [field[0], field[1]] != [directory_size(width), directory_size(height)] {
                return Err(INVALID);
            }
            pixels += u64::from(width) * u64::from(height);
            if pixels > MAX_TOTAL_PIXELS {
                return Err(Error::Resource(
                    "ICO exceeds 8 Mi pixels across all entries",
                ));
            }
            entries.push(Entry {
                fields: field[..8].try_into().map_err(|_| INVALID)?,
                data,
                picture,
            });
        }
        Ok(Self { entries })
    }

    /// Prefer the largest area. Keep directory order for equal areas.
    pub fn largest(&self) -> Entry<'a> {
        *self
            .entries
            .iter()
            .rev()
            .max_by_key(|entry| {
                let (width, height) = entry.picture.dimensions();
                width * height
            })
            .expect("parsed directory has at least one entry")
    }

    /// Whether a PNG entry carries a Content Credential.
    pub fn has_credentials(&self) -> bool {
        self.entries
            .iter()
            .any(|entry| matches!(entry.picture, Picture::Png(png) if png.has_credentials()))
    }

    pub fn entries(&self) -> &[Entry<'a>] {
        &self.entries
    }
}

impl Picture<'_> {
    pub fn dimensions(self) -> (u32, u32) {
        match self {
            Self::Png(png) => (png.width, png.height),
            Self::Dib(dib) => (dib.width, dib.height),
        }
    }

    pub fn samples(self, budget: u64) -> Result<Samples, Error> {
        match self {
            Self::Png(png) => png.samples(budget).map(|(samples, _)| samples),
            Self::Dib(dib) => dib.samples(),
        }
    }
}

fn le32(data: &[u8], at: usize) -> Result<u32, Error> {
    Ok(u32::from_le_bytes(
        data.get(at..at + 4)
            .ok_or(INVALID)?
            .try_into()
            .map_err(|_| INVALID)?,
    ))
}

fn directory_size(size: u32) -> u8 {
    u8::try_from(size).unwrap_or(0)
}

fn row_bytes(width: u32, depth: u32) -> usize {
    ((width * depth).div_ceil(32) * 4) as usize
}

/// Whether any 32-bit BGRA pixel has a nonzero alpha byte.
fn uses_alpha(xor: &[u8]) -> bool {
    xor.as_chunks::<4>().0.iter().any(|pixel| pixel[3] != 0)
}

#[derive(Debug, Clone, Copy)]
pub struct Dib<'a> {
    width: u32,
    height: u32,
    depth: u32,
    palette: &'a [[u8; 4]],
    xor: &'a [u8],
    and: &'a [u8],
    density: Option<[u8; 9]>,
}

impl<'a> Dib<'a> {
    fn parse(data: &'a [u8]) -> Result<Self, Error> {
        let header = data.first_chunk::<40>().ok_or(INVALID)?;
        if le32(header, 0)? != 40 || le32(header, 16)? != 0 {
            return Err(Error::Unsupported(
                "ICO needs an uncompressed BITMAPINFOHEADER",
            ));
        }
        let width = le32(header, 4)?;
        let doubled = le32(header, 8)?;
        if !(1..=256).contains(&width)
            || !(2..=512).contains(&doubled)
            || !doubled.is_multiple_of(2)
        {
            return Err(INVALID);
        }
        let height = doubled / 2;
        let depth = u32::from(u16::from_le_bytes([header[14], header[15]]));
        if header[12..14] != [1, 0] || !matches!(depth, 1 | 4 | 8 | 24 | 32) {
            return Err(Error::Unsupported(
                "unsupported ICO bitmap planes or bit depth",
            ));
        }
        let used = le32(header, 32)?;
        let important = le32(header, 36)?;
        let colors = match depth {
            1 | 4 | 8 if used == 0 => 1 << depth,
            1 | 4 | 8 if used <= 1 << depth => used,
            24 | 32 if used == 0 => 0,
            _ => return Err(Error::Unsupported("unsupported ICO bitmap palette")),
        };
        if important > colors {
            return Err(INVALID);
        }
        let (palette, planes) = data[40..]
            .split_at_checked(colors as usize * 4)
            .ok_or(INVALID)?;
        let xor_bytes = row_bytes(width, depth) * height as usize;
        let and_bytes = row_bytes(width, 1) * height as usize;
        let declared = le32(header, 20)? as usize;
        let (xor, rest) = planes.split_at_checked(xor_bytes).ok_or(INVALID)?;
        // Three deviations are accepted because every reader must show the
        // same pixels. Anything else that does not fit is refused.
        //
        // The icons of VS Code, Electron and Firefox hold the AND mask of a
        // 32-bit entry as one zero byte per pixel instead of one bit, and
        // count it in the image size.
        let pixels = (width * height) as usize;
        let byte_mask = depth == 32
            && rest.len() == pixels
            && declared == xor_bytes + pixels
            && rest.iter().all(|&b| b == 0)
            && uses_alpha(xor);
        if !byte_mask && declared != 0 && declared != xor_bytes && declared != xor_bytes + and_bytes
        {
            return Err(INVALID);
        }
        // The other two occur in icons written by Pillow.
        let and = match rest.len() {
            len if len == and_bytes => rest,
            _ if byte_mask => &rest[..and_bytes],
            // No AND mask on a 32-bit entry whose alpha channel is in use:
            // the alpha decides every pixel.
            0 if depth == 32 && uses_alpha(xor) => rest,
            // A longer mask of zeros (sized for another entry) hides no
            // pixel, however its rows are read.
            len if len > and_bytes && depth != 32 && rest.iter().all(|&b| b == 0) => {
                &rest[..and_bytes]
            }
            len if len > and_bytes => {
                return Err(Error::Auxiliary("extra data in ICO bitmap entry"));
            }
            _ => return Err(INVALID),
        };
        let x_density = le32(header, 24)?;
        let y_density = le32(header, 28)?;
        let density = match (x_density, y_density) {
            (0, 0) => Some([0; 9]),
            (1..=0x7fff_ffff, 1..=0x7fff_ffff) => {
                let mut density = [0; 9];
                density[..4].copy_from_slice(&x_density.to_be_bytes());
                density[4..8].copy_from_slice(&y_density.to_be_bytes());
                density[8] = 1;
                Some(density)
            }
            _ => None,
        };
        Ok(Self {
            width,
            height,
            depth,
            palette: palette.as_chunks::<4>().0,
            xor,
            and,
            density,
        })
    }

    fn masked(self, y: usize, x: usize) -> bool {
        self.and[y * row_bytes(self.width, 1) + x / 8] & (0x80 >> (x % 8)) != 0
    }

    fn samples(self) -> Result<Samples, Error> {
        let stride = row_bytes(self.width, self.depth);
        let use_alpha = self.depth == 32 && uses_alpha(self.xor);
        let mut data = Vec::with_capacity((self.width * self.height * 4) as usize);
        for y in (0..self.height as usize).rev() {
            let row = &self.xor[y * stride..][..stride];
            for x in 0..self.width as usize {
                let (b, g, r, a) = match self.depth {
                    32 => (row[4 * x], row[4 * x + 1], row[4 * x + 2], row[4 * x + 3]),
                    24 => (row[3 * x], row[3 * x + 1], row[3 * x + 2], 255),
                    depth => {
                        let depth = depth as usize;
                        let index = row[x * depth / 8] >> (8 - depth - x * depth % 8);
                        let index = usize::from(index) & ((1 << depth) - 1);
                        let &[b, g, r, _] = self.palette.get(index).ok_or(INVALID)?;
                        (b, g, r, 255)
                    }
                };
                let alpha = if use_alpha {
                    a
                } else if self.masked(y, x) {
                    0
                } else {
                    255
                };
                data.extend([r, g, b, alpha].map(from8));
            }
        }
        Ok(Samples {
            width: self.width,
            height: self.height,
            channels: 4,
            alpha: true,
            data,
        })
    }

    /// Only large 32-bit entries with equivalent legacy and modern alpha.
    pub fn png_density(self) -> Option<[u8; 9]> {
        // Without an AND mask there is nothing to agree with: keep the bytes.
        if (self.width, self.height, self.depth) != (256, 256, 32) || self.and.is_empty() {
            return None;
        }
        // An entirely zero alpha plane is also used to signal legacy XOR
        // rendering. Keep that representation even if all AND bits are set.
        let pixels = self.xor.as_chunks::<4>().0;
        // A masked pixel with colour inverts what is behind it in readers
        // that draw with the mask; a PNG cannot say that.
        if !uses_alpha(self.xor)
            || pixels.iter().enumerate().any(|(i, p)| {
                self.masked(i / 256, i % 256) != (p[3] == 0) || (p[3] == 0 && p[..3] != [0; 3])
            })
        {
            return None;
        }
        self.density
    }

    pub fn permits_png(self, png: Png<'_>) -> bool {
        self.png_density()
            .is_some_and(|density| png.matches_icon_bitmap(density))
    }
}

/// Write an icon with the given entries in directory order.
pub fn pack(entries: &[([u8; 8], Cow<'_, [u8]>)]) -> Result<Vec<u8>, Error> {
    if !(1..=256).contains(&entries.len()) {
        return Err(INVALID);
    }
    let start = 6 + 16 * entries.len();
    let mut end = start;
    for (_, data) in entries {
        end = end
            .checked_add(data.len())
            .filter(|&size| size <= MAX_FILE_BYTES)
            .ok_or(Error::Resource("ICO output exceeds 32 MiB"))?;
    }
    let mut out = Vec::with_capacity(end);
    out.extend_from_slice(HEADER);
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    let mut offset = start;
    for (fields, data) in entries {
        out.extend_from_slice(fields);
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += data.len();
    }
    for (_, data) in entries {
        out.extend_from_slice(data);
    }
    Ok(out)
}

pub fn encode_png(samples: &Samples, level: u8, density: [u8; 9]) -> Result<Vec<u8>, Error> {
    check_rgba(samples)?;
    png::encode_icon(samples, level, density)
}

fn check_rgba(samples: &Samples) -> Result<(), Error> {
    if !(1..=256).contains(&samples.width)
        || !(1..=256).contains(&samples.height)
        || samples.channels != 4
        || !samples.alpha
        || samples.data.len() != (samples.width * samples.height * 4) as usize
    {
        return Err(INVALID);
    }
    Ok(())
}

pub fn encode_dib(samples: &Samples) -> Result<Vec<u8>, Error> {
    check_rgba(samples)?;
    let (width, height) = (samples.width, samples.height);
    let stride = row_bytes(width, 1);
    let mut out = Vec::with_capacity(40 + (width as usize * 4 + stride) * height as usize);
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&(height * 2).to_le_bytes());
    out.extend_from_slice(&[1, 0, 32, 0]);
    out.resize(40, 0);
    let rows = samples.data.chunks_exact(width as usize * 4).rev();
    for row in rows.clone() {
        for &[r, g, b, a] in row.as_chunks::<4>().0 {
            out.extend([b, g, r, a].map(to8));
        }
    }
    let start = out.len();
    out.resize(start + stride * height as usize, 0);
    for (y, row) in rows.enumerate() {
        for (x, pixel) in row.as_chunks::<4>().0.iter().enumerate() {
            if to8(pixel[3]) == 0 {
                out[start + y * stride + x / 8] |= 0x80 >> (x % 8);
            }
        }
    }
    Ok(out)
}

/// Render a supported matrix/TRC profile to 16-bit sRGB, keeping alpha.
pub fn render_srgb(samples: &mut Samples, profile: &ColorProfile) -> Result<(), Error> {
    let colors = samples.channels - usize::from(samples.alpha);
    let gray = colors == 1;
    if profile.is_gray() != gray {
        return Err(Error::Color(
            "colour profile does not match the image channels",
        ));
    }
    if profile.is_srgb_equivalent() {
        return Ok(());
    }
    let encode = |linear: f64| {
        let linear = linear.clamp(0.0, 1.0);
        let srgb = if linear <= 0.003_130_8 {
            12.92 * linear
        } else {
            1.055 * linear.powf(1.0 / 2.4) - 0.055
        };
        (srgb * 65535.0).round() as u16
    };
    let rgb = |p: &[u16]| {
        let pixel = if gray { [p[0]; 3] } else { [p[0], p[1], p[2]] };
        crate::color::linear_rgb16(pixel, Some(profile)).map(encode)
    };
    if gray {
        samples.data = samples
            .data
            .chunks_exact(samples.channels)
            .flat_map(|p| rgb(p).into_iter().chain(p[1..].iter().copied()))
            .collect();
        samples.channels += 2;
    } else {
        for pixel in samples.data.chunks_exact_mut(samples.channels) {
            let rendered = rgb(pixel);
            pixel[..3].copy_from_slice(&rendered);
        }
    }
    Ok(())
}
