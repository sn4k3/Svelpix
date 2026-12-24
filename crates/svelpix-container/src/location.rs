//! Remove where a photo was taken and keep every other piece of metadata.
//!
//! Each edit keeps the block's length: removed values become zeros (EXIF,
//! IPTC, video) or spaces (XMP). Offsets inside EXIF maker notes, the MPF
//! index of a gain map and the directory of a Motion Photo therefore stay
//! valid, and the result faces the same strict layout checks as any source.
//!
//! What counts as location:
//!
//! - EXIF: the GPS directory,
//! - XMP: GPS and coordinate properties, and the city, state, country and
//!   location fields of Photoshop and IPTC, whatever their prefix,
//! - IPTC: city, sublocation, state, country and content location,
//! - Motion Photo video: the `©xyz` and `loci` atoms.
//!
//! Captions, keywords and a manufacturer's private maker notes are not
//! interpreted. A block that cannot be read reliably is an error, never a
//! silent pass: the caller must skip the file.

use std::ops::Range;

use thiserror::Error;

use crate::jpeg::{self, JpegInventory, SegmentKind};

const TAG_EXIF_IFD: u16 = 0x8769;
const TAG_GPS_IFD: u16 = 0x8825;
const TAG_XMP: u16 = 700;
const TAG_IPTC: u16 = 33723;
const TAG_PHOTOSHOP: u16 = 34377;
const MAX_IFD_ENTRIES: usize = 4096;
const MAX_IFDS: usize = 64;
const MAX_DEPTH: usize = 256;
const MAX_BOXES: usize = 10_000;
/// Photoshop resources: IPTC, EXIF (two forms) and XMP.
const IRB_IPTC: u16 = 0x0404;
const IRB_EXIF: [u16; 2] = [0x0422, 0x0423];
const IRB_XMP: u16 = 0x0424;
const PHOTOSHOP_ID: &[u8] = b"Photoshop 3.0\0";
const XMP_UUID: [u8; 16] = [
    0xBE, 0x7A, 0xCF, 0xCB, 0x97, 0xA9, 0x42, 0xE8, 0x9C, 0x71, 0x99, 0x94, 0x91, 0xE3, 0xAF, 0xAC,
];

/// The block may hold a location that cannot be removed reliably.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("location cannot be removed safely: {0}")]
pub struct LocationError(pub &'static str);

type Edited = Result<bool, LocationError>;
type Edit = fn(&mut [u8]) -> Edited;

// ---------------------------------------------------------------- EXIF/TIFF

struct Tiff<'a> {
    data: &'a mut [u8],
    little: bool,
}

#[derive(Clone, Copy)]
struct Entry {
    at: usize,
    tag: u16,
    /// Bytes of the value, when its type is known.
    size: Option<usize>,
}

impl Tiff<'_> {
    fn u16(&self, at: usize) -> Option<u16> {
        let b = *self.data.get(at..)?.first_chunk::<2>()?;
        Some(if self.little {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        })
    }

    fn u32(&self, at: usize) -> Option<usize> {
        let b = *self.data.get(at..)?.first_chunk::<4>()?;
        usize::try_from(if self.little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        })
        .ok()
    }

    /// Entries of the directory at `ifd`, with its whole table in range.
    fn entries(&self, ifd: usize) -> Option<Vec<Entry>> {
        let count = usize::from(self.u16(ifd)?);
        if ifd < 8 || count > MAX_IFD_ENTRIES {
            return None;
        }
        self.data.get(self.table(ifd, count))?;
        (0..count)
            .map(|i| {
                let at = ifd + 2 + i * 12;
                let unit = match self.u16(at + 2)? {
                    1 | 2 | 6 | 7 => Some(1),
                    3 | 8 => Some(2),
                    4 | 9 | 11 | 13 => Some(4),
                    5 | 10 | 12 => Some(8),
                    _ => None,
                };
                let count = self.u32(at + 4)?;
                Some(Entry {
                    at,
                    tag: self.u16(at)?,
                    size: unit.and_then(|unit| count.checked_mul(unit)),
                })
            })
            .collect()
    }

    fn table(&self, ifd: usize, count: usize) -> Range<usize> {
        ifd..ifd + 2 + count * 12
    }

    /// Where an entry's value is stored, when that is inside the block.
    fn value(&self, entry: Entry) -> Option<Range<usize>> {
        let size = entry.size?;
        let start = if size <= 4 {
            entry.at + 8
        } else {
            self.u32(entry.at + 8)?
        };
        let range = start..start.checked_add(size)?;
        self.data.get(range.clone())?;
        Some(range)
    }

    /// Drop the entry at `index`: later ones and the link to the next
    /// directory move up, and the freed bytes are cleared.
    fn remove_entry(&mut self, ifd: usize, index: usize, count: usize) {
        let entry = ifd + 2 + index * 12;
        let end = (ifd + 2 + count * 12 + 4).min(self.data.len());
        self.data.copy_within(entry + 12..end, entry);
        self.data[end - 12..end].fill(0);
        let count = u16::try_from(count - 1).unwrap_or(0);
        self.data[ifd..ifd + 2].copy_from_slice(&if self.little {
            count.to_le_bytes()
        } else {
            count.to_be_bytes()
        });
    }
}

