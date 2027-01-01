//! HEIF item inventory and in-memory replacement through the system HEVC codec.
mod rebuild;
mod signal;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use super::{
    Error, ExifRewrite,
    bmff::{self, BoxRef},
};
pub use rebuild::{Decoded, attach_metadata};
pub use svelpix_syscodec::{
    Error as SystemError, HEIC_MIN_SIDE, RgbImage, availability, availability_unless, decode_heic,
    encode_heic,
};

const INVALID: Error = Error::Invalid("HEIF");
const LAYOUT: Error = Error::Unsupported("HEIF item layout");
const UNKNOWN: Error = Error::Auxiliary("unknown HEIF box, item or property");
const MAX_ITEMS: usize = 256;
const MAX_TILES: usize = 128;
/// `dinf` holding one `dref` with a single self-contained `url ` entry
/// (flag 1, no location), as cameras write it.
const SELF_CONTAINED: &[u8] = b"\0\0\0\x1cdref\0\0\0\0\0\0\0\x01\0\0\0\x0curl \0\0\0\x01";
/// Samsung trailer entries that only describe the capture. Others (motion
/// photo, re-edit data, depth) keep the file skipped.
const SAMSUNG_CAPTURE_INFO: [&[u8]; 3] =
    [b"Image_UTC_Data", b"MCC_Data", b"Camera_Capture_Mode_Info"];

/// Whether a `meta` child is understood. `dinf` is accepted only as the
/// self-contained reference, so every item stays in this file.
fn known_meta_child(child: &BoxRef<'_>) -> bool {
    match &child.kind {
        b"hdlr" | b"pitm" | b"iinf" | b"iloc" | b"iprp" | b"iref" | b"idat" | b"free" => true,
        b"dinf" => child.body == SELF_CONTAINED,
        _ => false,
    }
}

/// Whether a Samsung `sefd` box is a well-formed SEF trailer holding only
/// capture information, with every byte accounted for.
fn samsung_capture_info(body: &[u8]) -> bool {
    fn le32(bytes: &[u8], at: usize) -> Option<usize> {
        let word = bytes.get(at..at.checked_add(4)?)?;
        usize::try_from(u32::from_le_bytes(word.try_into().ok()?)).ok()
    }
    fn le16(bytes: &[u8], at: usize) -> Option<u16> {
        let word = bytes.get(at..at.checked_add(2)?)?;
        Some(u16::from_le_bytes(word.try_into().ok()?))
    }
    let check = || -> Option<bool> {
        let tail = body.len().checked_sub(8)?;
        if body.get(tail + 4..)? != b"SEFT" {
            return Some(false);
        }
        let directory = le32(body, tail)?;
        let header = tail.checked_sub(directory)?;
        let count = le32(body, header + 8)?;
        if body.get(header..header + 4)? != b"SEFH"
            || count == 0
            || count > SAMSUNG_CAPTURE_INFO.len()
            || directory != 12 + 12 * count
        {
            return Some(false);
        }
        let mut ranges = Vec::with_capacity(count);
        for i in 0..count {
            let at = header + 12 + 12 * i;
            let (pad, kind) = (le16(body, at)?, le16(body, at + 2)?);
            let start = header.checked_sub(le32(body, at + 4)?)?;
            let end = start.checked_add(le32(body, at + 8)?)?;
            let name_length = le32(body, start + 4)?;
            let name = body.get(start + 8..(start + 8).checked_add(name_length)?)?;
            if pad != 0
                || end > header
                || start + 8 + name_length > end
                || le16(body, start)? != 0
                || le16(body, start + 2)? != kind
                || !SAMSUNG_CAPTURE_INFO.contains(&name)
            {
                return Some(false);
            }
            ranges.push((start, end));
        }
        ranges.sort_unstable();
        let mut next = 0;
        for (start, end) in ranges {
            if start != next {
                return Some(false);
            }
            next = end;
        }
        Some(next == header)
    };
    check().unwrap_or(false)
}

