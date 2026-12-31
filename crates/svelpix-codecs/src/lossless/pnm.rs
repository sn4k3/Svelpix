//! Checked PBM, PGM, PPM and PAM decoding.

use std::io::Read;

use image::codecs::pnm::PnmDecoder;

use super::Error;
use super::simple::{self, Header};
use crate::Samples;

const INVALID: Error = Error::Invalid("Netpbm");
const MAX_HEADER_BYTES: usize = 64 * 1024;

/// PFM (PF/Pf) is intentionally outside the supported raster types.
pub fn sniff(data: &[u8]) -> bool {
    matches!(data, [b'P', b'1'..=b'7', next, ..] if whitespace(next) || *next == b'#')
}

#[derive(Debug)]
pub enum ParseError {
    Codec(Error),
    MultipleImages,
}

impl From<Error> for ParseError {
    fn from(error: Error) -> Self {
        Self::Codec(error)
    }
}

#[derive(Debug)]
pub struct Source<'a> {
    kind: u8,
    header: Header,
    maxval: u32,
    raster: &'a [u8],
}

impl<'a> Source<'a> {
    pub fn parse(data: &'a [u8], max_pixels: u64) -> Result<Self, ParseError> {
        if !sniff(data) {
            return Err(INVALID.into());
        }
        let kind = data[1];
        let mut head = &data[2..data.len().min(MAX_HEADER_BYTES)];
        let (width, height, channels, maxval) = if kind == b'7' {
            pam(&mut head)?
        } else {
            let width = number(token(&mut head))?;
            let height = number(token(&mut head))?;
            let channels = if matches!(kind, b'3' | b'6') { 3 } else { 1 };
            let maxval = if matches!(kind, b'1' | b'4') {
                1
            } else {
                number(token(&mut head))?
            };
            (width, height, channels, maxval)
        };
        if kind != b'7' {
            if head.starts_with(b"#") {
                head = comment_end(head);
            }
            // Binary rasters can start with whitespace or '#'. Consume only
            // the separator, never scan ahead to find a plausible first pixel.
            let (separator, tail) = head.split_first().ok_or(INVALID)?;
            if !whitespace(separator) {
                return Err(INVALID.into());
            }
            head = tail;
        }
        let pos = data.len().min(MAX_HEADER_BYTES) - head.len();
        let raster = &data[pos..];
        if maxval == 0 || maxval > 65535 {
            return Err(INVALID.into());
        }
        if !matches!(maxval, 1 | 255 | 65535) {
            return Err(Error::Unsupported("Netpbm MAXVAL must be 1, 255 or 65535").into());
        }
        let header = Header {
            width,
            height,
            channels,
            depth: maxval.ilog2() + 1,
        };
        header.check(max_pixels)?;
        let source = Self {
            kind,
            header,
            maxval,
            raster,
        };
        if kind < b'4' {
            source.plain(|_| ())?;
        } else {
            source.binary()?;
        }
        Ok(source)
    }

    pub fn header(&self) -> Header {
        self.header
    }

    pub fn decode(&self, budget: u64) -> Result<Samples, Error> {
        let header = self.header;
        if self.kind < b'4' {
            let count = self.sample_count();
            let capacity = usize::try_from(count)
                .ok()
                .filter(|_| count <= budget / 2)
                .ok_or(Error::Resource("Netpbm raster exceeds the memory budget"))?;
            let mut data = Vec::new();
            data.try_reserve_exact(capacity)
                .map_err(|_| Error::Resource("Netpbm raster allocation"))?;
            // image's plain raster reader does not handle inline comments.
            self.plain(|sample| data.push(sample))
                .map_err(|error| match error {
                    ParseError::Codec(error) => error,
                    ParseError::MultipleImages => INVALID,
                })?;
            return Ok(header.samples(data));
        }

        // Give the library a bounded canonical header and the checked raster.
        // This also avoids header whitespace differences in PAM.
        let (w, h) = (header.width, header.height);
        let maxval = self.maxval;
        let preamble = match self.kind {
            b'4' => format!("P4\n{w} {h}\n"),
            b'5' => format!("P5\n{w} {h}\n{maxval}\n"),
            b'6' => format!("P6\n{w} {h}\n{maxval}\n"),
            _ => {
                let tuple = match header.channels {
                    1 => "GRAYSCALE",
                    2 => "GRAYSCALE_ALPHA",
                    3 => "RGB",
                    _ => "RGB_ALPHA",
                };
                format!(
                    "P7\nWIDTH {w}\nHEIGHT {h}\nDEPTH {}\nMAXVAL {maxval}\nTUPLTYPE {tuple}\nENDHDR\n",
                    header.channels
                )
            }
        };
        let decoder = PnmDecoder::new(preamble.as_bytes().chain(self.raster))
            .map_err(simple::decode_error)?;
        simple::decode(decoder, header, budget)
    }

    fn sample_count(&self) -> u64 {
        self.header.pixels() * self.header.channels as u64
    }