/// Remove the location from a TIFF structure: an EXIF block (after any
/// `Exif\0\0` identifier) or a whole classic TIFF file.
pub fn exif(data: &mut [u8]) -> Edited {
    const BAD: LocationError = LocationError("unreadable EXIF");
    if data.is_empty() {
        return Ok(false);
    }
    let little = match data.get(..4) {
        Some(b"II*\0") => true,
        Some(b"MM\0*") => false,
        _ => return Err(BAD),
    };
    let mut tiff = Tiff { data, little };
    let mut changed = false;
    // The main chain, then the EXIF directories hanging from it.
    let mut pending = vec![tiff.u32(4).ok_or(BAD)?];
    let mut ifds: Vec<usize> = Vec::new();
    while let Some(ifd) = pending.pop() {
        if ifd == 0 || ifds.contains(&ifd) {
            continue;
        }
        if ifds.len() >= MAX_IFDS {
            return Err(BAD);
        }
        let Some(entries) = tiff.entries(ifd) else {
            // No reader gets anything from a later directory that is cut
            // off, but without the first one nothing here is certain.
            if ifds.is_empty() {
                return Err(BAD);
            }
            continue;
        };
        ifds.push(ifd);
        // A last directory may end the block without its closing link.
        pending.extend(tiff.u32(ifd + 2 + entries.len() * 12));
        for entry in entries {
            if entry.tag == TAG_EXIF_IFD {
                pending.extend(tiff.u32(entry.at + 8));
            }
        }
    }
    for &ifd in &ifds {
        while let Some((index, entry, count)) = tiff.entries(ifd).and_then(|entries| {
            let index = entries.iter().position(|e| e.tag == TAG_GPS_IFD)?;
            Some((index, entries[index], entries.len()))
        }) {
            let gps = tiff.u32(entry.at + 8).ok_or(BAD)?;
            if let Some(entries) = tiff.entries(gps) {
                let mut clear = vec![tiff.table(gps, entries.len())];
                clear.extend(entries.iter().filter_map(|&e| tiff.value(e)));
                // Never clear bytes another directory uses.
                let mut kept = Vec::new();
                kept.push(0..8);
                for &other in &ifds {
                    let entries = tiff.entries(other).ok_or(BAD)?;
                    kept.push(tiff.table(other, entries.len()));
                    kept.extend(
                        entries
                            .iter()
                            .filter(|e| e.tag != TAG_GPS_IFD)
                            .filter_map(|&e| tiff.value(e)),
                    );
                }
                let shared = |a: &Range<usize>| {
                    kept.iter()
                        .any(|b| !b.is_empty() && a.start < b.end && b.start < a.end)
                };
                if clear.iter().any(shared) {
                    return Err(LocationError("GPS data overlaps other EXIF data"));
                }
                for range in clear {
                    tiff.data[range].fill(0);
                }
            }
            tiff.remove_entry(ifd, index, count);
            changed = true;
        }
        for entry in tiff.entries(ifd).ok_or(BAD)? {
            let edit: fn(&mut [u8]) -> Edited = match entry.tag {
                TAG_XMP => xmp,
                TAG_IPTC => iptc,
                TAG_PHOTOSHOP => photoshop,
                _ => continue,
            };
            let range = tiff.value(entry).ok_or(BAD)?;
            changed |= edit(&mut tiff.data[range])?;
        }
    }
    Ok(changed)
}