fn read(rest: &mut &[u8], width: usize) -> Result<u64, Error> {
    let (word, tail) = rest.split_at_checked(width).ok_or(INVALID)?;
    *rest = tail;
    Ok(word
        .iter()
        .fold(0, |value, &byte| (value << 8) | u64::from(byte)))
}

fn boxes(mut bytes: &[u8]) -> Result<Vec<BoxRef<'_>>, Error> {
    let mut list = Vec::new();
    while !bytes.is_empty() {
        if list.len() == MAX_ITEMS {
            return Err(LAYOUT);
        }
        list.push(bmff::take(&mut bytes).ok_or(INVALID)?);
    }
    Ok(list)
}

fn one<'a>(list: &[BoxRef<'a>], kind: &[u8; 4]) -> Result<Option<BoxRef<'a>>, Error> {
    let mut matching = list.iter().copied().filter(|b| &b.kind == kind);
    let first = matching.next();
    if matching.next().is_some() {
        return Err(INVALID);
    }
    Ok(first)
}

fn push(out: &mut Vec<u8>, kind: &[u8; 4], bytes: &[u8]) -> Result<(), Error> {
    bmff::push(out, kind, bytes).ok_or(INVALID)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Kind {
    Image,
    Grid,
    Exif,
    Xmp,
    Credentials,
}

#[derive(Debug)]
struct Item<'a> {
    kind: Kind,
    entry: &'a [u8],
    bytes: &'a [u8],
    storage: usize,
    offset: usize,
    configuration: Option<usize>,
    associations: Vec<u16>,
    dimensions: Option<(u32, u32)>,
    gain_map: bool,
    hdr_metadata: bool,
}

impl<'a> Item<'a> {
    fn property(&self, list: &[BoxRef<'a>], kind: &[u8; 4]) -> Result<Option<BoxRef<'a>>, Error> {
        let mut properties = self
            .indices()
            .map(|index| list[index])
            .filter(|p| &p.kind == kind);
        let first = properties.next();
        if properties.next().is_some() {
            return Err(LAYOUT);
        }
        Ok(first)
    }

    fn indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.associations
            .iter()
            .map(|association| usize::from(association & 0x7fff) - 1)
    }
}

#[derive(Debug)]
struct Reference<'a> {
    kind: [u8; 4],
    from: u32,
    to: Vec<u32>,
    raw: &'a [u8],
}

#[derive(Debug)]
pub struct Heif<'a> {
    data: &'a [u8],
    top: Vec<BoxRef<'a>>,
    meta: Vec<BoxRef<'a>>,
    items: BTreeMap<u32, Item<'a>>,
    properties: Vec<BoxRef<'a>>,
    references: Vec<Reference<'a>>,
    primary: u32,
    tiles: Vec<u32>,
    columns: u32,
    pub dimensions: (u32, u32),
    pub transformed: bool,
    pub icc: Option<&'a [u8]>,
    pub credentials: bool,
    pub hdr_discarded: bool,
    pub working_pixels: u64,
}

