//! Windows bitmap decoding and export.

use super::Error;
use crate::ColorProfile;
use crate::resize::{Samples, from8, to8};

const INVALID: Error = Error::Invalid("BMP");
const FILE_HEADER: usize = 14;
const INFO_HEADER: usize = 40;
const V5_HEADER: usize = 124;
const LCS_SRGB: u32 = u32::from_be_bytes(*b"sRGB");
const PROFILE_EMBEDDED: u32 = u32::from_be_bytes(*b"MBED");
const MASKS: [u32; 4] = [0x00ff_0000, 0x0000_ff00, 0x0000_00ff, 0xff00_0000];

struct Layout {
    pixel_start: usize,
    stride: usize,
    pixel_end: usize,
    file_end: usize,
}

impl Layout {
    fn new(width: u32, height: u32, channels: usize, v5: bool, icc: usize) -> Result<Self, Error> {
        if width == 0 || height == 0 || width > i32::MAX as u32 || height > i32::MAX as u32 {
            return Err(INVALID);
        }
        let pixel_start = FILE_HEADER + if v5 { V5_HEADER } else { INFO_HEADER };
        let stride = (width as usize)
            .checked_mul(channels)
            .and_then(|row| row.checked_add(3))
            .map(|row| row & !3)
            .ok_or(INVALID)?;
        let pixel_end = stride
            .checked_mul(height as usize)
            .and_then(|size| pixel_start.checked_add(size))
            .ok_or(INVALID)?;
        let file_end = pixel_end.checked_add(icc).ok_or(INVALID)?;
        u32::try_from(file_end).map_err(|_| INVALID)?;
        Ok(Self {
            pixel_start,
            stride,
            pixel_end,
            file_end,
        })
    }

    fn header(&self, width: u32, height: u32, alpha: bool) -> [u8; FILE_HEADER + V5_HEADER] {
        let mut header = [0; FILE_HEADER + V5_HEADER];
        header[..2].copy_from_slice(b"BM");
        put(&mut header, 2, self.file_end as u32);
        put(&mut header, 10, self.pixel_start as u32);
        let dib = &mut header[FILE_HEADER..];
        put(dib, 0, (self.pixel_start - FILE_HEADER) as u32);
        put(dib, 4, width);
        put(dib, 8, height);
        dib[12] = 1; // planes
        dib[14] = if alpha { 32 } else { 24 };
        put(dib, 16, if alpha { 3 } else { 0 }); // BI_BITFIELDS or BI_RGB
        put(dib, 20, (self.pixel_end - self.pixel_start) as u32);
        if self.pixel_start == FILE_HEADER + V5_HEADER {
            if alpha {
                for (i, mask) in MASKS.into_iter().enumerate() {
                    put(dib, 40 + 4 * i, mask);
                }
            }
            put(dib, 56, LCS_SRGB);
            put(dib, 108, 4); // LCS_GM_IMAGES (perceptual)
            if self.file_end != self.pixel_end {
                put(dib, 56, PROFILE_EMBEDDED);
                put(dib, 112, (self.pixel_end - FILE_HEADER) as u32);
                put(dib, 116, (self.file_end - self.pixel_end) as u32);
            }
        }
        header
    }
}