// --------------------------------------------------------------------- XMP

/// Whether the property `prefix:local` says where the photo was taken.
fn is_location(name: &[u8]) -> bool {
    let (prefix, local) = match name.iter().position(|&b| b == b':') {
        Some(colon) => (&name[..colon], &name[colon + 1..]),
        None => (&name[..0], name),
    };
    if prefix == b"xmlns" {
        return false;
    }
    let local = local.to_ascii_lowercase();
    let contains = |part: &[u8]| local.windows(part.len()).any(|w| w == part);
    local.starts_with(b"gps")
        || contains(b"latitude")
        || contains(b"longitude")
        || contains(b"longtitude") // DJI's own spelling
        || contains(b"altitude")
        || matches!(
            local.as_slice(),
            b"lat"
                | b"long"
                | b"lon"
                | b"city"
                | b"state"
                | b"country"
                | b"countrycode"
                | b"countryname"
                | b"provincestate"
                | b"worldregion"
                | b"location"
                | b"locationname"
                | b"locationcreated"
                | b"locationshown"
                | b"sublocation"
        )
}

fn find(data: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    data.get(from..)?
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|i| from + i)
}

/// Remove the location from an XMP packet. The packet is only tokenized: no
/// entities, no external resources, no DTDs.
pub fn xmp(data: &mut [u8]) -> Edited {
    const BAD: LocationError = LocationError("unreadable XMP");
    if data.windows(2).any(|w| w == b"<\0" || w == b"\0<") {
        return Err(LocationError("XMP is not UTF-8"));
    }
    let mut clear: Vec<Range<usize>> = Vec::new();
    // Start of every open element's name; the depth and start of the
    // location element being removed.
    let mut open: Vec<Range<usize>> = Vec::new();
    let mut removing: Option<(usize, usize)> = None;
    let mut pos = 0;
    while let Some(start) = find(data, pos, b"<") {
        let rest = &data[start..];
        let skipped = if rest.starts_with(b"<!--") {
            Some(find(data, start + 4, b"-->").ok_or(BAD)? + 3)
        } else if rest.starts_with(b"<![CDATA[") {
            Some(find(data, start + 9, b"]]>").ok_or(BAD)? + 3)
        } else if rest.starts_with(b"<?") {
            Some(find(data, start + 2, b"?>").ok_or(BAD)? + 2)
        } else if rest.starts_with(b"<!") {
            return Err(BAD);
        } else {
            None
        };
        if let Some(end) = skipped {
            pos = end;
            continue;
        }
        let closing = rest.get(1) == Some(&b'/');
        let name_start = start + 1 + usize::from(closing);
        let is_name = |b: &u8| !b.is_ascii_whitespace() && !matches!(b, b'/' | b'>' | b'=' | b'<');
        let name_len = data[name_start..].iter().take_while(|b| is_name(b)).count();
        let name = name_start..name_start + name_len;
        if name.is_empty() {
            return Err(BAD);
        }
        // Attributes, up to the end of the tag.
        let mut at = name.end;
        let mut empty = false;
        loop {
            let gap = at;
            while data.get(at).is_some_and(u8::is_ascii_whitespace) {
                at += 1;
            }
            match data.get(at).ok_or(BAD)? {
                b'>' => break,
                b'/' if data.get(at + 1) == Some(&b'>') && !closing => {
                    empty = true;
                    at += 1;
                    break;
                }
                _ if closing || gap == at => return Err(BAD),
                _ => {}
            }
            let attribute = at;
            at += data[at..].iter().take_while(|b| is_name(b)).count();
            let attribute_name = attribute..at;
            while data.get(at).is_some_and(u8::is_ascii_whitespace) {
                at += 1;
            }
            if attribute_name.is_empty() || data.get(at) != Some(&b'=') {
                return Err(BAD);
            }
            at += 1;
            while data.get(at).is_some_and(u8::is_ascii_whitespace) {
                at += 1;
            }
            let quote = *data
                .get(at)
                .filter(|b| matches!(b, b'"' | b'\''))
                .ok_or(BAD)?;
            at = find(data, at + 1, &[quote]).ok_or(BAD)? + 1;
            if removing.is_none() && is_location(&data[attribute_name]) {
                clear.push(attribute..at);
            }
        }
        let end = at + 1;
        if closing {
            let opened = open.pop().ok_or(BAD)?;
            if data[opened] != data[name] {
                return Err(BAD);
            }
            if let Some((depth, from)) = removing
                && depth == open.len()
            {
                clear.push(from..end);
                removing = None;
            }
        } else {
            let location = removing.is_none() && is_location(&data[name.clone()]);
            if empty {
                if location {
                    clear.push(start..end);
                }
            } else {
                if location {
                    removing = Some((open.len(), start));
                }
                if open.len() >= MAX_DEPTH {
                    return Err(BAD);
                }
                open.push(name);
            }
        }
        pos = end;
    }
    if !open.is_empty() {
        return Err(BAD);
    }
    for range in &clear {
        data[range.clone()].fill(b' ');
    }
    Ok(!clear.is_empty())
}