fn entries<'a>(mut data: &'a [u8]) -> Result<BTreeMap<u32, Item<'a>>, Error> {
    let width = match read(&mut data, 4)? {
        0 => 2,
        0x0100_0000 => 4,
        _ => return Err(LAYOUT),
    };
    let count = read(&mut data, width)?;
    let records = boxes(data)?;
    if count != records.len() as u64 {
        return Err(INVALID);
    }
    let mut items = BTreeMap::new();
    for record in records {
        if record.kind != *b"infe" {
            return Err(UNKNOWN);
        }
        let mut body = record.body;
        let width = match read(&mut body, 4)? {
            0x0200_0000 | 0x0200_0001 => 2,
            0x0300_0000 | 0x0300_0001 => 4,
            _ => return Err(LAYOUT),
        };
        let id = read(&mut body, width)? as u32;
        if id == 0 || read(&mut body, 2)? != 0 {
            return Err(LAYOUT);
        }
        let (kind, name) = body.split_first_chunk::<4>().ok_or(INVALID)?;
        let (_, description) = name
            .split_at_checked(name.iter().position(|&b| b == 0).ok_or(INVALID)? + 1)
            .ok_or(INVALID)?;
        let kind = match kind {
            b"hvc1" => Kind::Image,
            b"grid" => Kind::Grid,
            b"Exif" => Kind::Exif,
            b"jumb" => Kind::Credentials,
            b"mime"
                if matches!(
                    description,
                    b"application/rdf+xml\0" | b"application/rdf+xml\0\0"
                ) =>
            {
                Kind::Xmp
            }
            b"iovl" | b"iden" | b"tmap" | b"av01" | b"jpeg" => return Err(LAYOUT),
            _ => return Err(UNKNOWN),
        };
        if items
            .insert(
                id,
                Item {
                    kind,
                    entry: record.raw,
                    bytes: &[],
                    storage: 0,
                    offset: 0,
                    configuration: None,
                    associations: Vec::new(),
                    dimensions: None,
                    gain_map: false,
                    hdr_metadata: false,
                },
            )
            .is_some()
        {
            return Err(INVALID);
        }
    }
    Ok(items)
}

fn locations<'a>(
    mut body: &[u8],
    items: &mut BTreeMap<u32, Item<'a>>,
    store: [Option<(BoxRef<'a>, usize)>; 2],
) -> Result<(), Error> {
    let version = match read(&mut body, 4)? {
        0 => 0,
        0x0100_0000 => 1,
        0x0200_0000 => 2,
        _ => return Err(LAYOUT),
    };
    let sizes = read(&mut body, 2)?;
    let [offset, length, base, index] = [12, 8, 4, 0].map(|shift| ((sizes >> shift) & 15) as usize);
    if [offset, length, base, index].iter().any(|&width| width > 8)
        || length == 0
        || (version == 0 && index != 0)
    {
        return Err(LAYOUT);
    }
    let id_width = if version < 2 { 2 } else { 4 };
    let count = read(&mut body, id_width)?;
    if count != items.len() as u64 {
        return Err(LAYOUT);
    }
    let mut extents = [Vec::new(), Vec::new()];
    for _ in 0..count {
        let id = read(&mut body, id_width)? as u32;
        let item = items.get_mut(&id).ok_or(INVALID)?;
        if !item.bytes.is_empty() {
            return Err(INVALID);
        }
        let method = if version == 0 { 0 } else { read(&mut body, 2)? };
        if method > 1 || read(&mut body, 2)? != 0 {
            return Err(LAYOUT);
        }
        let origin = read(&mut body, base)?;
        if read(&mut body, 2)? != 1 || (index != 0 && read(&mut body, index)? != 0) {
            return Err(LAYOUT);
        }
        let start = origin
            .checked_add(read(&mut body, offset)?)
            .ok_or(INVALID)?;
        let size = usize::try_from(read(&mut body, length)?).map_err(|_| INVALID)?;
        let method = method as usize;
        let (storage, absolute) = store[method].ok_or(INVALID)?;
        let start = usize::try_from(start)
            .map_err(|_| INVALID)?
            .checked_sub(absolute)
            .ok_or(INVALID)?;
        let end = start.checked_add(size).ok_or(INVALID)?;
        if size == 0 {
            return Err(INVALID);
        }
        item.bytes = storage.body.get(start..end).ok_or(INVALID)?;
        item.storage = method;
        item.offset = start;
        extents[method].push((start, end));
    }
    if !body.is_empty() {
        return Err(INVALID);
    }
    // Never discard unreferenced bytes unless they are zero padding.
    for (ranges, storage) in extents.iter_mut().zip(store) {
        if let Some((storage, _)) = storage {
            ranges.sort_unstable();
            let mut end = 0;
            for &(start, next) in ranges.iter() {
                if start < end || storage.body[end..start].iter().any(|&byte| byte != 0) {
                    return Err(LAYOUT);
                }
                end = next;
            }
            if storage.body[end..].iter().any(|&byte| byte != 0) {
                return Err(LAYOUT);
            }
        }
    }
    Ok(())
}

fn references<'a>(
    mut body: &'a [u8],
    items: &BTreeMap<u32, Item<'_>>,
) -> Result<Vec<Reference<'a>>, Error> {
    let width = match read(&mut body, 4)? {
        0 => 2,
        0x0100_0000 => 4,
        _ => return Err(LAYOUT),
    };
    boxes(body)?
        .into_iter()
        .map(|entry| {
            if !matches!(&entry.kind, b"dimg" | b"cdsc" | b"thmb" | b"auxl") {
                return Err(UNKNOWN);
            }
            let mut body = entry.body;
            let from = read(&mut body, width)? as u32;
            let count = read(&mut body, 2)? as usize;
            if !items.contains_key(&from) || count == 0 || count > MAX_TILES {
                return Err(LAYOUT);
            }
            let mut to = Vec::with_capacity(count);
            for _ in 0..count {
                let id = read(&mut body, width)? as u32;
                if id == from || !items.contains_key(&id) || to.contains(&id) {
                    return Err(LAYOUT);
                }
                to.push(id);
            }
            if !body.is_empty() {
                return Err(INVALID);
            }
            Ok(Reference {
                kind: entry.kind,
                from,
                to,
                raw: entry.raw,
            })
        })
        .collect()
}

