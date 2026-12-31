//! ICNS, the macOS icon file: the entry types Svelpix writes, and a reader
//! for exactly those, which checks a new icon.
//!
//! The file is `icns`, its length, then one element per entry: a four-letter
//! type, the element length and the data. Which type holds what, and why the
//! two smallest use the old RGB and mask pair, is in ADR 0023.

use super::{
    Error,
    png::{self, Png},
};
use crate::resize::{Samples, from8, to8};

const INVALID: Error = Error::Invalid("ICNS");

/// One entry that shows a picture: its type, the side in pixels and, for an
/// RGB entry, the type of the mask that carries its transparency. The others
/// hold a PNG.
type Slot = ([u8; 4], u32, Option<[u8; 4]>);

/// The entries in file order. The `@2x` ones are for Retina screens: `ic11` is
/// 16@2x, `ic12` 32@2x, `ic13` 128@2x, `ic14` 256@2x and `ic10` 512@2x.
const SLOTS: [Slot; 10] = [
    (*b"is32", 16, Some(*b"s8mk")),
    (*b"ic11", 32, None),
    (*b"il32", 32, Some(*b"l8mk")),
    (*b"ic12", 64, None),
    (*b"ic07", 128, None),
    (*b"ic13", 256, None),
    (*b"ic08", 256, None),
    (*b"ic14", 512, None),
    (*b"ic09", 512, None),
    (*b"ic10", 1024, None),
];

/// Every side in pixels an entry can have, largest first.
pub const SIDES: [u16; 7] = [1024, 512, 256, 128, 64, 32, 16];

/// Whether `data` starts like an ICNS file.
pub fn sniff(data: &[u8]) -> bool {
    data.starts_with(b"icns")
}

/// Write an icon from square 8-bit RGBA pictures with sides from [`SIDES`].
/// Each picture is encoded once and goes into every entry of its size; the
/// format has no way for two entries to share the bytes.
pub fn encode(squares: &[Samples], level: u8) -> Result<Vec<u8>, Error> {
    for square in squares {
        check(square)?;
    }
    let mut out = b"icns\0\0\0\0".to_vec();
    let mut pngs: Vec<(u32, Vec<u8>)> = Vec::new();
    for (kind, side, mask) in SLOTS {
        let Some(square) = squares.iter().find(|square| square.width == side) else {
            continue;
        };
        if let Some(mask) = mask {
            element(&mut out, kind, &rgb(square))?;
            let alpha: Vec<u8> = channel(square, 3);
            element(&mut out, mask, &alpha)?;
            continue;
        }
        if !pngs.iter().any(|(of, _)| *of == side) {
            pngs.push((side, png::encode_icon(square, level, [0; 9])?));
        }
        let (_, bytes) = pngs.iter().find(|(of, _)| *of == side).ok_or(INVALID)?;
        element(&mut out, kind, bytes)?;
    }
    if out.len() == 8 {
        return Err(INVALID);
    }
    let length = u32::try_from(out.len()).map_err(|_| INVALID)?;
    out[4..8].copy_from_slice(&length.to_be_bytes());
    Ok(out)
}

/// The pictures of a file written by [`encode`], by entry type, in file order.
/// Any other type, order of mask and picture, or size is refused.
pub fn decode(data: &[u8], budget: u64) -> Result<Vec<([u8; 4], Samples)>, Error> {
    let mut elements = elements(data)?.into_iter();
    let mut pictures = Vec::with_capacity(SLOTS.len());
    while let Some((kind, bytes)) = elements.next() {
        let &(_, side, mask) = SLOTS.iter().find(|slot| slot.0 == kind).ok_or(INVALID)?;
        let samples = if let Some(mask) = mask {
            let (next, alpha) = elements.next().ok_or(INVALID)?;
            if next != mask {
                return Err(INVALID);
            }
            from_rgb(side, bytes, alpha)?
        } else {
            let png = Png::parse(bytes)?;
            if (png.width, png.height) != (side, side) {
                return Err(INVALID);
            }
            png.samples(budget)?.0
        };
        pictures.push((kind, samples));
    }
    Ok(pictures)
}

/// An element's type and data.
type Element<'a> = ([u8; 4], &'a [u8]);

/// The elements after the header, whose length must be the file's.
fn elements(data: &[u8]) -> Result<Vec<Element<'_>>, Error> {
    let header = data.first_chunk::<8>().ok_or(INVALID)?;
    if !sniff(data) || be32(&header[4..]) != data.len() {
        return Err(INVALID);
    }
    let mut rest = &data[8..];
    let mut elements = Vec::with_capacity(SLOTS.len() + 2);
    while !rest.is_empty() {
        let header = rest.first_chunk::<8>().ok_or(INVALID)?;
        let length = be32(&header[4..]);
        if length < 8 || length > rest.len() || elements.len() > SLOTS.len() + 1 {
            return Err(INVALID);
        }
        let kind = [header[0], header[1], header[2], header[3]];
        elements.push((kind, &rest[8..length]));
        rest = &rest[length..];
    }
    Ok(elements)
}