// -------------------------------------------------------------------- IPTC

/// Remove the location from bare IPTC-IIM records. Later records move up and
/// zeros, which readers take as the end, fill the space.
pub fn iptc(data: &mut [u8]) -> Edited {
    const BAD: LocationError = LocationError("unreadable IPTC");
    let mut kept = Vec::with_capacity(data.len());
    let mut pos = 0;
    while pos < data.len() {
        if data[pos..].iter().all(|&b| b == 0) {
            break;
        }
        let Some(&[0x1C, record, dataset, high, low]) = data[pos..].first_chunk::<5>() else {
            return Err(BAD);
        };
        let size = usize::from(u16::from_be_bytes([high, low]));
        // The top bit marks an extended length, used only for huge values.
        let end = pos + 5 + size;
        if high & 0x80 != 0 || end > data.len() {
            return Err(BAD);
        }
        // Content location code and name, city, sublocation, state, country
        // code and country.
        if !(record == 2 && matches!(dataset, 26 | 27 | 90 | 92 | 95 | 100 | 101)) {
            kept.extend_from_slice(&data[pos..end]);
        }
        pos = end;
    }
    if kept.len() == pos {
        return Ok(false);
    }
    data[..kept.len()].copy_from_slice(&kept);
    data[kept.len()..pos].fill(0);
    Ok(true)
}

/// Remove the location from Photoshop image resources (`8BIM` blocks).
pub fn photoshop(data: &mut [u8]) -> Edited {
    const BAD: LocationError = LocationError("unreadable Photoshop resources");
    let mut changed = false;
    let mut pos = 0;
    while pos < data.len() {
        let rest = &data[pos..];
        if rest.iter().all(|&b| b == 0) {
            break;
        }
        if !matches!(
            rest.get(..4),
            Some(b"8BIM" | b"MeSa" | b"PHUT" | b"AgHg" | b"DCSR")
        ) {
            return Err(BAD);
        }
        let (Some(id), Some(&name)) = (rest[4..].first_chunk::<2>(), rest.get(6)) else {
            return Err(BAD);
        };
        let id = u16::from_be_bytes(*id);
        // The name, with its length byte, is padded to an even size.
        let head = 6 + (usize::from(name) + 2) / 2 * 2;
        let size = rest
            .get(head..)
            .and_then(|r| r.first_chunk::<4>())
            .and_then(|b| usize::try_from(u32::from_be_bytes(*b)).ok())
            .ok_or(BAD)?;
        let start = pos + head + 4;
        let end = start
            .checked_add(size)
            .filter(|&end| end <= data.len())
            .ok_or(BAD)?;
        let block = &mut data[start..end];
        changed |= match id {
            IRB_IPTC => iptc(block)?,
            IRB_XMP => xmp(block)?,
            _ if IRB_EXIF.contains(&id) => exif(block)?,
            _ => false,
        };
        pos = end + size % 2;
    }
    Ok(changed)
}