fn associations(
    mut body: &[u8],
    properties: &[BoxRef<'_>],
    items: &mut BTreeMap<u32, Item<'_>>,
) -> Result<(), Error> {
    let flags = read(&mut body, 4)?;
    let (id_width, property_width) = match flags {
        0 => (2, 1),
        1 => (2, 2),
        0x0100_0000 => (4, 1),
        0x0100_0001 => (4, 2),
        _ => return Err(LAYOUT),
    };
    let count = read(&mut body, 4)?;
    if count > items.len() as u64 {
        return Err(INVALID);
    }
    let mut ids = BTreeSet::new();
    for _ in 0..count {
        let id = read(&mut body, id_width)? as u32;
        let item = items.get_mut(&id).ok_or(INVALID)?;
        if !ids.insert(id) {
            return Err(INVALID);
        }
        for _ in 0..read(&mut body, 1)? {
            let index = read(&mut body, property_width)? as u16;
            let index = if property_width == 1 {
                (index & 127) | ((index & 128) << 8)
            } else {
                index
            };
            let position = usize::from(index & 0x7fff).checked_sub(1).ok_or(INVALID)?;
            let property = properties.get(position).ok_or(INVALID)?;
            if item.indices().any(|index| index == position) {
                return Err(INVALID);
            }
            match &property.kind {
                b"ispe" => {
                    let mut data = property.body.strip_prefix(&[0; 4]).ok_or(INVALID)?;
                    let dimensions = (read(&mut data, 4)? as u32, read(&mut data, 4)? as u32);
                    if !data.is_empty()
                        || dimensions.0 == 0
                        || dimensions.1 == 0
                        || item.dimensions.replace(dimensions).is_some()
                    {
                        return Err(INVALID);
                    }
                }
                b"hvcC" => {
                    if item.kind != Kind::Image || item.configuration.replace(position).is_some() {
                        return Err(LAYOUT);
                    }
                }
                b"auxC" => {
                    let aux = property.body.strip_prefix(&[0; 4]).ok_or(INVALID)?;
                    if aux.starts_with(b"urn:com:apple:photo:2020:aux:hdrgainmap\0") {
                        item.gain_map = true;
                    } else {
                        return Err(Error::Unsupported("HEIF auxiliary image (alpha or depth)"));
                    }
                }
                _ => {}
            }
            item.associations.push(index);
        }
    }
    if !body.is_empty() {
        return Err(INVALID);
    }
    Ok(())
}

/// An `irot` of zero quarter turns, which leaves the image as it is.
fn identity_rotation(property: BoxRef<'_>) -> bool {
    property.kind == *b"irot" && matches!(property.body, [turns] if turns & 3 == 0)
}

fn color<'a>(property: BoxRef<'a>) -> Result<Option<&'a [u8]>, Error> {
    let (kind, fields) = property.body.split_first_chunk::<4>().ok_or(INVALID)?;
    match kind {
        b"nclx" if fields.len() == 7 && fields[6] & 127 == 0 => {
            if matches!(u16::from_be_bytes([fields[2], fields[3]]), 16 | 18) {
                return Err(Error::Hdr("HEIF HDR transfer function"));
            }
            Ok(None)
        }
        b"prof" | b"rICC" if !fields.is_empty() => Ok(Some(fields)),
        _ => Err(UNKNOWN),
    }
}