fn be32(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .take(4)
        .fold(0, |value, &byte| (value << 8) | usize::from(byte))
}

fn element(out: &mut Vec<u8>, kind: [u8; 4], data: &[u8]) -> Result<(), Error> {
    let length = u32::try_from(data.len() + 8).map_err(|_| INVALID)?;
    out.extend_from_slice(&kind);
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(data);
    Ok(())
}

fn check(square: &Samples) -> Result<(), Error> {
    let side = square.width;
    if !SIDES.iter().any(|&of| u32::from(of) == side)
        || square.height != side
        || square.channels != 4
        || !square.alpha
        || square.data.len() != (side * side * 4) as usize
    {
        return Err(INVALID);
    }
    Ok(())
}

fn channel(square: &Samples, index: usize) -> Vec<u8> {
    square
        .data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|pixel| to8(pixel[index]))
        .collect()
}

/// The data of an `is32` or `il32` entry: red, green and blue, each run-length
/// coded on its own.
fn rgb(square: &Samples) -> Vec<u8> {
    let pixels = square.data.len() / 4;
    let mut out = Vec::new();
    for index in 0..3 {
        pack(&channel(square, index), &mut out);
    }
    // Some macOS versions on Apple silicon ignore the last value of the coded
    // data, so a zero byte follows it.
    out.push(0);
    // Data of exactly three or four bytes a pixel reads as uncompressed.
    while out.len() == pixels * 3 || out.len() == pixels * 4 {
        out.push(0);
    }
    out
}

/// A lead byte below 128 copies that many bytes plus one; from 128 it repeats
/// the next byte, 3 to 130 times.
fn pack(channel: &[u8], out: &mut Vec<u8>) {
    let literal = |bytes: &[u8], out: &mut Vec<u8>| {
        for chunk in bytes.chunks(128) {
            out.push((chunk.len() - 1) as u8);
            out.extend_from_slice(chunk);
        }
    };
    let (mut at, mut kept) = (0, 0);
    while at < channel.len() {
        let run = channel[at..]
            .iter()
            .take(130)
            .take_while(|&&byte| byte == channel[at])
            .count();
        if run >= 3 {
            literal(&channel[kept..at], out);
            out.extend([(run + 125) as u8, channel[at]]);
            kept = at + run;
        }
        at += run;
    }
    literal(&channel[kept..], out);
}

/// Read one channel of `len` values and advance past it.
fn unpack(data: &mut &[u8], len: usize) -> Result<Vec<u8>, Error> {
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        let (&lead, rest) = data.split_first().ok_or(INVALID)?;
        if lead < 128 {
            let (bytes, rest) = rest
                .split_at_checked(usize::from(lead) + 1)
                .ok_or(INVALID)?;
            out.extend_from_slice(bytes);
            *data = rest;
        } else {
            let (&byte, rest) = rest.split_first().ok_or(INVALID)?;
            out.resize(out.len() + usize::from(lead) - 125, byte);
            *data = rest;
        }
    }
    if out.len() != len {
        return Err(INVALID);
    }
    Ok(out)
}

fn from_rgb(side: u32, mut data: &[u8], alpha: &[u8]) -> Result<Samples, Error> {
    let pixels = (side * side) as usize;
    if alpha.len() != pixels {
        return Err(INVALID);
    }
    let red = unpack(&mut data, pixels)?;
    let green = unpack(&mut data, pixels)?;
    let blue = unpack(&mut data, pixels)?;
    if data.iter().any(|&byte| byte != 0) {
        return Err(INVALID);
    }
    let values = (0..pixels)
        .flat_map(|at| [red[at], green[at], blue[at], alpha[at]].map(from8))
        .collect();
    Ok(Samples {
        width: side,
        height: side,
        channels: 4,
        alpha: true,
        data: values,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_and_literals_round_trip_at_their_limits() {
        for len in [1, 2, 3, 127, 128, 129, 130, 131, 132, 133, 260, 261] {
            for channel in [
                vec![7; len],
                (0..len).map(|at| at as u8).collect::<Vec<_>>(),
                (0..len).map(|at| (at / 2) as u8).collect(),
            ] {
                let mut packed = Vec::new();
                pack(&channel, &mut packed);
                let mut rest = packed.as_slice();
                assert_eq!(unpack(&mut rest, len).expect("unpack"), channel, "{len}");
                assert!(rest.is_empty());
            }
        }
    }

    #[test]
    fn coded_colour_never_has_the_size_of_uncompressed_colour() {
        // 768 bytes is what 16 by 16 uncompressed colour would take.
        for distinct in 0..=256_u32 {
            let data = (0..256)
                .flat_map(|at| {
                    let value = if at < distinct { at as u8 } else { 0 };
                    [value, value, value, 255].map(from8)
                })
                .collect();
            let square = Samples {
                width: 16,
                height: 16,
                channels: 4,
                alpha: true,
                data,
            };
            let coded = rgb(&square);
            assert!(![768, 1024].contains(&coded.len()), "{distinct}");
            assert_eq!(coded.last(), Some(&0));
        }
    }
}