// ------------------------------------------------------------------- Video

/// Remove the location from the MP4 or QuickTime video of a Motion Photo.
fn video(data: &mut [u8], depth: usize, boxes: &mut usize) -> Edited {
    const BAD: LocationError = LocationError("unreadable video");
    let mut changed = false;
    let mut pos = 0;
    while pos < data.len() {
        // QuickTime ends a user-data list with four zero bytes.
        if data[pos..].iter().all(|&b| b == 0) {
            break;
        }
        *boxes += 1;
        if *boxes > MAX_BOXES || depth > 8 {
            return Err(BAD);
        }
        let head = *data[pos..].first_chunk::<8>().ok_or(BAD)?;
        let (size, header) = match u32::from_be_bytes([head[0], head[1], head[2], head[3]]) {
            0 => (data.len() - pos, 8),
            1 => {
                let large = data
                    .get(pos + 8..)
                    .and_then(|b| b.first_chunk::<8>())
                    .ok_or(BAD)?;
                (
                    usize::try_from(u64::from_be_bytes(*large)).map_err(|_| BAD)?,
                    16,
                )
            }
            size => (size as usize, 8),
        };
        let end = pos
            .checked_add(size)
            .filter(|&end| size >= header && end <= data.len())
            .ok_or(BAD)?;
        let body = pos + header..end;
        match &head[4..8] {
            b"\xa9xyz" | b"loci" => {
                data[pos + 4..pos + 8].copy_from_slice(b"free");
                data[body].fill(0);
                changed = true;
            }
            b"moov" | b"udta" | b"trak" => {
                changed |= video(&mut data[body], depth + 1, boxes)?;
            }
            b"keys" => {
                // Keyed metadata pairs these names with values elsewhere.
                let lower = data[body].to_ascii_lowercase();
                if lower.windows(8).any(|w| w == b"location") {
                    return Err(LocationError("video metadata names a location"));
                }
            }
            b"meta" => {
                // A full box in MP4, a plain one in QuickTime.
                let full = data[body.clone()].starts_with(&[0; 4]);
                let start = body.start + if full { 4 } else { 0 };
                changed |= video(&mut data[start..end], depth + 1, boxes)?;
            }
            b"uuid" if data[body.clone()].starts_with(&XMP_UUID) => {
                changed |= xmp(&mut data[body.start + XMP_UUID.len()..end])?;
            }
            _ => {}
        }
        pos = end;
    }
    Ok(changed)
}

// -------------------------------------------------------------------- JPEG

/// Remove the location from a JPEG, from the images that follow it (gain
/// maps, previews) and from a Motion Photo's video. `None` when there is
/// none. The result has the same length.
pub fn jpeg(data: &[u8]) -> Result<Option<Vec<u8>>, LocationError> {
    const BAD: LocationError = LocationError("unreadable JPEG");
    let mut out = data.to_vec();
    let mut changed = false;
    let mut pos = 0;
    while pos < out.len() {
        let rest = &out[pos..];
        if rest.starts_with(&[0xFF, 0xD8, 0xFF]) {
            let inv = JpegInventory::parse(rest).map_err(|_| BAD)?;
            let end = pos + inv.eoi_end;
            changed |= jpeg_segments(&mut out[pos..end], &inv)?;
            pos = end;
        } else if rest.get(4..8) == Some(b"ftyp") {
            changed |= video(&mut out[pos..], 0, &mut 0)?;
            break;
        } else if pos == 0 {
            return Err(BAD);
        } else {
            // Padding, or data the engine refuses on its own.
            pos += 1;
        }
    }
    Ok(changed.then_some(out))
}