fn grid(mut bytes: &[u8]) -> Result<(u32, u32, (u32, u32)), Error> {
    let width = match read(&mut bytes, 2)? {
        0 => 2,
        1 => 4,
        _ => return Err(LAYOUT),
    };
    let rows = read(&mut bytes, 1)? as u32 + 1;
    let columns = read(&mut bytes, 1)? as u32 + 1;
    let dimensions = (
        read(&mut bytes, width)? as u32,
        read(&mut bytes, width)? as u32,
    );
    if !bytes.is_empty() || (rows * columns) as usize > MAX_TILES {
        return Err(LAYOUT);
    }
    Ok((rows, columns, dimensions))
}

impl<'a> Heif<'a> {
    pub fn parse(data: &'a [u8], discard_hdr: bool) -> Result<Self, Error> {
        let top = boxes(data)?;
        let ftyp = one(&top, b"ftyp")?.ok_or(INVALID)?;
        if ftyp.body.len() < 8 || !ftyp.body.len().is_multiple_of(4) {
            return Err(INVALID);
        }
        if ftyp
            .body
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .any(|(i, v)| i != 1 && matches!(v, b"msf1" | b"hevc" | b"hevx"))
            || top.iter().any(|b| b.kind == *b"moov")
        {
            return Err(Error::Unsupported("HEIF image sequence"));
        }
        if top.iter().any(|b| match &b.kind {
            b"ftyp" | b"meta" | b"mdat" | b"free" | b"skip" | b"jumb" => false,
            b"sefd" => !samsung_capture_info(b.body),
            _ => true,
        }) {
            return Err(UNKNOWN);
        }
        let meta = boxes(
            one(&top, b"meta")?
                .ok_or(INVALID)?
                .body
                .strip_prefix(&[0; 4])
                .ok_or(INVALID)?,
        )?;
        if !meta.iter().all(known_meta_child) {
            return Err(UNKNOWN);
        }
        if one(&meta, b"hdlr")?.ok_or(INVALID)?.body.get(..12) != Some(b"\0\0\0\0\0\0\0\0pict") {
            return Err(LAYOUT);
        }
        let primary = match one(&meta, b"pitm")?.ok_or(INVALID)?.body {
            [0, 0, 0, 0, a, b] => u32::from(u16::from_be_bytes([*a, *b])),
            [1, 0, 0, 0, a, b, c, d] => u32::from_be_bytes([*a, *b, *c, *d]),
            _ => return Err(INVALID),
        };
        let mut items = entries(one(&meta, b"iinf")?.ok_or(INVALID)?.body)?;
        let mdat =
            one(&top, b"mdat")?.map(|b| (b, b.body.as_ptr() as usize - data.as_ptr() as usize));
        let idat = one(&meta, b"idat")?.map(|b| (b, 0));
        locations(
            one(&meta, b"iloc")?.ok_or(INVALID)?.body,
            &mut items,
            [mdat, idat],
        )?;
        let references = one(&meta, b"iref")?
            .map(|b| references(b.body, &items))
            .transpose()?
            .unwrap_or_default();
        let children = boxes(one(&meta, b"iprp")?.ok_or(INVALID)?.body)?;
        if children.len() != 2 {
            return Err(UNKNOWN);
        }
        let properties = boxes(one(&children, b"ipco")?.ok_or(INVALID)?.body)?;
        associations(
            one(&children, b"ipma")?.ok_or(INVALID)?.body,
            &properties,
            &mut items,
        )?;
        let gain_maps = items
            .iter()
            .filter_map(|(&id, item)| item.gain_map.then_some(id))
            .collect::<BTreeSet<_>>();
        let hdr_discarded = !gain_maps.is_empty();
        if hdr_discarded && !discard_hdr {
            return Err(Error::Hdr("Apple HEIF HDR gain map"));
        }
        for reference in &references {
            if reference.kind == *b"cdsc" && reference.to.iter().any(|id| gain_maps.contains(id)) {
                let item = items.get_mut(&reference.from).ok_or(INVALID)?;
                if reference.to.len() != 1 || !matches!(item.kind, Kind::Exif | Kind::Xmp) {
                    return Err(Error::Hdr("unrecognized Apple HEIF gain map metadata"));
                }
                item.hdr_metadata = true;
            }
        }
        for property in &properties {
            match &property.kind {
                b"colr" => {
                    color(*property)?;
                }
                b"ispe" | b"pixi" | b"hvcC" | b"auxC" => {}
                b"irot" | b"imir" if property.body.len() == 1 => {}
                b"clap" if property.body.len() == 32 => {}
                b"pasp" if property.body.len() == 8 => {}
                // Light level and mastering display hints. macOS ImageIO writes
                // them for SDR output too; HDR is decided by the PQ or HLG
                // transfer (nclx and every tile's VUI) and by gain maps.
                b"clli" if property.body.len() == 4 => {}
                b"mdcv" if property.body.len() == 24 => {}
                _ => return Err(UNKNOWN),
            }
        }
        let main = items.get(&primary).ok_or(INVALID)?;
        let dimensions = main.dimensions.ok_or(INVALID)?;
        let derived = references
            .iter()
            .filter(|r| r.kind == *b"dimg")
            .collect::<Vec<_>>();
        let (tiles, columns) = match main.kind {
            Kind::Image if derived.is_empty() => (vec![primary], 1),
            Kind::Grid if derived.len() == 1 && derived[0].from == primary => {
                let (rows, columns, grid_size) = grid(main.bytes)?;
                if grid_size != dimensions || (rows * columns) as usize != derived[0].to.len() {
                    return Err(LAYOUT);
                }
                (derived[0].to.clone(), columns)
            }
            _ => return Err(LAYOUT),
        };
        // macOS ImageIO attaches a zero rotation to every image it writes.
        let transformed = main.indices().any(|i| match &properties[i].kind {
            b"irot" => !identity_rotation(properties[i]),
            kind => matches!(kind, b"imir" | b"clap" | b"pasp"),
        });
        let icc = main
            .property(&properties, b"colr")?
            .map(color)
            .transpose()?
            .flatten();
        let tile_size = items[&tiles[0]].dimensions.ok_or(INVALID)?;
        let (tw, th) = (u64::from(tile_size.0), u64::from(tile_size.1));
        let (w, h) = (u64::from(dimensions.0), u64::from(dimensions.1));
        if w.div_ceil(tw) != u64::from(columns)
            || h.div_ceil(th) * u64::from(columns) != tiles.len() as u64
        {
            return Err(LAYOUT);
        }
        for (&id, item) in &items {
            let links = references
                .iter()
                .filter(|r| r.from == id && r.kind != *b"dimg")
                .collect::<Vec<_>>();
            if tiles.contains(&id) {
                if item.kind != Kind::Image
                    || item.dimensions != Some(tile_size)
                    || item.gain_map
                    || !links.is_empty()
                {
                    return Err(LAYOUT);
                }
                let index = item.configuration.ok_or(INVALID)?;
                signal::read(properties[index].body, tile_size)?;
            } else if id != primary {
                let expected = match item.kind {
                    Kind::Image if item.gain_map => b"auxl",
                    Kind::Image => b"thmb",
                    Kind::Exif | Kind::Xmp | Kind::Credentials => b"cdsc",
                    Kind::Grid => return Err(LAYOUT),
                };
                if links.len() != 1
                    || &links[0].kind != expected
                    || (!item.hdr_metadata && links[0].to != [primary])
                {
                    return Err(if expected == b"auxl" {
                        Error::Hdr("unrecognized Apple HEIF gain map layout")
                    } else {
                        LAYOUT
                    });
                }
            } else if !links.is_empty() {
                return Err(LAYOUT);
            }
        }
        let working_pixels = tw
            .saturating_mul(th)
            .saturating_mul(tiles.len() as u64)
            .saturating_add(w * h);
        let credentials = top.iter().any(|b| b.kind == *b"jumb")
            || items.values().any(|item| item.kind == Kind::Credentials);
        Ok(Self {
            data,
            top,
            meta,
            items,
            properties,
            references,
            primary,
            tiles,
            columns,
            dimensions,
            transformed,
            icc,
            credentials,
            hdr_discarded,
            working_pixels,
        })
    }

