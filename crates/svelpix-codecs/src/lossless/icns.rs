//! ICNS, the macOS icon file.
//!
//! The file is `icns`, its length, then one element per entry: a four-letter
//! type, the element length and the data. All numbers are big-endian and an
//! element length counts its own eight-byte header.
//!
//! [`Icon`] reads any such file strictly and finds the PNG pictures in it,
//! and [`pack`] writes the elements back (ADR 0025). [`encode`] writes a new
//! icon and [`decode`] checks it: which type holds what, and why the two
//! smallest use the old RGB and mask pair, is in ADR 0023.

use std::borrow::Cow;

use super::{
    Block, Error, MetadataEdit,
    png::{self, Png},
};
use crate::resize::{Samples, from8, to8};

const INVALID: Error = Error::Invalid("ICNS");
const MAX_FILE_BYTES: usize = 32 << 20;
const MAX_ENTRIES: usize = 256;
const MAX_PNG_SIDE: u32 = 1024;
const MAX_TOTAL_PIXELS: u64 = 8 << 20;
const MAX_LOCATION_BYTES: usize = 256 << 10;

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const JP2_SIGNATURE: &[u8] = b"\0\0\0\x0cjP  \r\n\x87\n";

/// The table of contents: the type and length of every element after it.
pub const TOC: [u8; 4] = *b"TOC ";

/// The types whose data may be a PNG.
const PNG_TYPES: [[u8; 4]; 17] = [
    *b"icp4", *b"icp5", *b"icp6", *b"ic04", *b"ic05", *b"ic07", *b"ic08", *b"ic09", *b"ic10",
    *b"ic11", *b"ic12", *b"ic13", *b"ic14", *b"icsb", *b"icsB", *b"sb24", *b"SB24",
];

/// The variants (template, selected, dark) that hold an icon of their own.
const NESTED_TYPES: [[u8; 4]; 3] = [*b"sbtp", *b"slct", [0xFD, 0xD9, 0x2F, 0xA8]];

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

/// An icon read from a file.
#[derive(Debug)]
pub struct Icon<'a> {
    entries: Vec<Entry<'a>>,
}

#[derive(Debug, Clone, Copy)]
pub struct Entry<'a> {
    pub kind: [u8; 4],
    pub data: &'a [u8],
    /// The picture of a PNG entry. Every other entry is opaque: its data is
    /// only ever copied.
    pub picture: Option<Png<'a>>,
}

impl<'a> Icon<'a> {
    /// Read `data`, refusing lengths that do not add up to the file, a table
    /// of contents that does not list the elements after it, and PNG
    /// pictures that are damaged, animated, HDR or too large.
    pub fn parse(data: &'a [u8]) -> Result<Self, Error> {
        if data.len() > MAX_FILE_BYTES {
            return Err(Error::Resource("ICNS file exceeds 32 MiB"));
        }
        let elements = elements(data)?;
        if elements.is_empty() {
            return Err(INVALID);
        }
        check_toc(&elements)?;
        let mut pixels = 0;
        let mut entries = Vec::with_capacity(elements.len());
        for (kind, data) in elements {
            let picture = if PNG_TYPES.contains(&kind) && data.starts_with(PNG_SIGNATURE) {
                let png = Png::parse(data)?;
                if png.width > MAX_PNG_SIDE || png.height > MAX_PNG_SIDE {
                    return Err(Error::Resource("ICNS PNG exceeds 1024 by 1024"));
                }
                png.check_icon()?;
                pixels += u64::from(png.width) * u64::from(png.height);
                if pixels > MAX_TOTAL_PIXELS {
                    return Err(Error::Resource(
                        "ICNS exceeds 8 Mi pixels across all PNG entries",
                    ));
                }
                Some(png)
            } else {
                None
            };
            entries.push(Entry {
                kind,
                data,
                picture,
            });
        }
        Ok(Self { entries })
    }