fn jpeg_segments(data: &mut [u8], inv: &JpegInventory) -> Edited {
    let mut changed = false;
    let mut extended: Vec<(u32, &[u8])> = Vec::new();
    for segment in &inv.segments {
        let (prefix, edit): (&[u8], Edit) = match segment.kind {
            SegmentKind::Exif => (b"Exif\0\0", exif),
            SegmentKind::Xmp => (jpeg::XMP_ID, xmp),
            SegmentKind::Iptc => (PHOTOSHOP_ID, photoshop),
            _ => continue,
        };
        let body = &mut data[segment.payload.clone()];
        if body.starts_with(prefix) {
            changed |= edit(&mut body[prefix.len()..])?;
        }
    }
    // Extended XMP is one packet cut into numbered pieces whose digest names
    // them, so it is checked but never edited.
    for segment in inv.segments_of(|k| k == SegmentKind::ExtendedXmp) {
        const HEADER: usize = 32 + 4 + 4;
        let body = &data[segment.payload.clone()];
        let piece = body
            .get(jpeg::EXTENDED_XMP_ID.len()..)
            .filter(|b| b.len() >= HEADER)
            .ok_or(LocationError("unreadable extended XMP"))?;
        let offset = u32::from_be_bytes([piece[36], piece[37], piece[38], piece[39]]);
        extended.push((offset, &piece[HEADER..]));
    }
    if !extended.is_empty() {
        extended.sort_by_key(|(offset, _)| *offset);
        let mut packet: Vec<u8> = extended
            .iter()
            .flat_map(|(_, b)| b.iter().copied())
            .collect();
        if xmp(&mut packet)? {
            return Err(LocationError("extended XMP names a location"));
        }
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::minimal_jpeg;

    /// IFD0 with Make, an Exif IFD, a GPS IFD and Orientation.
    fn camera_tiff(little: bool) -> Vec<u8> {
        let s = |v: u16| {
            if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        let l = |v: u32| {
            if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        let entry = |tag, kind, count, value: [u8; 4]| {
            [&s(tag)[..], &s(kind)[..], &l(count)[..], &value[..]].concat()
        };
        let short = |v| {
            let b = s(v);
            [b[0], b[1], 0, 0]
        };
        // Layout: header 8, IFD0 at 8 (4 entries: 54 bytes) -> 62,
        // Make at 62 (6), Exif IFD at 68 (1 entry: 18) -> 86, date at 86
        // (20) -> 106, GPS IFD at 106 (2 entries: 30) -> 136, lat at 136 (24).
        let mut b = if little {
            b"II*\0".to_vec()
        } else {
            b"MM\0*".to_vec()
        };
        b.extend(l(8));
        b.extend(s(4));
        b.extend(entry(0x010F, 2, 6, l(62)));
        b.extend(entry(TAG_EXIF_IFD, 4, 1, l(68)));
        b.extend(entry(TAG_GPS_IFD, 4, 1, l(106)));
        b.extend(entry(0xA000, 3, 1, short(7)));
        b.extend(l(0));
        b.extend(b"Canon\0");
        b.extend(s(1));
        b.extend(entry(0x9003, 2, 20, l(86)));
        b.extend(l(0));
        b.extend(b"2024:05:06 07:08:09\0");
        b.extend(s(2));
        b.extend(entry(1, 2, 2, *b"N\0\0\0"));
        b.extend(entry(2, 5, 3, l(136)));
        b.extend(l(0));
        b.extend([0x5A; 24]);
        b
    }

    #[test]
    fn exif_loses_only_the_gps_directory() {
        for little in [true, false] {
            let source = camera_tiff(little);
            let mut data = source.clone();
            assert_eq!(exif(&mut data), Ok(true));
            assert_eq!(data.len(), source.len());
            assert!(data[106..].iter().all(|&b| b == 0), "GPS values cleared");
            assert_eq!(data[62..106], source[62..106], "other values untouched");
            let tiff = Tiff {
                data: &mut data,
                little,
            };
            let tags: Vec<u16> = tiff
                .entries(8)
                .expect("IFD0")
                .iter()
                .map(|e| e.tag)
                .collect();
            assert_eq!(tags, [0x010F, TAG_EXIF_IFD, 0xA000]);
            assert_eq!(tiff.u32(8 + 2 + 3 * 12), Some(0), "link moved up");
            assert_eq!(exif(&mut data), Ok(false));
        }
    }

    #[test]
    fn exif_that_cannot_be_trusted_is_refused() {
        // The GPS latitude points at the camera maker's name.
        let mut shared = camera_tiff(true);
        let lat = 106 + 2 + 12 + 8;
        shared[lat..lat + 4].copy_from_slice(&62u32.to_le_bytes());
        let before = shared.clone();
        assert!(exif(&mut shared).is_err());
        assert_eq!(shared, before);
        assert!(exif(&mut b"II*\0\xff\xff\0\0".to_vec()).is_err());
        assert!(exif(&mut b"garbage".to_vec()).is_err());
        // A GPS directory outside the block: nothing to read, pointer gone.
        let mut dangling = camera_tiff(true);
        dangling[8 + 2 + 24 + 8..][..4].copy_from_slice(&9999u32.to_le_bytes());
        assert_eq!(exif(&mut dangling), Ok(true));
        assert_eq!(exif(&mut dangling), Ok(false));
        // Every truncation returns; none panics.
        for cut in 0..camera_tiff(true).len() {
            let _ = exif(&mut camera_tiff(true)[..cut]);
        }
    }

    const PACKET: &str = "<?xpacket begin='' id='W5M0'?><x:xmpmeta xmlns:x='adobe:ns:meta/'>\
        <rdf:RDF xmlns:rdf='r'><rdf:Description rdf:about='' xmlns:exif='e' xmlns:photoshop='p' \
        exif:GPSLatitude=\"48,51.5N\" photoshop:City='Paris > Nord' xmp:CreatorTool=\"App\">\
        <dc:rights>Someone</dc:rights>\
        <Iptc4xmpExt:LocationShown><rdf:Bag><rdf:li Iptc4xmpExt:City='Lyon'>\
        <Iptc4xmpExt:LocationName>x</Iptc4xmpExt:LocationName></rdf:li></rdf:Bag></Iptc4xmpExt:LocationShown>\
        <drone-dji:GpsLongtitude/><!-- <a> --></rdf:Description></rdf:RDF></x:xmpmeta><?xpacket end='w'?>";

    #[test]
    fn xmp_loses_only_location_properties() {
        let mut data = PACKET.as_bytes().to_vec();
        assert_eq!(xmp(&mut data), Ok(true));
        assert_eq!(data.len(), PACKET.len());
        let text = String::from_utf8(data.clone()).expect("utf-8");
        for gone in ["GPS", "Gps", "Paris", "Lyon", "Location"] {
            assert!(!text.contains(gone), "{gone} still in {text}");
        }
        for kept in [
            "xmp:CreatorTool=\"App\"",
            "<dc:rights>Someone</dc:rights>",
            "xmlns:photoshop='p'",
            "</rdf:Description></rdf:RDF></x:xmpmeta><?xpacket end='w'?>",
        ] {
            assert!(text.contains(kept), "{kept} missing from {text}");
        }
        assert_eq!(xmp(&mut data), Ok(false));
    }

    #[test]
    fn malformed_xmp_is_refused_unchanged() {
        for bad in [
            "<a><b></a></b>",
            "<a exif:GPSLatitude=1></a>",
            "<a exif:GPSLatitude='1'>",
            "<!DOCTYPE a><a/>",
            "</a>",
            "<a",
            "<\0a\0>\0",
        ] {
            let mut data = bad.as_bytes().to_vec();
            assert!(xmp(&mut data).is_err(), "{bad}");
            assert_eq!(data, bad.as_bytes());
        }
        for cut in 0..PACKET.len() {
            let _ = xmp(&mut PACKET.as_bytes().to_vec()[..cut]);
        }
    }

    fn dataset(id: u8, value: &[u8]) -> Vec<u8> {
        let len = u16::try_from(value.len()).expect("len").to_be_bytes();
        [&[0x1C, 2, id, len[0], len[1]], value].concat()
    }

    fn resource(id: u16, body: &[u8]) -> Vec<u8> {
        let mut out = [b"8BIM", &id.to_be_bytes()[..], &[0, 0]].concat();
        out.extend(u32::try_from(body.len()).expect("len").to_be_bytes());
        out.extend(body);
        out.resize(out.len().next_multiple_of(2), 0);
        out
    }

    #[test]
    fn iptc_records_move_up_inside_their_resource() {
        let records = [
            dataset(90, b"Lisboa"),
            dataset(116, b"(c) me"),
            dataset(101, b"Portugal"),
            dataset(80, b"Me"),
        ]
        .concat();
        let mut data = [resource(0x0404, &records), resource(0x0425, &[9; 16])].concat();
        let len = data.len();
        assert_eq!(photoshop(&mut data), Ok(true));
        assert_eq!(data.len(), len);
        let kept = [dataset(116, b"(c) me"), dataset(80, b"Me")].concat();
        assert_eq!(data[12..12 + kept.len()], kept);
        assert!(data.ends_with(&resource(0x0425, &[9; 16])));
        assert!(!data.windows(6).any(|w| w == b"Lisboa" || w == b"Portug"));
        assert_eq!(photoshop(&mut data), Ok(false));
        assert!(photoshop(&mut b"8BIM\x04\x04\0\0\xff\xff\xff\xff".to_vec()).is_err());
        assert!(iptc(&mut b"nonsense".to_vec()).is_err());
    }

    fn boxed(kind: &[u8], body: &[u8]) -> Vec<u8> {
        let size = u32::try_from(body.len() + 8).expect("len").to_be_bytes();
        [&size[..], kind, body].concat()
    }

    #[test]
    fn jpeg_images_and_video_after_the_primary_are_cleaned_too() {
        let exif_app = |little| (0xE1, [b"Exif\0\0", &camera_tiff(little)[..]].concat());
        let primary = minimal_jpeg(&[
            exif_app(true),
            (0xE1, [jpeg::XMP_ID, PACKET.as_bytes()].concat()),
        ]);
        let second = minimal_jpeg(&[exif_app(false)]);
        let movie = [
            boxed(b"ftyp", b"mp42\0\0\0\0isommp42"),
            boxed(
                b"moov",
                &boxed(b"udta", &boxed(b"\xa9xyz", b"\0\x12\x15\xc7+48.8577/")),
            ),
            boxed(b"mdat", b"frames"),
        ]
        .concat();
        let file = [&primary[..], &[0; 5], &second[..], &movie[..]].concat();
        let clean = jpeg(&file).expect("readable").expect("had a location");
        assert_eq!(clean.len(), file.len());
        for gone in [&b"+48.85"[..], b"GPSLat", b"Paris", b"\xa9xyz", &[0x5A; 24]] {
            assert!(find(&clean, 0, gone).is_none(), "{gone:?}");
        }
        assert!(clean.ends_with(b"frames"));
        assert_eq!(jpeg(&clean), Ok(None));
        assert_eq!(jpeg(&minimal_jpeg(&[])), Ok(None));
    }

    #[test]
    fn locations_that_cannot_be_edited_refuse_the_file() {
        let extended = |text: &str| {
            let header = [&[b'0'; 32][..], &[0; 8]].concat();
            let body = [jpeg::EXTENDED_XMP_ID, &header, text.as_bytes()].concat();
            minimal_jpeg(&[(0xE1, body)])
        };
        assert!(jpeg(&extended("<a exif:GPSLatitude='1'/>")).is_err());
        assert_eq!(jpeg(&extended("<a dc:title='1'/>")), Ok(None));
        let keyed = boxed(
            b"moov",
            &boxed(
                b"meta",
                &boxed(b"keys", b"com.apple.quicktime.location.ISO6709"),
            ),
        );
        assert!(video(&mut keyed.clone(), 0, &mut 0).is_err());
    }
}