    /// Whether any image tile leaves its YCbCr-to-RGB matrix unspecified.
    /// A container NCLX declaration takes precedence over the HEVC signal.
    pub fn has_unspecified_colour_matrix(&self) -> Result<bool, Error> {
        let primary_colour = self.items[&self.primary].property(&self.properties, b"colr")?;
        for id in &self.tiles {
            let tile = &self.items[id];
            let dimensions = tile.dimensions.ok_or(INVALID)?;
            let configuration = tile.configuration.ok_or(INVALID)?;
            let signal = signal::read(self.properties[configuration].body, dimensions)?;
            let colour = tile.property(&self.properties, b"colr")?.or(primary_colour);
            if signal.effective_colour(colour).matrix == 2 {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Edit every EXIF and XMP item of the file this was parsed from (`data`)
    /// in place; `None` when nothing changed.
    pub fn edit_metadata(
        &self,
        data: &'a [u8],
        edit: super::MetadataEdit<'_>,
    ) -> Result<Option<Vec<u8>>, Error> {
        let blocks = self.items.values().filter_map(|item| match item.kind {
            Kind::Exif => Some((super::Block::Exif, exif_tiff(item.bytes)?)),
            Kind::Xmp => Some((super::Block::Xmp, item.bytes)),
            Kind::Image | Kind::Grid | Kind::Credentials => None,
        });
        super::edit_slices(data, blocks, edit)
    }

    pub fn exif_tiff(&self) -> Option<&'a [u8]> {
        self.items
            .values()
            .find(|item| item.kind == Kind::Exif && !item.hdr_metadata)
            .and_then(|item| exif_tiff(item.bytes))
    }

    pub fn xmp(&self) -> Option<&'a [u8]> {
        self.items
            .values()
            .find(|item| item.kind == Kind::Xmp && !item.hdr_metadata)
            .map(|item| item.bytes)
    }
}

fn exif_tiff(mut data: &[u8]) -> Option<&[u8]> {
    let offset = read(&mut data, 4).ok()? as usize;
    let tiff = data.get(offset..)?;
    Some(tiff.strip_prefix(b"Exif\0\0").unwrap_or(tiff))
}
