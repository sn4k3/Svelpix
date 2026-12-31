//! Strict, single-image QOI decoding.

use std::io::Read;

use image::codecs::qoi::QoiDecoder;

use super::Error;
use super::simple::{self, Header};
use crate::Samples;

const END: &[u8; 8] = b"\0\0\0\0\0\0\0\x01";
const INVALID: Error = Error::Invalid("QOI");

/// Whether `data` starts with the QOI magic.
pub fn sniff(data: &[u8]) -> bool {
    data.starts_with(b"qoif")
}

#[derive(Debug)]
pub struct Source<'a> {
    header: Header,
    data: &'a [u8],
}

impl<'a> Source<'a> {
    pub fn parse(data: &'a [u8], max_pixels: u64) -> Result<Self, Error> {
        let Some(
            [
                b'q',
                b'o',
                b'i',
                b'f',
                w0,
                w1,
                w2,
                w3,
                h0,
                h1,
                h2,
                h3,
                channels,
                space,
            ],
        ) = data.first_chunk::<14>().copied()
        else {
            return Err(INVALID);
        };
        if !matches!(channels, 3 | 4) || space > 1 {
            return Err(INVALID);
        }
        let header = Header {
            width: u32::from_be_bytes([w0, w1, w2, w3]),
            height: u32::from_be_bytes([h0, h1, h2, h3]),
            channels: usize::from(channels),
            depth: 8,
        };
        header.check(max_pixels)?;
        let remaining = check_chunks(&data[14..], header.pixels(), channels)?;
        if !remaining.starts_with(END) {
            return Err(INVALID);
        }
        if remaining.len() != END.len() {
            return Err(Error::Auxiliary("data after QOI end marker"));
        }
        if space == 1 {
            // Not a colour profile problem: no profile or setting makes these
            // values sRGB, so the file is not converted at all.
            return Err(Error::Unsupported("QOI declares linear color channels"));
        }
        Ok(Self { header, data })
    }

    pub fn header(&self) -> Header {
        self.header
    }

    pub fn decode(&self, budget: u64) -> Result<Samples, Error> {
        let mut prefix = [0; 19];
        let (prefix, rest) = if matches!(self.data[14], 0xc0..=0xfd) {
            // The upstream decoder does not cache a RUN's pixel. Seed the
            // cache for the initial opaque black with one equivalent RGB op.
            prefix[..14].copy_from_slice(&self.data[..14]);
            prefix[14] = 0xfe;
            prefix[18] = self.data[14].saturating_sub(1);
            let len = if self.data[14] == 0xc0 { 18 } else { 19 };
            (&prefix[..len], &self.data[15..])
        } else {
            (&self.data[..0], self.data)
        };
        let decoder = QoiDecoder::new(prefix.chain(rest)).map_err(simple::decode_error)?;
        simple::decode(decoder, self.header, budget)
    }
}

fn check_chunks(mut data: &[u8], mut left: u64, channels: u8) -> Result<&[u8], Error> {
    let mut pixel = [0, 0, 0, 255u8];
    let mut index = [[0; 4]; 64];
    while left != 0 {
        let (&op, rest) = data.split_first().ok_or(INVALID)?;
        data = rest;
        if let 0xc0..=0xfd = op {
            left = left.checked_sub(u64::from(op & 63) + 1).ok_or(INVALID)?;
        } else {
            left -= 1;
            match op {
                0xfe => {
                    let (rgb, rest) = data.split_first_chunk::<3>().ok_or(INVALID)?;
                    pixel[..3].copy_from_slice(rgb);
                    data = rest;
                }
                0xff => {
                    let (rgba, rest) = data.split_first_chunk::<4>().ok_or(INVALID)?;
                    if channels == 3 {
                        return Err(Error::Unsupported("RGBA opcode in a three-channel QOI"));
                    }
                    pixel = *rgba;
                    data = rest;
                }
                0x00..=0x3f => {
                    pixel = index[usize::from(op)];
                    // A zero-initialized slot other than zero cannot have been
                    // written by a QOI encoder. Its use can desynchronize caches.
                    if hash(pixel) != usize::from(op) {
                        return Err(INVALID);
                    }
                }
                0x40..=0x7f => {
                    for (sample, shift) in pixel[..3].iter_mut().zip([4, 2, 0]) {
                        *sample = sample.wrapping_add(((op >> shift) & 3).wrapping_sub(2));
                    }
                }
                _ => {
                    let (&delta, rest) = data.split_first().ok_or(INVALID)?;
                    let green = (op & 63).wrapping_sub(32);
                    for (sample, extra) in pixel[..3].iter_mut().zip([delta >> 4, 8, delta & 15]) {
                        *sample = sample
                            .wrapping_add(green)
                            .wrapping_add(extra.wrapping_sub(8));
                    }
                    data = rest;
                }
            }
        }
        if channels == 3 && pixel[3] != 255 {
            return Err(Error::Unsupported("undeclared alpha in QOI"));
        }
        index[hash(pixel)] = pixel;
    }
    Ok(data)
}

fn hash([r, g, b, a]: [u8; 4]) -> usize {
    (usize::from(r) * 3 + usize::from(g) * 5 + usize::from(b) * 7 + usize::from(a) * 11) & 63
}