fn put(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn get(bytes: &[u8], offset: usize) -> Result<u32, Error> {
    let field: [u8; 4] = bytes
        .get(offset..offset + 4)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or(INVALID)?;
    Ok(u32::from_le_bytes(field))
}

/// The profile bytes that BMP needs to store. An sRGB-equivalent profile
/// is represented by LCS_sRGB. Other profiles are carried verbatim.
pub fn embedded_profile(icc: Option<&[u8]>) -> Option<&[u8]> {
    icc.filter(|bytes| {
        !bytes.is_empty()
            && !ColorProfile::from_icc(bytes).is_ok_and(|profile| profile.is_srgb_equivalent())
    })
}

/// Write bottom-up BGR or BGRA, rounding samples to eight bits per channel.
pub fn encode(
    image: &Samples,
    icc: Option<&[u8]>,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<u8>, Error> {
    let color = match (image.channels, image.alpha) {
        (1, false) | (2, true) => 1,
        (3, false) | (4, true) => 3,
        _ => return Err(INVALID),
    };
    let input_stride = (image.width as usize)
        .checked_mul(image.channels)
        .ok_or(INVALID)?;
    if input_stride.checked_mul(image.height as usize) != Some(image.data.len()) {
        return Err(INVALID);
    }
    let alpha = image.alpha().any(|a| to8(a) != u8::MAX);
    let channels = 3 + usize::from(alpha);
    let profile = embedded_profile(icc).unwrap_or_default();
    let layout = Layout::new(
        image.width,
        image.height,
        channels,
        alpha || icc.is_some_and(|bytes| !bytes.is_empty()),
        profile.len(),
    )?;
    let mut out = Vec::new();
    out.try_reserve_exact(layout.file_end)
        .map_err(|_| Error::Encode("BMP allocation failed".into()))?;
    let header = layout.header(image.width, image.height, alpha);
    out.extend_from_slice(&header[..layout.pixel_start]);
    let padding = [0; 3];
    for row in image.data.chunks_exact(input_stride).rev() {
        if cancelled() {
            return Err(Error::Cancelled);
        }
        for pixel in row.chunks_exact(image.channels) {
            out.extend([to8(pixel[color - 1]), to8(pixel[color / 2]), to8(pixel[0])]);
            if alpha {
                out.push(to8(pixel[color]));
            }
        }
        out.extend_from_slice(&padding[..layout.stride - image.width as usize * channels]);
    }
    out.extend_from_slice(profile);
    Ok(out)
}

const BI_RGB: u32 = 0;
const BI_RLE8: u32 = 1;
const BI_RLE4: u32 = 2;
const BI_BITFIELDS: u32 = 3;
const BI_ALPHABITFIELDS: u32 = 6;
const TRAILING: Error = Error::Auxiliary("unknown trailing BMP data");

#[derive(Debug)]
pub struct Bmp<'a> {
    pub dimensions: (u32, u32),
    pub icc: Option<&'a [u8]>,
    top_down: bool,
    depth: u16,
    compression: u32,
    masks: [u32; 4],
    stride: usize,
    palette: &'a [u8],
    palette_entry: usize,
    pixels: &'a [u8],
}

fn word(bytes: &[u8], offset: usize) -> Result<u16, Error> {
    let field: [u8; 2] = bytes
        .get(offset..offset + 2)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or(INVALID)?;
    Ok(u16::from_le_bytes(field))
}

impl<'a> Bmp<'a> {
    /// Parse a BMP file, retaining borrowed pixel, palette and ICC ranges.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, Error> {
        if !bytes.starts_with(b"BM") {
            return Err(INVALID);
        }
        let declared = get(bytes, 2)? as usize;
        if declared > bytes.len() {
            return Err(INVALID);
        }
        let dib = bytes.get(FILE_HEADER..).ok_or(INVALID)?;
        let header = get(dib, 0)? as usize;
        if !matches!(header, 12 | 40 | 52 | 56 | 108 | 124) {
            return Err(Error::Unsupported("BMP DIB header"));
        }
        dib.get(..header).ok_or(INVALID)?;
        let core = header == 12;
        let (width, height, planes, depth) = if core {
            (
                i32::from(word(dib, 4)?),
                i32::from(word(dib, 6)?),
                word(dib, 8)?,
                word(dib, 10)?,
            )
        } else {
            (
                get(dib, 4)? as i32,
                get(dib, 8)? as i32,
                word(dib, 12)?,
                word(dib, 14)?,
            )
        };
        if width <= 0 || height == 0 || planes != 1 {
            return Err(INVALID);
        }
        let top_down = height < 0;
        let (width, height) = (width as u32, height.unsigned_abs());
        if width > u32::from(u16::MAX)
            || height > u32::from(u16::MAX)
            || u64::from(width) * u64::from(height) > 268_435_456
        {
            return Err(Error::Resource("BMP dimensions exceed supported limits"));
        }
        let compression = if core { BI_RGB } else { get(dib, 16)? };
        let rle = matches!((compression, depth), (BI_RLE8, 8) | (BI_RLE4, 4));
        let bitfields = matches!(compression, BI_BITFIELDS | BI_ALPHABITFIELDS);
        if !(rle && !top_down
            || bitfields && matches!(depth, 16 | 32)
            || compression == BI_RGB && matches!(depth, 1 | 4 | 8 | 16 | 24 | 32))
        {
            return Err(Error::Unsupported("BMP compression or bit depth"));
        }

        let mut table = header;
        let mut masks = [0; 4];
        if bitfields {
            let count = if header >= 56 || compression == BI_ALPHABITFIELDS {
                4
            } else {
                3
            };
            if header == 40 {
                table += count * 4;
            } else if header < 40 + count * 4 {
                return Err(INVALID);
            }
            let mut used = 0;
            for (i, mask) in masks[..count].iter_mut().enumerate() {
                *mask = get(dib, 40 + i * 4)?;
                if *mask == 0 {
                    if i < 3 || compression == BI_ALPHABITFIELDS {
                        return Err(INVALID);
                    }
                    continue;
                }
                let normalized = *mask >> mask.trailing_zeros();
                if *mask & used != 0
                    || (depth == 16 && *mask > u32::from(u16::MAX))
                    || normalized & normalized.wrapping_add(1) != 0
                {
                    return Err(INVALID);
                }
                used |= *mask;
            }
        } else if depth == 16 {
            masks = [0x7c00, 0x03e0, 0x001f, 0];
        }

        let colors = if core { 0 } else { get(dib, 32)? as usize };
        let entries = if depth <= 8 {
            let max = 1_usize << depth;
            if colors > max {
                return Err(INVALID);
            }
            if colors == 0 { max } else { colors }
        } else {
            colors
        };
        let palette_entry = if core { 3 } else { 4 };
        let table_end = entries
            .checked_mul(palette_entry)
            .and_then(|size| table.checked_add(size))
            .ok_or(INVALID)?;
        let palette = dib.get(table..table_end).ok_or(INVALID)?;
        let pixel_start = (get(bytes, 10)? as usize)
            .checked_sub(FILE_HEADER)
            .ok_or(INVALID)?;
        if pixel_start < table_end {
            return Err(INVALID);
        }

        let profile = if header == V5_HEADER {
            match get(dib, 56)? {
                PROFILE_EMBEDDED => {
                    let start = get(dib, 112)? as usize;
                    let len = get(dib, 116)? as usize;
                    let end = start.checked_add(len).ok_or(INVALID)?;
                    if start < table_end || len == 0 {
                        return Err(INVALID);
                    }
                    Some((start..end, dib.get(start..end).ok_or(INVALID)?))
                }
                kind if kind == u32::from_be_bytes(*b"LINK") => {
                    return Err(Error::Color("linked BMP color profile"));
                }
                _ if get(dib, 112)? != 0 || get(dib, 116)? != 0 => return Err(INVALID),
                _ => None,
            }
        } else {
            None
        };
        let stride = (width as usize * usize::from(depth)).div_ceil(32) * 4;
        let size = if core { 0 } else { get(dib, 20)? as usize };
        let pixel_bound = if rle {
            if size != 0 {
                pixel_start.checked_add(size).ok_or(INVALID)?
            } else {
                profile
                    .as_ref()
                    .filter(|(range, _)| range.start >= pixel_start)
                    .map_or(dib.len(), |(range, _)| range.start)
            }
        } else {
            let expected = stride.checked_mul(height as usize).ok_or(INVALID)?;
            if size != 0 && size != expected {
                return Err(INVALID);
            }
            pixel_start.checked_add(expected).ok_or(INVALID)?
        };
        let mut bmp = Self {
            dimensions: (width, height),
            icc: profile.as_ref().map(|(_, icc)| *icc),
            top_down,
            depth,
            compression,
            masks,
            stride,
            palette,
            palette_entry,
            pixels: dib.get(pixel_start..pixel_bound).ok_or(INVALID)?,
        };
        let pixel_end = if rle {
            let consumed = bmp.walk_rle(|_, _, _| {})?;
            bmp.pixels = &bmp.pixels[..consumed];
            if size != 0 && consumed != size {
                return Err(TRAILING);
            }
            pixel_start + consumed
        } else {
            pixel_bound
        };
        let end = if let Some((range, _)) = profile {
            if range.start < pixel_end && range.end > pixel_start {
                return Err(INVALID);
            }
            pixel_end.max(range.end)
        } else {
            pixel_end
        };
        if end != dib.len() {
            return Err(TRAILING);
        }
        if declared != 0 && declared != bytes.len() {
            return Err(INVALID);
        }
        if !rle && depth <= 8 && entries < (1 << depth) {
            for row in bmp.pixels.chunks_exact(stride) {
                for x in 0..width as usize {
                    bmp.color(bmp.palette_index(row, x))?;
                }
            }
        }
        Ok(bmp)
    }

    fn color(&self, index: usize) -> Result<[u8; 3], Error> {
        let start = index * self.palette_entry;
        let bgr = self.palette.get(start..start + 3).ok_or(INVALID)?;
        Ok([bgr[2], bgr[1], bgr[0]])
    }

    // RLE coordinates count from the bottom. Pixels not written by the
    // stream (including delta skips) retain palette entry zero.
    fn walk_rle(&self, mut write: impl FnMut(usize, usize, [u8; 3])) -> Result<usize, Error> {
        let (width, height) = (self.dimensions.0 as usize, self.dimensions.1 as usize);
        let (mut x, mut y, mut cursor) = (0, 0, 0);
        let rle4 = self.compression == BI_RLE4;
        loop {
            let pair = self
                .pixels
                .get(cursor..)
                .and_then(|tail| tail.first_chunk::<2>())
                .ok_or(INVALID)?;
            cursor += 2;
            match *pair {
                [0, 1] => return Ok(cursor),
                [0, 0] if y < height => {
                    x = 0;
                    y += 1;
                }
                [0, 2] if y < height => {
                    let delta = self
                        .pixels
                        .get(cursor..)
                        .and_then(|tail| tail.first_chunk::<2>())
                        .ok_or(INVALID)?;
                    cursor += 2;
                    x += usize::from(delta[0]);
                    y += usize::from(delta[1]);
                    if x >= width || y >= height {
                        return Err(INVALID);
                    }
                }
                [count, value] if y < height => {
                    let n = usize::from(if count == 0 { value } else { count });
                    if n < 3 && count == 0 || x + n > width {
                        return Err(INVALID);
                    }
                    let packed = if count == 0 {
                        let len = if rle4 { n.div_ceil(2) } else { n };
                        let end = cursor.checked_add(len.next_multiple_of(2)).ok_or(INVALID)?;
                        let packed = self.pixels.get(cursor..end).ok_or(INVALID)?;
                        cursor = end;
                        packed
                    } else {
                        &[]
                    };
                    for i in 0..n {
                        let byte = if count != 0 {
                            value
                        } else {
                            packed[if rle4 { i / 2 } else { i }]
                        };
                        let index = if !rle4 {
                            byte
                        } else if i % 2 == 0 {
                            byte >> 4
                        } else {
                            byte & 15
                        };
                        write(x + i, height - 1 - y, self.color(index.into())?);
                    }
                    x += n;
                }
                _ => return Err(INVALID),
            }
        }
    }

    /// Decode top-down, unassociated RGB(A) with a caller-provided memory budget.
    pub fn samples(&self, budget: u64) -> Result<Samples, Error> {
        let (width, height) = self.dimensions;
        let alpha = self.masks[3] != 0;
        let channels = 3 + usize::from(alpha);
        let count = u64::from(width) * u64::from(height) * channels as u64;
        if count * 2 > budget {
            return Err(Error::Resource("BMP pixels exceed the memory budget"));
        }
        let count = usize::try_from(count).map_err(|_| INVALID)?;
        let mut data = Vec::new();
        data.try_reserve_exact(count)
            .map_err(|_| Error::Resource("BMP allocation failed"))?;
        let width_usize = width as usize;
        if matches!(self.compression, BI_RLE4 | BI_RLE8) {
            let background = self.color(0)?.map(from8);
            for _ in 0..count / 3 {
                data.extend(background);
            }
            self.walk_rle(|x, y, color| {
                let start = (y * width_usize + x) * 3;
                data[start..start + 3].copy_from_slice(&color.map(from8));
            })?;
        } else {
            for y in 0..height as usize {
                let stored_y = if self.top_down {
                    y
                } else {
                    height as usize - 1 - y
                };
                let row = &self.pixels[stored_y * self.stride..][..self.stride];
                for x in 0..width_usize {
                    self.read_pixel(row, x, &mut data)?;
                }
            }
        }
        Ok(Samples {
            width,
            height,
            channels,
            alpha,
            data,
        })
    }

    fn palette_index(&self, row: &[u8], x: usize) -> usize {
        usize::from(match self.depth {
            1 => (row[x / 8] >> (7 - x % 8)) & 1,
            4 => (row[x / 2] >> (4 * (1 - x % 2))) & 15,
            _ => row[x],
        })
    }

    fn read_pixel(&self, row: &[u8], x: usize, data: &mut Vec<u16>) -> Result<(), Error> {
        match self.depth {
            1 | 4 | 8 => data.extend(self.color(self.palette_index(row, x))?.map(from8)),
            24 | 32 if self.compression == BI_RGB => {
                let bgr = &row[x * usize::from(self.depth / 8)..][..3];
                data.extend([from8(bgr[2]), from8(bgr[1]), from8(bgr[0])]);
            }
            16 | 32 => {
                let value = if self.depth == 16 {
                    u32::from(word(row, x * 2)?)
                } else {
                    get(row, x * 4)?
                };
                for mask in self.masks.into_iter().filter(|&mask| mask != 0) {
                    let shift = mask.trailing_zeros();
                    let max = u64::from(mask >> shift);
                    let raw = u64::from((value & mask) >> shift);
                    data.push(from8(((raw * 255 + max / 2) / max) as u8));
                }
            }
            _ => return Err(INVALID),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::test_profiles::{rgb_profile, srgb_columns, srgb_curve};

    fn fixture(
        header: usize,
        dims: (u16, i16),
        depth: u8,
        compression: u32,
        table: &[u8],
        pixels: &[u8],
    ) -> Vec<u8> {
        let start = FILE_HEADER + header + table.len();
        let size = start + pixels.len();
        let mut bytes = vec![0; FILE_HEADER + header];
        bytes[..2].copy_from_slice(b"BM");
        put(&mut bytes, 2, size as u32);
        put(&mut bytes, 10, start as u32);
        let dib = &mut bytes[FILE_HEADER..];
        put(dib, 0, header as u32);
        if header == 12 {
            dib[4..6].copy_from_slice(&dims.0.to_le_bytes());
            dib[6..8].copy_from_slice(&dims.1.to_le_bytes());
            dib[8] = 1;
            dib[10] = depth;
        } else {
            put(dib, 4, u32::from(dims.0));
            put(dib, 8, i32::from(dims.1) as u32);
            dib[12] = 1;
            dib[14] = depth;
            put(dib, 16, compression);
            put(dib, 20, pixels.len() as u32);
            if depth <= 8 {
                put(dib, 32, (table.len() / 4) as u32);
            }
        }
        bytes.extend_from_slice(table);
        bytes.extend_from_slice(pixels);
        bytes
    }

    fn pixels(bytes: &[u8]) -> Vec<u8> {
        Bmp::parse(bytes)
            .expect("BMP")
            .samples(1024)
            .expect("samples")
            .data
            .into_iter()
            .map(to8)
            .collect()
    }

    #[test]
    fn indexed_core_info_and_v2_palettes() {
        let core = fixture(
            12,
            (2, 1),
            1,
            BI_RGB,
            &[0, 0, 255, 0, 255, 0],
            &[0x80, 0, 0, 0],
        );
        assert_eq!(pixels(&core), [0, 255, 0, 255, 0, 0]);
        let palette = [0, 0, 255, 0, 0, 255, 0, 0];
        for (header, depth, row) in [(40, 4, [0x10, 0, 0, 0]), (52, 8, [1, 0, 0, 0])] {
            let bytes = fixture(header, (2, 1), depth, BI_RGB, &palette, &row);
            assert_eq!(pixels(&bytes), [0, 255, 0, 255, 0, 0]);
        }
    }

    #[test]
    fn rle_encoded_absolute_delta_eol_and_eob() {
        let palette = [0, 0, 255, 0, 0, 255, 0, 0];
        let rle8 = [2, 1, 0, 2, 1, 0, 0, 0, 0, 3, 0, 1, 0, 0, 0, 1];
        let bytes = fixture(40, (4, 2), 8, BI_RLE8, &palette, &rle8);
        let (r, g) = ([255, 0, 0], [0, 255, 0]);
        assert_eq!(pixels(&bytes), [r, g, r, r, g, g, r, r].concat());

        let rle4 = [2, 0x10, 0, 5, 0x10, 0x10, 0x10, 0, 0, 1];
        let bytes = fixture(40, (7, 1), 4, BI_RLE4, &palette, &rle4);
        assert_eq!(pixels(&bytes), [g, r, g, r, g, r, g].concat());
    }

    #[test]
    fn bitfields_rgb_and_top_down() {
        let masks: Vec<_> = [0xf800_u32, 0x07e0, 0x001f]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect();
        let bytes = fixture(40, (2, 1), 16, BI_BITFIELDS, &masks, &[0, 0xf8, 0xe0, 7]);
        assert_eq!(pixels(&bytes), [255, 0, 0, 0, 255, 0]);
        let bytes = fixture(40, (1, 1), 16, BI_RGB, &[], &[0, 0xfc, 0, 0]);
        assert_eq!(pixels(&bytes), [255, 0, 0]);
        let bytes = fixture(108, (1, -2), 32, BI_RGB, &[], &[3, 2, 1, 0, 6, 5, 4, 9]);
        assert_eq!(pixels(&bytes), [1, 2, 3, 4, 5, 6]);
        let mut bytes = fixture(56, (1, 1), 32, BI_ALPHABITFIELDS, &[], &[3, 2, 1, 7]);
        for (i, mask) in MASKS.into_iter().enumerate() {
            put(&mut bytes, FILE_HEADER + 40 + i * 4, mask);
        }
        assert_eq!(pixels(&bytes), [1, 2, 3, 7]);
        put(&mut bytes, FILE_HEADER + 16, BI_BITFIELDS);
        put(&mut bytes, FILE_HEADER + 52, 0);
        assert_eq!(pixels(&bytes), [1, 2, 3]);
    }

    #[test]
    fn rejects_bad_palette_rle_ranges_dimensions_and_trailing_bytes() {
        let palette = [0, 0, 0, 0];
        let bad_index = fixture(40, (1, 1), 8, BI_RGB, &palette, &[1, 0, 0, 0]);
        assert!(matches!(Bmp::parse(&bad_index), Err(Error::Invalid(_))));
        for stream in [
            &[2, 0, 0, 1][..],
            &[0, 2, 0, 1, 0, 1],
            &[1, 0],
            &[0, 0, 0, 0, 0, 1],
        ] {
            let bytes = fixture(40, (1, 1), 8, BI_RLE8, &palette, stream);
            assert!(Bmp::parse(&bytes).is_err());
        }
        let bytes = fixture(40, (1, -1), 8, BI_RLE8, &palette, &[0, 1]);
        assert!(matches!(Bmp::parse(&bytes), Err(Error::Unsupported(_))));
        let mut bytes = fixture(40, (1, 1), 24, BI_RGB, &[], &[0; 4]);
        bytes.push(23);
        assert!(matches!(Bmp::parse(&bytes), Err(Error::Auxiliary(_))));
        bytes.pop();
        put(&mut bytes, 10, u32::MAX);
        assert!(matches!(Bmp::parse(&bytes), Err(Error::Invalid(_))));
        put(&mut bytes, FILE_HEADER + 4, i32::MAX as u32);
        assert!(matches!(Bmp::parse(&bytes), Err(Error::Resource(_))));
    }

    fn image(alpha: bool) -> Samples {
        let rows = [
            [1, 2, 3],
            [4, 5, 6],
            [7, 8, 9],
            [10, 11, 12],
            [13, 14, 15],
            [16, 17, 18],
        ];
        Samples {
            width: 3,
            height: 2,
            channels: 3 + usize::from(alpha),
            alpha,
            data: rows
                .into_iter()
                .enumerate()
                .flat_map(|(i, rgb)| rgb.into_iter().chain(alpha.then_some([0, 127, 255][i % 3])))
                .map(from8)
                .collect(),
        }
    }

    #[test]
    fn odd_width_rgb_is_bgr_bottom_up_and_padded() {
        let image = image(false);
        let bytes = encode(&image, None, || false).expect("write BMP");
        assert_eq!(get(&bytes, 10).expect("pixel offset"), 54);
        assert_eq!(get(&bytes, 30).expect("compression field"), 0);
        assert_eq!(&bytes[28..30], &[24, 0]);
        assert_eq!(
            &bytes[54..66],
            &[12, 11, 10, 15, 14, 13, 18, 17, 16, 0, 0, 0]
        );
        let bmp = Bmp::parse(&bytes).expect("read BMP");
        assert_eq!(bmp.samples(1024).expect("decode BMP"), image);
    }

    #[test]
    fn odd_width_rgba_uses_a_v5_alpha_mask() {
        let image = image(true);
        let bytes = encode(&image, None, || false).expect("write BMP");
        assert_eq!(get(&bytes, 10).expect("pixel offset"), 138);
        assert_eq!(get(&bytes, 30).expect("compression field"), 3);
        assert_eq!(get(&bytes, 66).expect("alpha mask"), 0xff00_0000);
        assert_eq!(get(&bytes, 70).expect("colour space"), LCS_SRGB);
        assert_eq!(&bytes[138..142], &[12, 11, 10, 0]);
        assert_eq!(
            Bmp::parse(&bytes)
                .expect("parse BMP")
                .samples(1024)
                .expect("decode BMP"),
            image
        );
    }

    #[test]
    fn opaque_grayscale_expands_to_rgb_and_rounds() {
        let image = Samples {
            width: 3,
            height: 1,
            channels: 2,
            alpha: true,
            data: vec![0, u16::MAX, 129, u16::MAX, 32768, u16::MAX],
        };
        let bytes = encode(&image, None, || false).expect("write BMP");
        let back = Bmp::parse(&bytes)
            .expect("parse BMP")
            .samples(1024)
            .expect("decode BMP");
        assert_eq!((back.channels, back.alpha), (3, false));
        assert_eq!(back.data, [0, 0, 0, 257, 257, 257, 32896, 32896, 32896]);
    }

    #[test]
    fn v5_embeds_icc_after_pixels() {
        let icc = rgb_profile(
            [
                [0.5151, 0.2412, -0.0011],
                [0.2920, 0.6922, 0.0419],
                [0.1571, 0.0666, 0.7841],
            ],
            &srgb_curve(),
        );
        for alpha in [false, true] {
            let image = image(alpha);
            let bytes = encode(&image, Some(&icc), || false).expect("write BMP");
            assert_eq!(get(&bytes, 14).expect("DIB header size"), 124);
            assert_eq!(
                get(&bytes, 70).expect("colour space"),
                u32::from_be_bytes(*b"MBED")
            );
            let offset = get(&bytes, 126).expect("ICC offset") as usize + FILE_HEADER;
            assert_eq!(offset, 138 + 24);
            assert_eq!(get(&bytes, 130).expect("ICC size") as usize, icc.len());
            assert_eq!(&bytes[offset..], icc);
            let bmp = Bmp::parse(&bytes).expect("parse BMP");
            assert_eq!(bmp.icc, Some(icc.as_slice()));
            assert_eq!(bmp.samples(1024).expect("decode BMP"), image);
        }

        let srgb = rgb_profile(srgb_columns(), &srgb_curve());
        let bytes = encode(&image(false), Some(&srgb), || false).expect("write BMP");
        assert_eq!(get(&bytes, 14).expect("DIB header size"), 124);
        assert_eq!(get(&bytes, 70).expect("colour space"), LCS_SRGB);
        assert!(Bmp::parse(&bytes).expect("parse BMP").icc.is_none());
    }

    #[test]
    fn dimensions_and_file_size_are_bounded() {
        assert!(Layout::new(i32::MAX as u32 + 1, 1, 3, false, 0).is_err());
        assert!(Layout::new(1, i32::MAX as u32 + 1, 3, false, 0).is_err());
        assert!(Layout::new(1 << 30, 2, 3, false, 0).is_err());
        assert!(Layout::new(1, 1, 3, true, u32::MAX as usize).is_err());
    }

    #[test]
    fn reader_rejects_truncation_and_invalid_profile_offsets() {
        let mut bytes = encode(&image(true), Some(b"profile"), || false).expect("write BMP");
        for len in 0..bytes.len() {
            assert!(Bmp::parse(&bytes[..len]).is_err());
        }
        assert!(Bmp::parse(&bytes).expect("parse BMP").samples(1).is_err());
        bytes[126] ^= 1;
        assert!(Bmp::parse(&bytes).is_err());
    }
}