    /// Whether a picture that optimizing rewrites carries a Content
    /// Credential. One inside a variant is copied whole and stays valid.
    pub fn has_credentials(&self) -> bool {
        self.entries
            .iter()
            .any(|entry| entry.picture.is_some_and(|png| png.has_credentials()))
    }

    pub fn entries(&self) -> &[Entry<'a>] {
        &self.entries
    }

    /// The largest PNG picture, the first of equal ones. `None` when every
    /// picture is JPEG 2000 or in an old format.
    pub fn largest(&self) -> Option<Png<'a>> {
        self.entries
            .iter()
            .rev()
            .filter_map(|entry| entry.picture)
            .max_by_key(|png| u64::from(png.width) * u64::from(png.height))
    }

    /// Refuse an icon with a location, or metadata that cannot be checked for
    /// one, in an entry that is copied as it is: a JPEG 2000 picture or the
    /// icon inside a variant. PNG entries are edited instead.
    pub fn check_copied_location(&self, edit: MetadataEdit<'_>) -> Result<(), Error> {
        for entry in self.entries.iter().filter(|entry| entry.picture.is_none()) {
            check_location(entry.kind, entry.data, edit, 1)?;
        }
        Ok(())
    }
}

/// Write `entries` in order. A table of contents, which must come first, is
/// made anew from the entries after it.
pub fn pack(entries: &[([u8; 4], Cow<'_, [u8]>)]) -> Result<Vec<u8>, Error> {
    const TOO_LARGE: Error = Error::Resource("ICNS output exceeds 32 MiB");
    if entries.is_empty() || entries.len() > MAX_ENTRIES {
        return Err(INVALID);
    }
    let toc = (entries[0].0 == TOC).then(|| {
        entries[1..]
            .iter()
            .flat_map(|(kind, data)| {
                let length = u32::try_from(data.len() + 8).unwrap_or(u32::MAX);
                kind.iter().copied().chain(length.to_be_bytes())
            })
            .collect::<Vec<u8>>()
    });
    let mut out = b"icns\0\0\0\0".to_vec();
    for (index, (kind, data)) in entries.iter().enumerate() {
        let data = match &toc {
            Some(toc) if index == 0 => toc.as_slice(),
            _ => data.as_ref(),
        };
        if out.len().saturating_add(data.len() + 8) > MAX_FILE_BYTES {
            return Err(TOO_LARGE);
        }
        element(&mut out, *kind, data)?;
    }
    set_length(&mut out)?;
    Ok(out)
}

fn set_length(out: &mut [u8]) -> Result<(), Error> {
    let length = u32::try_from(out.len()).map_err(|_| INVALID)?;
    out[4..8].copy_from_slice(&length.to_be_bytes());
    Ok(())
}

/// A table of contents may only come first and has to list the type of every
/// element after it. Its lengths are written anew with the file.
fn check_toc(elements: &[Element<'_>]) -> Result<(), Error> {
    const WRONG: Error = Error::Layout("ICNS table of contents does not match the file");
    if elements[1..].iter().any(|(kind, _)| *kind == TOC) {
        return Err(WRONG);
    }
    let Some((&(kind, toc), rest)) = elements.split_first() else {
        return Ok(());
    };
    if kind != TOC {
        return Ok(());
    }
    let (listed, remainder) = toc.as_chunks::<8>();
    if !remainder.is_empty()
        || listed.len() != rest.len()
        || listed.iter().zip(rest).any(|(a, b)| a[..4] != b.0)
    {
        return Err(WRONG);
    }
    Ok(())
}

fn check_location(
    kind: [u8; 4],
    data: &[u8],
    edit: MetadataEdit<'_>,
    depth: u8,
) -> Result<(), Error> {
    const HELD: Error = Error::Layout("a location in an ICNS entry that is copied unchanged");
    const UNKNOWN: Error = Error::Layout("an ICNS entry cannot be checked for a location");
    if data.starts_with(PNG_SIGNATURE) {
        let png = Png::parse(data).map_err(|_| UNKNOWN)?;
        if png.edit_icon_location(edit)?.is_some() {
            return Err(HELD);
        }
    } else if data.starts_with(JP2_SIGNATURE) {
        check_jp2_location(data, edit)?;
    } else if data.starts_with(b"icns") || NESTED_TYPES.contains(&kind) {
        if depth == 0 {
            return Err(UNKNOWN);
        }
        // A variant holds a whole file or only its elements.
        let nested = if data.starts_with(b"icns") {
            elements(data)
        } else {
            split(data)
        }
        .map_err(|_| UNKNOWN)?;
        for (kind, data) in nested {
            check_location(kind, data, edit, depth - 1)?;
        }
    }
    Ok(())
}

/// Read the top-level boxes of a JPEG 2000 file for metadata that can name a
/// location. Nothing is decoded.
fn check_jp2_location(mut data: &[u8], edit: MetadataEdit<'_>) -> Result<(), Error> {
    const UNKNOWN: Error = Error::Layout("a JPEG 2000 entry cannot be checked for a location");
    const HELD: Error = Error::Layout("a location in a JPEG 2000 entry cannot be removed");
    const XMP_UUID: &[u8] = b"\xbe\x7a\xcf\xcb\x97\xa9\x42\xe8\x9c\x71\x99\x94\x91\xe3\xaf\xac";
    const EXIF_UUID: &[u8] = b"JpgTiffExif->JP2";
    while !data.is_empty() {
        let header = data.first_chunk::<8>().ok_or(UNKNOWN)?;
        let (start, length) = match be32(header) {
            0 => (8, data.len()),
            1 => {
                let long = data.get(8..16).ok_or(UNKNOWN)?;
                let long = long.try_into().map(u64::from_be_bytes);
                let long = long.map_err(|_| UNKNOWN)?;
                (16, usize::try_from(long).map_err(|_| UNKNOWN)?)
            }
            length => (8, length),
        };
        let body = data.get(start..length).ok_or(UNKNOWN)?;
        let found = match &header[4..] {
            b"xml " => Some((Block::Xmp, body)),
            b"uuid" => {
                let (id, body) = body.split_at_checked(16).ok_or(UNKNOWN)?;
                match id {
                    XMP_UUID => Some((Block::Xmp, body)),
                    EXIF_UUID => Some((Block::Exif, super::bare_exif(body))),
                    _ => return Err(UNKNOWN),
                }
            }
            // Associated labels, as GeoJP2 and GMLJP2 use.
            b"asoc" => return Err(UNKNOWN),
            _ => None,
        };
        if let Some((block, body)) = found {
            if body.len() > MAX_LOCATION_BYTES {
                return Err(Error::Resource("ICNS location metadata exceeds limits"));
            }
            if edit(block, &mut body.to_vec()).map_err(Error::Layout)? {
                return Err(HELD);
            }
        }
        data = &data[length..];
    }
    Ok(())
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
    set_length(&mut out)?;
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
    if !sniff(data) {
        return Err(INVALID);
    }
    let length = be32(&header[4..]);
    if length > data.len() {
        return Err(INVALID);
    }
    if length < data.len() {
        return Err(Error::Auxiliary("data after the end of the ICNS file"));
    }
    split(&data[8..])
}

/// Split a run of elements that must fill `rest` exactly.
fn split(mut rest: &[u8]) -> Result<Vec<Element<'_>>, Error> {
    let mut elements = Vec::new();
    while !rest.is_empty() {
        let header = rest.first_chunk::<8>().ok_or(INVALID)?;
        let length = be32(&header[4..]);
        if length < 8 || length > rest.len() {
            return Err(INVALID);
        }
        if elements.len() == MAX_ENTRIES {
            return Err(Error::Resource("ICNS has more than 256 entries"));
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
        run_length(&channel(square, index), &mut out);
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
fn run_length(channel: &[u8], out: &mut Vec<u8>) {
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
                run_length(&channel, &mut packed);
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