    fn plain(&self, mut sample: impl FnMut(u16)) -> Result<(), ParseError> {
        let mut rest = self.raster;
        let scale = u16::MAX / self.maxval as u16;
        for _ in 0..self.sample_count() {
            let value = if self.kind == b'1' {
                rest = trivia(rest);
                let (&bit, tail) = rest.split_first().ok_or(INVALID)?;
                rest = tail;
                match bit {
                    b'0' => 1,
                    b'1' => 0,
                    _ => return Err(INVALID.into()),
                }
            } else {
                let value = number(token(&mut rest))?;
                if value > self.maxval {
                    return Err(INVALID.into());
                }
                value as u16
            };
            sample(value * scale);
        }
        trailing(trivia(rest))
    }

    fn binary(&self) -> Result<(), ParseError> {
        let len = if self.kind == b'4' {
            u64::from(self.header.width.div_ceil(8)) * u64::from(self.header.height)
        } else {
            self.sample_count() * if self.maxval == 65535 { 2 } else { 1 }
        };
        let len = usize::try_from(len).map_err(|_| Error::Resource("Netpbm raster size"))?;
        let (pixels, rest) = self.raster.split_at_checked(len).ok_or(INVALID)?;
        if self.kind != b'4' && self.maxval == 1 && pixels.iter().any(|&v| v > 1) {
            return Err(INVALID.into());
        }
        trailing(rest)
    }
}

fn trailing(data: &[u8]) -> Result<(), ParseError> {
    if data.is_empty() {
        Ok(())
    } else if sniff(data) {
        Err(ParseError::MultipleImages)
    } else {
        Err(Error::Auxiliary("data after Netpbm raster").into())
    }
}

fn whitespace(byte: &u8) -> bool {
    byte.is_ascii_whitespace() || *byte == b'\x0b'
}

fn comment_end(data: &[u8]) -> &[u8] {
    &data[data
        .iter()
        .position(|&b| matches!(b, b'\n' | b'\r'))
        .unwrap_or(data.len())..]
}

fn trivia(mut data: &[u8]) -> &[u8] {
    loop {
        data = &data[data.iter().take_while(|b| whitespace(b)).count()..];
        if !data.starts_with(b"#") {
            return data;
        }
        data = comment_end(data);
    }
}

fn token<'a>(data: &mut &'a [u8]) -> &'a [u8] {
    *data = trivia(data);
    let len = data
        .iter()
        .take_while(|b| !whitespace(b) && **b != b'#')
        .count();
    let (token, rest) = data.split_at(len);
    *data = rest;
    token
}

fn number(bytes: &[u8]) -> Result<u32, Error> {
    if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
        return Err(INVALID);
    }
    bytes.iter().try_fold(0u32, |value, &byte| {
        value
            .checked_mul(10)
            .and_then(|v| v.checked_add(u32::from(byte - b'0')))
            .ok_or(INVALID)
    })
}

fn pam(data: &mut &[u8]) -> Result<(u32, u32, usize, u32), Error> {
    let line = next_line(data)?;
    if !line.iter().all(whitespace) {
        return Err(INVALID);
    }
    let (mut width, mut height, mut depth, mut maxval, mut tuple) = (None, None, None, None, None);
    loop {
        let mut line = next_line(data)?;
        let field = token(&mut line);
        if field.is_empty() {
            continue;
        }
        if field == b"ENDHDR" {
            if !trivia(line).is_empty() {
                return Err(INVALID);
            }
            break;
        }
        let value = token(&mut line);
        if !trivia(line).is_empty() {
            return Err(INVALID);
        }
        let slot = match field {
            b"WIDTH" => &mut width,
            b"HEIGHT" => &mut height,
            b"DEPTH" => &mut depth,
            b"MAXVAL" => &mut maxval,
            b"TUPLTYPE" if !value.is_empty() && tuple.is_none() => {
                tuple = Some(value);
                continue;
            }
            _ => return Err(INVALID),
        };
        if slot.replace(number(value)?).is_some() {
            return Err(INVALID);
        }
    }

    let (Some(w), Some(h), Some(d), Some(m)) = (width, height, depth, maxval) else {
        return Err(INVALID);
    };
    let channels = match tuple {
        Some(b"BLACKANDWHITE") if m == 1 => 1,
        Some(b"BLACKANDWHITE_ALPHA") if m == 1 => 2,
        Some(b"GRAYSCALE") => 1,
        Some(b"GRAYSCALE_ALPHA") => 2,
        Some(b"RGB") => 3,
        Some(b"RGB_ALPHA") => 4,
        _ => return Err(Error::Unsupported("unsupported or missing PAM tuple type")),
    };
    if d != channels as u32 {
        return Err(INVALID);
    }
    Ok((w, h, channels, m))
}

fn next_line<'a>(data: &mut &'a [u8]) -> Result<&'a [u8], Error> {
    let end = data.iter().position(|&b| b == b'\n').ok_or(INVALID)?;
    let (line, rest) = data.split_at(end);
    *data = &rest[1..];
    Ok(line)
}
