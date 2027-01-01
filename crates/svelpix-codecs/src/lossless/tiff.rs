//! Classic TIFF and BigTIFF. Read and relocate a bounded directory tree
//! separately from sample decoding. The decoder never decides which metadata
//! survives. A BigTIFF is rewritten as a BigTIFF.
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io::{Cursor, Write};
use std::ops::Range;

use super::{Error, Metadata};
use crate::resize::{Samples, from8, to8};
use flate2::{Compression, write::ZlibEncoder};
use tiff::decoder::{Decoder, Limits};

mod pages;
pub use pages::{TiffDocument, Totals};

const INVALID: Error = Error::Invalid("TIFF");
const LAYOUT: Error = Error::Layout("unrelocatable TIFF metadata");
const STORAGE: [u16; 9] = [259, 273, 278, 279, 317, 322, 323, 324, 325];
const EXIF_IFD: u16 = 34665;
const GPS_IFD: u16 = 34853;
const INTEROP_IFD: u16 = 40965;
const THUMBNAIL_IFD: u16 = 1;
/// A Content Credential (C2PA). It signs the file as it is, so it is never
/// carried into a rewritten one.
const C2PA: u16 = 52545;

/// Tags that describe the picture, its maker or its owner, and the XMP, IPTC
/// and Photoshop blocks: removed with metadata.
const DESCRIPTIVE: [u16; 21] = [
    269, 270, 271, 272, 285, 305, 306, 315, 316, 337, 700, 33432, 33723, 34377, 36867, 36868,
    40091, 40092, 40093, 40094, 40095,
];

fn descriptive(tag: u16) -> bool {
    DESCRIPTIVE.contains(&tag)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Order {
    Little,
    Big,
}

impl Order {
    fn short(self, data: &[u8]) -> Result<u16, Error> {
        let b = *data.first_chunk().ok_or(INVALID)?;
        Ok(match self {
            Self::Little => u16::from_le_bytes(b),
            Self::Big => u16::from_be_bytes(b),
        })
    }
    fn long(self, data: &[u8]) -> Result<u32, Error> {
        let b = *data.first_chunk().ok_or(INVALID)?;
        Ok(match self {
            Self::Little => u32::from_le_bytes(b),
            Self::Big => u32::from_be_bytes(b),
        })
    }
    fn long8(self, data: &[u8]) -> Result<u64, Error> {
        let b = *data.first_chunk().ok_or(INVALID)?;
        Ok(match self {
            Self::Little => u64::from_le_bytes(b),
            Self::Big => u64::from_be_bytes(b),
        })
    }
    fn put16(self, v: u16) -> [u8; 2] {
        match self {
            Self::Little => v.to_le_bytes(),
            Self::Big => v.to_be_bytes(),
        }
    }
    fn put32(self, v: u32) -> [u8; 4] {
        match self {
            Self::Little => v.to_le_bytes(),
            Self::Big => v.to_be_bytes(),
        }
    }
    fn put64(self, v: u64) -> [u8; 8] {
        match self {
            Self::Little => v.to_le_bytes(),
            Self::Big => v.to_be_bytes(),
        }
    }
}

/// Classic TIFF (32-bit offsets, 12-byte entries) or BigTIFF (64-bit
/// offsets, 20-byte entries).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Layout {
    order: Order,
    big: bool,
}

impl Layout {
    fn parse(data: &[u8]) -> Result<Self, Error> {
        let header = data.first_chunk::<8>().ok_or(INVALID)?;
        let order = match &header[..2] {
            b"II" => Order::Little,
            b"MM" => Order::Big,
            _ => return Err(INVALID),
        };
        let big = match order.short(&header[2..])? {
            42 => false,
            // Offsets are 8 bytes wide.
            43 if order.short(&header[4..])? == 8 && order.short(&header[6..])? == 0 => true,
            43 => return Err(LAYOUT),
            _ => return Err(INVALID),
        };
        Ok(Self { order, big })
    }

    fn header_len(self) -> usize {
        if self.big { 16 } else { 8 }
    }
    /// Entry-count field, entry and next-directory pointer sizes.
    fn directory_sizes(self) -> (usize, usize, usize) {
        if self.big { (8, 20, 8) } else { (2, 12, 4) }
    }
    /// Largest value stored inside an entry.
    fn inline(self) -> usize {
        if self.big { 8 } else { 4 }
    }
    fn offset(self, data: &[u8]) -> Result<u64, Error> {
        if self.big {
            self.order.long8(data)
        } else {
            self.order.long(data).map(u64::from)
        }
    }
    fn put_offset(self, v: u64) -> Result<Vec<u8>, Error> {
        Ok(if self.big {
            self.order.put64(v).to_vec()
        } else {
            self.order
                .put32(u32::try_from(v).map_err(|_| INVALID)?)
                .to_vec()
        })
    }
    /// The first directory's offset.
    fn first(self, data: &[u8]) -> Result<u64, Error> {
        self.offset(data.get(if self.big { 8 } else { 4 }..).ok_or(INVALID)?)
    }
    /// Whether `header` is exactly a header of this layout whose first
    /// directory lies `directory` bytes after it.
    fn points_to(self, header: &[u8], directory: usize) -> Result<bool, Error> {
        let mut expected = match self.order {
            Order::Little => b"II".to_vec(),
            Order::Big => b"MM".to_vec(),
        };
        if self.big {
            expected.extend(self.order.put16(43));
            expected.extend(self.order.put16(8));
            expected.extend(self.order.put16(0));
        } else {
            expected.extend(self.order.put16(42));
        }
        expected.extend(self.put_offset(directory as u64)?);
        Ok(header == expected)
    }
    fn set_first(self, out: &mut [u8], offset: u64) -> Result<(), Error> {
        let at = if self.big { 8 } else { 4 };
        let bytes = self.put_offset(offset)?;
        out.get_mut(at..at + bytes.len())
            .ok_or(INVALID)?
            .copy_from_slice(&bytes);
        Ok(())
    }
}

fn usize_of(v: u64) -> Result<usize, Error> {
    usize::try_from(v).map_err(|_| INVALID)
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
struct Field<'a> {
    kind: u16,
    count: u32,
    bytes: &'a [u8],
}
type Directory<'a> = BTreeMap<u16, Field<'a>>;
type ChildDirectories<'a> = BTreeMap<u16, (u16, Directory<'a>)>;

impl<'a> Field<'a> {
    fn number(self, order: Order, index: usize) -> Result<u32, Error> {
        u32::try_from(self.wide(order, index)?).map_err(|_| INVALID)
    }

    /// An unsigned integer value; LONG8 and IFD8 only occur in BigTIFF.
    fn wide(self, order: Order, index: usize) -> Result<u64, Error> {
        if index >= self.count as usize {
            return Err(INVALID);
        }
        match self.kind {
            3 => order.short(&self.bytes[index * 2..]).map(u64::from),
            4 | 13 => order.long(&self.bytes[index * 4..]).map(u64::from),
            16 | 18 => order.long8(&self.bytes[index * 8..]),
            _ => Err(INVALID),
        }
    }

    fn little_endian(self, order: Order) -> Cow<'a, [u8]> {
        let word = match self.kind {
            3 | 8 => 2,
            4 | 5 | 9..=11 => 4, // Swap rational numerators and denominators separately.
            12 | 16..=18 => 8,
            _ => 1,
        };
        if order == Order::Little || word == 1 {
            return Cow::Borrowed(self.bytes);
        }
        Cow::Owned(
            self.bytes
                .chunks_exact(word)
                .flat_map(|bytes| bytes.iter().rev().copied())
                .collect(),
        )
    }
}

struct Reader<'a> {
    order: Order,
    big: bool,
    data: &'a [u8],
    ranges: Vec<Range<usize>>,
    photo: usize,
    conversion: bool,
}

impl<'a> Reader<'a> {
    fn block(&mut self, offset: usize, size: usize) -> Result<&'a [u8], Error> {
        let end = offset.checked_add(size).ok_or(INVALID)?;
        let bytes = self.data.get(offset..end).ok_or(INVALID)?;
        self.ranges.push(offset..end);
        Ok(bytes)
    }

    fn directory(&mut self, offset: usize, parent: u16) -> Result<Directory<'a>, Error> {
        let (fields, next) = self.read_directory(offset, parent)?;
        if next != 0 {
            return Err(LAYOUT);
        }
        Ok(fields)
    }

    fn read_directory(
        &mut self,
        offset: usize,
        parent: u16,
    ) -> Result<(Directory<'a>, usize), Error> {
        self.read_ifd(offset, parent, false)
    }

    fn read_ifd(
        &mut self,
        offset: usize,
        parent: u16,
        linked: bool,
    ) -> Result<(Directory<'a>, usize), Error> {
        let order = self.order;
        let layout = Layout {
            order,
            big: self.big,
        };
        let (head, size, tail) = layout.directory_sizes();
        let start = self.data.get(offset..).ok_or(INVALID)?;
        let n = if self.big {
            usize_of(order.long8(start)?)?
        } else {
            usize::from(order.short(start)?)
        };
        // Classic directories hold at most 65535 entries; so do these.
        if n > usize::from(u16::MAX) {
            return Err(LAYOUT);
        }
        let table = self.block(offset, head + n * size + tail)?;
        let next = usize_of(layout.offset(&table[head + n * size..])?)?;
        if next != 0 && !self.conversion && !linked {
            return Err(if parent == 0 {
                Error::Unsupported("multi-page TIFF")
            } else {
                LAYOUT
            });
        }
        let mut fields = Directory::new();
        let entries: Vec<&[u8]> = table[head..head + n * size].chunks_exact(size).collect();
        // A DNG commonly has SubIFDs ahead of its version tag.
        if entries
            .iter()
            .any(|entry| matches!(order.short(entry), Ok(50706 | 50707)))
        {
            return Err(Error::Unsupported("DNG/RAW"));
        }
        let value = if self.big { 12 } else { 8 };
        for (i, entry) in entries.iter().enumerate() {
            let tag = order.short(entry)?;
            let kind = order.short(&entry[2..])?;
            let count = if self.big {
                u32::try_from(order.long8(&entry[4..])?).map_err(|_| LAYOUT)?
            } else {
                order.long(&entry[4..])?
            };
            self.check_field(parent, tag, kind, count)?;
            let width = match kind {
                1 | 2 | 6 | 7 => 1,
                3 | 8 => 2,
                4 | 9 | 11 | 13 => 4,
                5 | 10 | 12 => 8,
                16..=18 if self.big => 8,
                _ => return Err(LAYOUT),
            };
            let len = (count as usize).checked_mul(width).ok_or(INVALID)?;
            let bytes = if len <= layout.inline() {
                &entry[value..value + len]
            } else {
                self.block(usize_of(layout.offset(&entry[value..])?)?, len)?
            };
            if parent == 0 && tag == 262 {
                if kind != 3 || count != 1 {
                    return Err(INVALID);
                }
                self.photo = offset + head + i * size + value;
            }
            if fields.insert(tag, Field { kind, count, bytes }).is_some() {
                return Err(LAYOUT);
            }
        }
        Ok((fields, next))
    }

    fn check_field(&self, parent: u16, tag: u16, kind: u16, count: u32) -> Result<(), Error> {
        match tag {
            EXIF_IFD | GPS_IFD if parent == 0 && matches!(kind, 4 | 13 | 16 | 18) && count == 1 => {
            }
            INTEROP_IFD
                if self.conversion
                    && parent == EXIF_IFD
                    && matches!(kind, 4 | 13 | 16 | 18)
                    && count == 1 => {}
            EXIF_IFD | GPS_IFD | INTEROP_IFD | 288 | 289 | 330 | 519..=521 => {
                return Err(LAYOUT);
            }
            37500 if self.conversion && kind == 7 => {}
            37500 => return Err(LAYOUT),
            513 | 514 if self.conversion && matches!(parent, 0 | THUMBNAIL_IFD) => {
                if !matches!(kind, 3 | 4) || count != 1 {
                    return Err(LAYOUT);
                }
            }
            513 | 514 => return Err(LAYOUT),
            273 if parent != 0 && self.conversion => return Err(LAYOUT),
            324 | 325 | 400 if self.conversion => return Err(LAYOUT),
            _ if matches!(kind, 13 | 18) => return Err(LAYOUT),
            _ if !self.conversion
                && matches!(kind, 4 | 9 | 16 | 17)
                && !known_integer(parent, tag) =>
            {
                return Err(LAYOUT);
            }
            _ => {}
        }
        Ok(())
    }

    fn children(&mut self, root: &mut Directory<'a>) -> Result<ChildDirectories<'a>, Error> {
        let mut children = BTreeMap::new();
        for tag in [EXIF_IFD, GPS_IFD] {
            if let Some(pointer) = root.remove(&tag) {
                let mut child = self.directory(usize_of(pointer.wide(self.order, 0)?)?, tag)?;
                if let Some(interop) = child.remove(&INTEROP_IFD) {
                    let offset = usize_of(interop.wide(self.order, 0)?)?;
                    children.insert(
                        INTEROP_IFD,
                        (interop.kind, self.directory(offset, INTEROP_IFD)?),
                    );
                }
                children.insert(tag, (pointer.kind, child));
            }
        }
        Ok(children)
    }

    fn check_ranges(self) -> Result<(), Error> {
        self.check_ranges_with(&BTreeMap::new())
    }

    /// Blocks must not overlap, and only zeros may lie between them, except
    /// for the leftover headers in `pages`: the first block of a later page,
    /// mapped to that page's directory. Writers such as Pillow append each
    /// page as a whole file and leave its header just ahead of the page.
    fn check_ranges_with(mut self, pages: &BTreeMap<usize, usize>) -> Result<(), Error> {
        let layout = Layout {
            order: self.order,
            big: self.big,
        };
        self.ranges.sort_unstable_by_key(|r| r.start);
        let zero = |bytes: &[u8]| bytes.iter().all(|&b| b == 0);
        let mut end = 0;
        for range in &self.ranges {
            if range.start < end {
                return Err(LAYOUT);
            }
            let mut gap = &self.data[end..range.start];
            if !zero(gap)
                && let Some(&directory) = pages.get(&range.start)
                && let Some(at) = gap.len().checked_sub(layout.header_len())
                && layout.points_to(&gap[at..], directory - (end + at))?
            {
                gap = &gap[..at];
            }
            if !zero(gap) {
                return Err(LAYOUT);
            }
            end = range.end;
        }
        if !zero(&self.data[end..]) {
            return Err(LAYOUT);
        }
        Ok(())
    }
}

// LONG can be an absolute pointer even when its type isn't IFD. Accept
// only numeric tags with known semantics in their respective namespaces.
fn known_integer(parent: u16, tag: u16) -> bool {
    match parent {
        0 => {
            matches!(
                tag,
                254 | 256 | 257 | 259 | 273 | 278 | 279 | 292 | 293 | 322
                    ..=328 | 33723 | 34377 | 34675
            )
        }
        34665 => matches!(tag, 34864..=34869 | 40962 | 40963 | 41492),
        _ => false,
    }
}

#[derive(Debug)]
pub struct Tiff<'a> {
    data: &'a [u8],
    order: Order,
    big: bool,
    retained: Directory<'a>,
    children: ChildDirectories<'a>,
    conversion: bool,
    pub dimensions: (u32, u32),
    photo: usize,
    depth: u32,
    samples: u32,
    planar: bool,
    pub scratch: u64,
}

impl<'a> Tiff<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, Error> {
        Self::parse_with_metadata(data, false)
    }

    /// Reparse a newly converted TIFF, allowing the EXIF fields the writer
    /// can carry. Source TIFFs still use the stricter rewrite policy.
    pub fn parse_conversion_output(data: &'a [u8]) -> Result<Self, Error> {
        Self::parse_with_metadata(data, true)
    }

    fn parse_with_metadata(data: &'a [u8], conversion: bool) -> Result<Self, Error> {
        let layout = Layout::parse(data)?;
        let Layout { order, big } = layout;
        let mut reader = Reader {
            data,
            order,
            big,
            ranges: Vec::new(),
            photo: 0,
            conversion,
        };
        reader.block(0, layout.header_len())?;
        let mut retained = reader.directory(usize_of(layout.first(data)?)?, 0)?;
        if conversion
            && [254, 284, 513, 514, 529, 530, 531]
                .iter()
                .any(|tag| retained.contains_key(tag))
        {
            return Err(LAYOUT);
        }
        let children = reader.children(&mut retained)?;
        let scalar = |tag, default| match retained.get(&tag) {
            None => Ok(default),
            Some(f) if f.count == 1 => f.number(order, 0),
            _ => Err(INVALID),
        };
        let width = scalar(256, 0)?;
        let height = scalar(257, 0)?;
        if width == 0 || height == 0 {
            return Err(INVALID);
        }
        let compression = scalar(259, 1)?;
        if matches!(compression, 6 | 7) || retained.contains_key(&347) {
            return Err(LAYOUT);
        }
        let samples = scalar(277, 1)?;
        let photo = scalar(262, 99)?;
        if !matches!((photo, samples), (0 | 1 | 3, 1) | (1, 2) | (2, 3 | 4))
            || scalar(266, 1)? != 1
            || !matches!(scalar(317, 1)?, 1 | 2)
            || !matches!(scalar(284, 1)?, 1 | 2)
        {
            return Err(Error::Unsupported("TIFF sample layout"));
        }
        let planar = scalar(284, 1)? == 2;
        let bits = *retained.get(&258).ok_or(INVALID)?;
        let depth = bits.number(order, 0)?;
        if !matches!(depth, 8 | 16) {
            return Err(Error::Unsupported("TIFF sample depth"));
        }
        for (tag, expected) in [(258, depth), (339, 1)] {
            if let Some(f) = retained.get(&tag)
                && ((f.count != 1 && f.count != samples)
                    || (0..f.count).any(|i| f.number(order, i as usize).ok() != Some(expected)))
            {
                return Err(Error::Unsupported("TIFF sample format"));
            }
        }
        if photo == 3
            && !retained
                .get(&320)
                .is_some_and(|f| f.kind == 3 && f.count == 3 << depth)
        {
            return Err(INVALID);
        }
        if let Some(extra) = retained.get(&338)
            && (!matches!(samples, 2 | 4) || extra.count != 1 || extra.number(order, 0)? > 2)
        {
            return Err(LAYOUT);
        }
        if samples == 2
            && !matches!(retained.get(&338), Some(extra) if extra.number(order, 0)? == 2)
        {
            return Err(LAYOUT);
        }
        let tiled = retained.contains_key(&324);
        let (offset_tag, count_tag, cols, rows) = if tiled {
            if [273, 278, 279].iter().any(|tag| retained.contains_key(tag)) {
                return Err(LAYOUT);
            }
            (324, 325, scalar(322, 0)?, scalar(323, 0)?)
        } else {
            if [322, 323, 325].iter().any(|tag| retained.contains_key(tag)) {
                return Err(LAYOUT);
            }
            (273, 279, width, scalar(278, height)?.min(height))
        };
        if rows == 0 || cols == 0 {
            return Err(INVALID);
        }
        let planes = if planar { samples } else { 1 };
        let count = width
            .div_ceil(cols)
            .checked_mul(height.div_ceil(rows))
            .and_then(|n| n.checked_mul(planes))
            .ok_or(INVALID)?;
        let offsets = retained.get(&offset_tag).ok_or(INVALID)?;
        let counts = retained.get(&count_tag).ok_or(INVALID)?;
        if offsets.count != count || counts.count != count {
            return Err(INVALID);
        }
        if count > 1_048_576 {
            return Err(LAYOUT);
        }
        let scratch = u64::from(cols) * u64::from(rows);
        let scratch = scratch.saturating_mul(u64::from(samples / planes * depth / 8));
        if scratch > u64::from(u32::MAX) {
            return Err(LAYOUT);
        }
        for index in 0..count as usize {
            let len = usize_of(counts.wide(order, index)?)?;
            // The uncompressed TIFF reader can otherwise read into the next
            // value block if the declared strip length is too short.
            if compression == 1 {
                let rows_in_chunk = if tiled {
                    rows
                } else {
                    let strip = index as u32 % height.div_ceil(rows);
                    rows.min(height - strip * rows)
                };
                let expected = u64::from(cols)
                    * u64::from(rows_in_chunk)
                    * u64::from(samples / planes * depth / 8);
                if len as u64 != expected {
                    return Err(INVALID);
                }
            }
            if len == 0 {
                return Err(INVALID);
            }
            reader.block(usize_of(offsets.wide(order, index)?)?, len)?;
        }
        let photo = reader.photo;
        reader.check_ranges()?;
        for tag in STORAGE {
            retained.remove(&tag);
        }
        Ok(Self {
            data,
            order,
            big,
            retained,
            children,
            conversion,
            dimensions: (width, height),
            photo,
            depth,
            samples,
            planar,
            scratch,
        })
    }

    fn retained_fields(&self, strip: bool) -> impl Iterator<Item = (&u16, &Field<'a>)> {
        self.retained
            .iter()
            .filter(move |&(&tag, _)| tag != C2PA && (!strip || !descriptive(tag)))
    }

    /// Whether the file carries a Content Credential.
    pub fn has_credentials(&self) -> bool {
        self.retained.contains_key(&C2PA)
    }

    pub fn metadata_equal(&self, other: &Tiff<'_>, strip: bool) -> bool {
        self.order == other.order
            && self.big == other.big
            && self.retained_fields(strip).eq(other.retained.iter())
            && if strip {
                other.children.is_empty()
            } else {
                self.children == other.children
            }
    }

    pub fn has_removable_metadata(&self) -> bool {
        !self.children.is_empty() || self.retained.keys().any(|&tag| descriptive(tag))
    }

    pub fn decode(&self, budget: u64) -> Result<Vec<u8>, Error> {
        // Request raw indices / white-is-zero samples as single-channel data.
        // This avoids palette expansion and the decoder's luminance inversion.
        let mut input = self.data.to_vec();
        let photo = &mut input[self.photo..self.photo + 2];
        if matches!(self.order.short(photo)?, 0 | 3) {
            photo.copy_from_slice(&self.order.put16(1));
        }
        let decode_err = |e: tiff::TiffError| Error::Decode(e.to_string());
        let mut limits = Limits::default();
        limits.decoding_buffer_size = usize::try_from(budget).unwrap_or(usize::MAX);
        limits.intermediate_buffer_size = limits.decoding_buffer_size;
        let mut decoder = Decoder::new(Cursor::new(input))
            .map_err(decode_err)?
            .with_limits(limits);
        let (width, height) = self.dimensions;
        let size = u64::from(width) * u64::from(height);
        let size = size
            .checked_mul(u64::from(self.samples * self.depth / 8))
            .ok_or(INVALID)?;
        if size > budget || self.scratch > budget {
            return Err(INVALID);
        }
        let mut samples = vec![0; usize::try_from(size).map_err(|_| INVALID)?];
        let layout = decoder.image_buffer_layout().map_err(decode_err)?;
        if layout.complete_len != samples.len() {
            return Err(INVALID);
        }
        decoder.read_image_bytes(&mut samples).map_err(decode_err)?;
        if self.depth == 16 && (self.order == Order::Little) != cfg!(target_endian = "little") {
            for sample in samples.as_chunks_mut::<2>().0 {
                sample.swap(0, 1)
            }
        }
        Ok(samples)
    }

    pub fn optimize(
        &self,
        budget: u64,
        strip: bool,
        cancelled: impl Fn() -> bool,
    ) -> Result<Vec<u8>, Error> {
        let samples = self.decode(budget)?;
        self.smallest(samples, self.dimensions, self.planar, strip, cancelled)
    }

    /// Deflate with and without the horizontal predictor; keep the smaller.
    fn smallest(
        &self,
        mut samples: Vec<u8>,
        size: (u32, u32),
        planar: bool,
        strip: bool,
        cancelled: impl Fn() -> bool,
    ) -> Result<Vec<u8>, Error> {
        if self.conversion {
            return Err(LAYOUT);
        }
        let plain = self.encode(&samples, size, planar, 1, strip)?;
        if cancelled() {
            return Err(Error::Cancelled);
        }
        let channels = if planar { 1 } else { self.samples as usize };
        predict(&mut samples, size.0, channels, self.depth, self.order)?;
        let predicted = self.encode(&samples, size, planar, 2, strip)?;
        Ok(if predicted.len() < plain.len() {
            predicted
        } else {
            plain
        })
    }

    /// The Orientation tag (274), if present.
    pub fn orientation(&self) -> Option<u16> {
        let field = self.retained.get(&274)?;
        (field.count == 1)
            .then(|| field.number(self.order, 0).ok())
            .flatten()
            .and_then(|v| u16::try_from(v).ok())
    }

    /// Compare EXIF values independently of byte order and directory offsets.
    pub fn matches_conversion_exif(&self, source: Option<&[u8]>) -> Result<bool, Error> {
        Ok(self.exif_matches(&Exif::parse(source)?))
    }

    fn exif_matches(&self, source: &Exif<'_>) -> bool {
        let equal = |actual: Option<&Field<'_>>, expected: &Field<'_>| {
            actual.is_some_and(|field| {
                field.kind == expected.kind
                    && field.count == expected.count
                    && field.bytes == expected.little_endian(source.order).as_ref()
            })
        };
        self.order == Order::Little
            && self.orientation() == Some(1)
            && self
                .retained
                .keys()
                .filter(|&&tag| exif_root_tag(tag) && !matches!(tag, 700 | 34675))
                .count()
                == source
                    .root
                    .keys()
                    .filter(|&&tag| !matches!(tag, 700 | 34675))
                    .count()
            && source
                .root
                .iter()
                .all(|(tag, field)| equal(self.retained.get(tag), field))
            && self.children.len() == source.children.len()
            && source.children.iter().all(|(tag, (kind, expected))| {
                self.children.get(tag).is_some_and(|(actual_kind, actual)| {
                    kind == actual_kind
                        && actual.len() == expected.len()
                        && expected
                            .iter()
                            .all(|(tag, field)| equal(actual.get(tag), field))
                })
            })
    }

    pub fn check_conversion_metadata(
        &self,
        source: &Metadata,
    ) -> Result<ConversionMetadataCheck, Error> {
        let exif = Exif::parse(source.exif.as_deref())?;
        let matches_payload = |tag, separate: Option<&[u8]>| {
            let expected = separate.or_else(|| exif.root.get(&tag).map(|field| field.bytes));
            self.retained.get(&tag).map(|field| field.bytes) == expected
        };
        Ok(ConversionMetadataCheck {
            icc_matches: matches_payload(34675, source.icc.as_deref()),
            exif_matches: self.exif_matches(&exif),
            xmp_matches: matches_payload(700, source.xmp.as_deref()),
            thumbnail_dropped: exif.thumbnail,
        })
    }

    pub fn conversion_metadata(&self, strip: bool) -> Result<Metadata, Error> {
        let payload = |tag| self.retained.get(&tag).map(|field| field.bytes.to_vec());
        let mut metadata = Metadata {
            icc: payload(34675),
            ..Metadata::default()
        };
        if strip {
            return Ok(metadata);
        }
        metadata.xmp = payload(700);
        let mut fields: Directory<'_> = self
            .retained
            .iter()
            .filter(|&(&tag, _)| {
                if self.conversion {
                    (exif_root_tag(tag) || tag == 274) && !matches!(tag, 700 | 34675)
                } else {
                    matches!(tag, 270..=274 | 282 | 283 | 296 | 305 | 306 | 315 | 33432)
                }
            })
            .map(|(&tag, &field)| (tag, field))
            .collect();
        if !fields.is_empty() || !self.children.is_empty() {
            let order = self.order;
            // EXIF is always classic TIFF: BigTIFF pointers become LONG or
            // IFD, and 64-bit values cannot be carried.
            if fields
                .values()
                .chain(self.children.values().flat_map(|(_, child)| child.values()))
                .any(|field| matches!(field.kind, 16..=18))
            {
                return Err(LAYOUT);
            }
            let children: ChildDirectories<'_> = self
                .children
                .iter()
                .map(|(&tag, (kind, child))| {
                    let kind = match kind {
                        16 => 4,
                        18 => 13,
                        kind => *kind,
                    };
                    (tag, (kind, child.clone()))
                })
                .collect();
            let mut out = match order {
                Order::Little => b"II*\0\0\0\0\0".to_vec(),
                Order::Big => b"MM\0*\0\0\0\0".to_vec(),
            };
            let pointers =
                write_children(&mut out, Layout { order, big: false }, order, &children)?;
            for (tag, kind, bytes) in &pointers {
                fields.insert(
                    *tag,
                    Field {
                        kind: *kind,
                        count: 1,
                        bytes,
                    },
                );
            }
            let root = write_directory(&mut out, order, &fields)?;
            out[4..8].copy_from_slice(&order.put32(root));
            metadata.exif = Some(out);
        }
        Ok(metadata)
    }

    fn stored_photometric(&self) -> Result<u16, Error> {
        self.order
            .short(self.data.get(self.photo..).ok_or(INVALID)?)
    }

    /// Interleaved samples on the 16-bit scale and the stored depth. Palette
    /// and white-is-zero images, and premultiplied alpha, are not resampled.
    pub fn samples(&self, budget: u64) -> Result<(Samples, u32), Error> {
        if matches!(self.stored_photometric()?, 0 | 3) {
            return Err(Error::Unsupported(
                "palette or white-is-zero TIFF cannot be resized",
            ));
        }
        if let Some(extra) = self.retained.get(&338)
            && extra.number(self.order, 0)? == 1
        {
            return Err(Error::Unsupported(
                "TIFF with premultiplied alpha cannot be resized",
            ));
        }
        let bytes = self.decode(budget)?;
        let values: Vec<u16> = if self.depth == 8 {
            bytes.iter().map(|&v| from8(v)).collect()
        } else {
            bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| self.order.short(b))
                .collect::<Result<_, _>>()?
        };
        let channels = self.samples as usize;
        let data = if self.planar {
            let plane = values.len() / channels;
            (0..plane)
                .flat_map(|i| (0..channels).map(move |c| (c, i)))
                .map(|(c, i)| values[c * plane + i])
                .collect()
        } else {
            values
        };
        Ok((
            Samples {
                width: self.dimensions.0,
                height: self.dimensions.1,
                channels,
                alpha: matches!(channels, 2 | 4),
                data,
            },
            self.depth,
        ))
    }

    /// A TIFF of `image` (interleaved, already at this file's depth) with
    /// this file's tags and EXIF/GPS directories.
    pub fn resized(
        &self,
        image: &Samples,
        strip: bool,
        cancelled: impl Fn() -> bool,
    ) -> Result<Vec<u8>, Error> {
        if image.channels != self.samples as usize {
            return Err(INVALID);
        }
        let bytes = if self.depth == 8 {
            image.data.iter().map(|&v| to8(v)).collect()
        } else {
            image
                .data
                .iter()
                .flat_map(|&v| self.order.put16(v))
                .collect()
        };
        self.smallest(bytes, (image.width, image.height), false, strip, cancelled)
    }

    fn encode(
        &self,
        samples: &[u8],
        size: (u32, u32),
        planar: bool,
        predictor: u16,
        strip: bool,
    ) -> Result<Vec<u8>, Error> {
        let order = self.order;
        let layout = Layout {
            order,
            big: self.big,
        };
        let mut out = self.data[..layout.header_len()].to_vec();
        let planes = if planar { self.samples } else { 1 };
        let mut offsets = Vec::new();
        let mut counts = Vec::new();
        for plane in samples.chunks_exact(samples.len() / planes as usize) {
            let start = align_wide(&mut out);
            offsets.extend(layout.put_offset(start)?);
            let mut writer = ZlibEncoder::new(&mut out, Compression::best());
            writer
                .write_all(plane)
                .and_then(|_| writer.finish())
                .map_err(|e| Error::Encode(e.to_string()))?;
            counts.extend(layout.put_offset(out.len() as u64 - start)?);
        }
        // BigTIFF strip offsets and sizes are LONG8.
        let long = if self.big { 16 } else { 4 };
        let mut fields: Directory<'_> = self
            .retained_fields(strip)
            .map(|(&tag, &field)| (tag, field))
            .collect();
        let compression = order.put16(8);
        let prediction = order.put16(predictor);
        let rows = order.put32(size.1);
        let width = order.put32(size.0);
        let chunky = order.put16(1);
        if size != self.dimensions {
            fields.insert(
                256,
                Field {
                    kind: 4,
                    count: 1,
                    bytes: &width,
                },
            );
            fields.insert(
                257,
                Field {
                    kind: 4,
                    count: 1,
                    bytes: &rows,
                },
            );
        }
        if !planar && fields.contains_key(&284) {
            fields.insert(
                284,
                Field {
                    kind: 3,
                    count: 1,
                    bytes: &chunky,
                },
            );
        }
        for (tag, kind, count, bytes) in [
            (259, 3, 1, &compression[..]),
            (273, long, planes, &offsets),
            (278, 4, 1, &rows),
            (279, long, planes, &counts),
            (317, 3, 1, &prediction[..]),
        ] {
            fields.insert(tag, Field { kind, count, bytes });
        }
        let mut pointers = Vec::new();
        if !strip {
            for (&tag, (kind, child)) in &self.children {
                let offset = write_ifd(&mut out, layout, child)?;
                let bytes = if matches!(kind, 16 | 18) {
                    order.put64(offset).to_vec()
                } else {
                    order
                        .put32(u32::try_from(offset).map_err(|_| INVALID)?)
                        .to_vec()
                };
                pointers.push((tag, *kind, bytes));
            }
        }
        for (tag, kind, bytes) in &pointers {
            fields.insert(
                *tag,
                Field {
                    kind: *kind,
                    count: 1,
                    bytes,
                },
            );
        }
        let root = write_ifd(&mut out, layout, &fields)?;
        layout.set_first(&mut out, root)?;
        Ok(out)
    }
}

/// EXIF fields from IFD0 that can coexist with the new raster's image tags.
fn exif_root_tag(tag: u16) -> bool {
    !matches!(
        tag,
        254 | 256..=259 | 262 | 273 | 274 | 277..=279 | 284 | 317 | 338 | 513 | 514 | 529..=531
    )
}

#[derive(Debug)]
pub struct ConversionMetadataCheck {
    pub icc_matches: bool,
    pub exif_matches: bool,
    pub xmp_matches: bool,
    pub thumbnail_dropped: bool,
}

struct Exif<'a> {
    order: Order,
    root: Directory<'a>,
    children: ChildDirectories<'a>,
    thumbnail: bool,
}

impl<'a> Exif<'a> {
    fn parse(data: Option<&'a [u8]>) -> Result<Self, Error> {
        let Some(data) = data else {
            return Ok(Self {
                order: Order::Little,
                root: Directory::new(),
                children: BTreeMap::new(),
                thumbnail: false,
            });
        };
        let header = data.first_chunk::<8>().ok_or(LAYOUT)?;
        let order = match &header[..4] {
            b"II*\0" => Order::Little,
            b"MM\0*" => Order::Big,
            _ => return Err(LAYOUT),
        };
        let mut reader = Reader {
            order,
            big: false,
            data,
            ranges: Vec::new(),
            photo: 0,
            conversion: true,
        };
        reader.block(0, 8)?;
        let (mut root, next) = reader.read_directory(order.long(&header[4..])? as usize, 0)?;
        let children = reader.children(&mut root)?;
        if let Some(orientation) = root.remove(&274)
            && (orientation.kind != 3
                || orientation.count != 1
                || !matches!(orientation.number(order, 0)?, 1..=8))
        {
            return Err(LAYOUT);
        }
        let mut thumbnail = false;
        if next != 0 {
            let fields = reader.directory(next, THUMBNAIL_IFD)?;
            match (fields.get(&513), fields.get(&514)) {
                (Some(offset), Some(size)) => {
                    let offset = offset.number(order, 0)? as usize;
                    let size = size.number(order, 0)? as usize;
                    if !reader.block(offset, size)?.starts_with(b"\xff\xd8") {
                        return Err(LAYOUT);
                    }
                    thumbnail = true;
                }
                (None, None) => {}
                _ => return Err(LAYOUT),
            }
        }
        root.retain(|&tag, _| exif_root_tag(tag));
        reader.check_ranges()?;
        Ok(Self {
            order,
            root,
            children,
            thumbnail,
        })
    }
}

fn predict(
    bytes: &mut [u8],
    width: u32,
    channels: usize,
    depth: u32,
    order: Order,
) -> Result<(), Error> {
    let stride = channels * (depth as usize / 8);
    let row = (width as usize).checked_mul(stride).ok_or(INVALID)?;
    if row == 0 || !bytes.len().is_multiple_of(row) {
        return Err(INVALID);
    }
    for line in bytes.chunks_exact_mut(row) {
        if depth == 8 {
            for i in (stride..line.len()).rev() {
                line[i] = line[i].wrapping_sub(line[i - stride]);
            }
        } else {
            for i in (stride..line.len()).step_by(2).rev() {
                let delta = order
                    .short(&line[i..])?
                    .wrapping_sub(order.short(&line[i - stride..])?);
                line[i..i + 2].copy_from_slice(&order.put16(delta));
            }
        }
    }
    Ok(())
}

fn deflate_strip(samples: &[u8]) -> Result<Vec<u8>, Error> {
    let mut writer = ZlibEncoder::new(Vec::new(), Compression::best());
    writer
        .write_all(samples)
        .and_then(|_| writer.finish())
        .map_err(|error| Error::Encode(error.to_string()))
}

/// Write a new little-endian TIFF with an interleaved Deflate strip: classic
/// TIFF, or BigTIFF when the file would not fit in classic TIFF's 4 GiB.
pub fn encode(
    image: &Samples,
    depth: u32,
    metadata: &Metadata,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<u8>, Error> {
    encode_within(image, depth, metadata, cancelled, u64::from(u32::MAX))
}

/// [`encode`], switching to BigTIFF above `classic_limit` bytes (lowered
/// only by tests).
fn encode_within(
    image: &Samples,
    depth: u32,
    metadata: &Metadata,
    cancelled: impl Fn() -> bool,
    classic_limit: u64,
) -> Result<Vec<u8>, Error> {
    if !matches!(
        (image.channels, image.alpha),
        (1 | 3, false) | (2 | 4, true)
    ) || !matches!(depth, 8 | 16)
        || image.width == 0
        || image.height == 0
    {
        return Err(INVALID);
    }
    let samples = (image.width as usize)
        .checked_mul(image.height as usize)
        .and_then(|pixels| pixels.checked_mul(image.channels))
        .ok_or(INVALID)?;
    if samples != image.data.len() {
        return Err(INVALID);
    }
    let exif = Exif::parse(metadata.exif.as_deref()).map_err(|_| LAYOUT)?;
    if cancelled() {
        return Err(Error::Cancelled);
    }
    let mut pixels: Vec<u8> = if depth == 8 {
        image.data.iter().map(|&v| to8(v)).collect()
    } else {
        image.data.iter().flat_map(|&v| v.to_le_bytes()).collect()
    };
    let plain = deflate_strip(&pixels)?;
    if cancelled() {
        return Err(Error::Cancelled);
    }
    let order = Order::Little;
    predict(&mut pixels, image.width, image.channels, depth, order)?;
    let predicted = deflate_strip(&pixels)?;
    let (strip, predictor) = if predicted.len() < plain.len() {
        (predicted, 2u16)
    } else {
        (plain, 1u16)
    };
    drop(pixels);

    // Everything but the strip is small: metadata, directories, padding.
    let payloads = [&metadata.icc, &metadata.xmp, &metadata.exif]
        .into_iter()
        .flatten()
        .map(Vec::len)
        .sum::<usize>();
    let big = (strip.len() + payloads) as u64 + 65_536 > classic_limit;
    let layout = Layout { order, big };
    // Classic TIFF: the strip first. BigTIFF: the directories first, so EXIF
    // pointers keep their 32-bit types, and the strip after them.
    let mut out = if big {
        b"II+\0\x08\0\0\0\0\0\0\0\0\0\0\0".to_vec()
    } else {
        b"II*\0\0\0\0\0".to_vec()
    };
    let (offset, size, long) = if big {
        (
            0u64.to_le_bytes().to_vec(),
            (strip.len() as u64).to_le_bytes().to_vec(),
            16,
        )
    } else {
        let offset = (out.len() as u32).to_le_bytes().to_vec();
        let size = u32::try_from(strip.len()).map_err(|_| INVALID)?;
        out.extend(&strip);
        (offset, size.to_le_bytes().to_vec(), 4)
    };
    let width = image.width.to_le_bytes();
    let height = image.height.to_le_bytes();
    let channels = (image.channels as u16).to_le_bytes();
    let bits = (depth as u16).to_le_bytes().repeat(image.channels);
    let photometric = if image.channels <= 2 { 1u16 } else { 2u16 }.to_le_bytes();
    let predictor = predictor.to_le_bytes();
    let mut root = Directory::new();
    for (tag, kind, count, bytes) in [
        (256, 4, 1, &width[..]),
        (257, 4, 1, &height),
        (258, 3, image.channels as u32, &bits),
        (259, 3, 1, &[8, 0]),
        (262, 3, 1, &photometric),
        (273, long, 1, &offset),
        (274, 3, 1, &[1, 0]),
        (277, 3, 1, &channels),
        (278, 4, 1, &height),
        (279, long, 1, &size),
        (317, 3, 1, &predictor),
    ] {
        root.insert(tag, Field { kind, count, bytes });
    }
    if image.alpha {
        root.insert(
            338,
            Field {
                kind: 3,
                count: 1,
                bytes: &[2, 0],
            },
        );
    }
    for (tag, kind, payload) in [
        (34675, 7, metadata.icc.as_deref()),
        (700, 1, metadata.xmp.as_deref()),
    ] {
        if let Some(bytes) = payload {
            let count = u32::try_from(bytes.len()).map_err(|_| LAYOUT)?;
            root.insert(tag, Field { kind, count, bytes });
        }
    }
    let exif_root = little_endian_fields(&exif.root, exif.order);
    for (tag, field) in borrow_fields(&exif_root) {
        if root
            .insert(tag, field)
            .is_some_and(|existing| existing.bytes != field.bytes)
        {
            return Err(LAYOUT);
        }
    }
    let pointers = write_children(&mut out, layout, exif.order, &exif.children)?;
    for (tag, kind, bytes) in &pointers {
        root.insert(
            *tag,
            Field {
                kind: *kind,
                count: 1,
                bytes,
            },
        );
    }
    let strip_entry = root.keys().position(|&tag| tag == 273).ok_or(INVALID)?;
    let table = write_ifd(&mut out, layout, &root)?;
    layout.set_first(&mut out, table)?;
    if big {
        // StripOffsets is inline in its root entry: point it at the strip.
        let at = usize_of(table)? + 8 + strip_entry * 20 + 12;
        let start = align_wide(&mut out);
        out[at..at + 8].copy_from_slice(&start.to_le_bytes());
        out.extend(strip);
    }
    Ok(out)
}

type ChildPointer = (u16, u16, [u8; 4]);

fn write_children(
    out: &mut Vec<u8>,
    layout: Layout,
    source_order: Order,
    children: &ChildDirectories<'_>,
) -> Result<Vec<ChildPointer>, Error> {
    let order = layout.order;
    let write = |out: &mut Vec<u8>, fields: &Directory<'_>, interop: Option<&(u16, [u8; 4])>| {
        let converted;
        let mut fields = if order == source_order {
            fields.clone()
        } else {
            converted = little_endian_fields(fields, source_order);
            borrow_fields(&converted).collect()
        };
        if let Some((kind, bytes)) = interop {
            fields.insert(
                INTEROP_IFD,
                Field {
                    kind: *kind,
                    count: 1,
                    bytes,
                },
            );
        }
        // Pointers keep their 32-bit types; directories are written before
        // any data that could pass 4 GiB.
        let offset = write_ifd(out, layout, &fields)?;
        u32::try_from(offset)
            .map(|offset| order.put32(offset))
            .map_err(|_| INVALID)
    };
    let interop = children
        .get(&INTEROP_IFD)
        .map(|(kind, fields)| write(out, fields, None).map(|offset| (*kind, offset)))
        .transpose()?;
    let mut pointers = Vec::new();
    for (&tag, (kind, fields)) in children {
        if tag != INTEROP_IFD {
            let nested = interop.as_ref().filter(|_| tag == EXIF_IFD);
            pointers.push((tag, *kind, write(out, fields, nested)?));
        }
    }
    Ok(pointers)
}

fn little_endian_fields<'a>(
    fields: &Directory<'a>,
    order: Order,
) -> Vec<(u16, u16, u32, Cow<'a, [u8]>)> {
    fields
        .iter()
        .map(|(&tag, field)| (tag, field.kind, field.count, field.little_endian(order)))
        .collect()
}

fn borrow_fields<'a>(
    fields: &'a [(u16, u16, u32, Cow<'_, [u8]>)],
) -> impl Iterator<Item = (u16, Field<'a>)> {
    fields.iter().map(|(tag, kind, count, bytes)| {
        (
            *tag,
            Field {
                kind: *kind,
                count: *count,
                bytes,
            },
        )
    })
}

fn align_wide(out: &mut Vec<u8>) -> u64 {
    if !out.len().is_multiple_of(2) {
        out.push(0)
    }
    out.len() as u64
}

fn write_directory(out: &mut Vec<u8>, order: Order, fields: &Directory<'_>) -> Result<u32, Error> {
    let offset = write_ifd(out, Layout { order, big: false }, fields)?;
    u32::try_from(offset).map_err(|_| INVALID)
}

/// Append a directory with its out-of-line values; returns its offset.
fn write_ifd(out: &mut Vec<u8>, layout: Layout, fields: &Directory<'_>) -> Result<u64, Error> {
    let order = layout.order;
    let n = u16::try_from(fields.len()).map_err(|_| LAYOUT)?;
    let mut table = if layout.big {
        order.put64(u64::from(n)).to_vec()
    } else {
        order.put16(n).to_vec()
    };
    let inline = layout.inline();
    for (&tag, f) in fields {
        table.extend(order.put16(tag));
        table.extend(order.put16(f.kind));
        if layout.big {
            table.extend(order.put64(u64::from(f.count)));
        } else {
            table.extend(order.put32(f.count));
        }
        if f.bytes.len() <= inline {
            table.extend_from_slice(f.bytes);
            table.resize(table.len() + inline - f.bytes.len(), 0);
        } else {
            table.extend(layout.put_offset(align_wide(out))?);
            out.extend_from_slice(f.bytes);
        }
    }
    let offset = align_wide(out);
    out.extend(table);
    out.extend(vec![0; layout.directory_sizes().2]);
    Ok(offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(channels: usize, depth: u32) -> Samples {
        Samples {
            width: 128,
            height: 8,
            channels,
            alpha: matches!(channels, 2 | 4),
            data: (0..1024)
                .flat_map(|i| (0..channels).map(move |channel| (i * 17 + channel * 7) as u16))
                .map(|v| if depth == 8 { from8(v as u8) } else { v })
                .collect(),
        }
    }

    #[test]
    fn writer_round_trips_interleaved_samples_with_either_predictor() {
        for channels in 1..=4 {
            for depth in [8, 16] {
                let mut image = gradient(channels, depth);
                for predictor in [2, 1] {
                    if predictor == 1 {
                        image.width = 1;
                        image.height = 1024;
                    }
                    let bytes =
                        encode(&image, depth, &Metadata::default(), || false).expect("write TIFF");
                    let root = Order::Little.long(&bytes[4..]).expect("IFD offset") as usize;
                    let mut reader = Reader {
                        order: Order::Little,
                        big: false,
                        data: &bytes,
                        ranges: Vec::new(),
                        photo: 0,
                        conversion: false,
                    };
                    let fields = reader.directory(root, 0).expect("IFD fields");
                    let tag = |id| fields[&id].number(Order::Little, 0).expect("tag value");
                    assert_eq!(tag(259), 8);
                    assert_eq!(tag(317), predictor);
                    if image.alpha {
                        assert_eq!(tag(338), 2);
                    }
                    let (back, stored_depth) = Tiff::parse(&bytes)
                        .expect("parse TIFF")
                        .samples(64 << 20)
                        .expect("TIFF samples");
                    assert_eq!(stored_depth, depth);
                    assert_eq!((back.channels, back.alpha), (image.channels, image.alpha));
                    assert!(back.same_pixels(&image));
                }
            }
        }
    }

    #[test]
    fn writer_relocates_big_endian_exif_and_gps() {
        let exif = b"MM\0*\0\0\0\x08\0\x02\x87\x69\0\x04\0\0\0\x01\0\0\0\x26\x88\x25\0\x04\0\0\0\x01\0\0\0\x38\0\0\0\0\0\x01\xa0\x02\0\x04\0\0\0\x01\0\0\x01\x80\0\0\0\0\0\x01\0\x06\0\x05\0\0\0\x01\0\0\0\x4a\0\0\0\0\0\0\0\x12\0\0\0\x03";
        let metadata = Metadata {
            icc: Some(vec![1, 2, 3, 4, 5]),
            exif: Some(exif.to_vec()),
            xmp: Some(b"<xmp/>".to_vec()),
        };
        let bytes = encode(&gradient(3, 16), 16, &metadata, || false).expect("write TIFF");
        let tiff = Tiff::parse(&bytes).expect("parse TIFF");
        assert!(bytes.starts_with(b"II*\0"));
        assert_eq!(tiff.orientation(), Some(1));
        assert!(
            tiff.matches_conversion_exif(Some(exif))
                .expect("compare EXIF")
        );
        assert!(
            !tiff
                .matches_conversion_exif(None)
                .expect("compare absent EXIF")
        );
        assert_eq!(
            tiff.children[&34665].1[&40962]
                .number(Order::Little, 0)
                .expect("EXIF pixel width"),
            384
        );
        assert_eq!(
            tiff.children[&34853].1[&6].bytes,
            &[18, 0, 0, 0, 3, 0, 0, 0]
        );
        let carried = tiff.conversion_metadata(false).expect("TIFF metadata");
        assert_eq!(carried.icc, metadata.icc);
        assert_eq!(carried.xmp, metadata.xmp);
    }

    #[test]
    fn writer_switches_to_bigtiff_past_the_classic_limit() {
        let exif = b"MM\0*\0\0\0\x08\0\x02\x87\x69\0\x04\0\0\0\x01\0\0\0\x26\x88\x25\0\x04\0\0\0\x01\0\0\0\x38\0\0\0\0\0\x01\xa0\x02\0\x04\0\0\0\x01\0\0\x01\x80\0\0\0\0\0\x01\0\x06\0\x05\0\0\0\x01\0\0\0\x4a\0\0\0\0\0\0\0\x12\0\0\0\x03";
        let metadata = Metadata {
            icc: Some(vec![1, 2, 3, 4, 5]),
            exif: Some(exif.to_vec()),
            xmp: Some(b"<xmp/>".to_vec()),
        };
        let image = gradient(3, 16);
        let classic = encode_within(&image, 16, &metadata, || false, u64::MAX).expect("classic");
        assert!(classic.starts_with(b"II*\0"));
        let bytes = encode_within(&image, 16, &metadata, || false, 0).expect("write BigTIFF");
        assert!(bytes.starts_with(b"II+\0\x08\0\0\0"));
        let tiff = Tiff::parse_conversion_output(&bytes).expect("parse BigTIFF");
        assert!(tiff.big);
        let check = tiff.check_conversion_metadata(&metadata).expect("check");
        assert!(check.icc_matches && check.exif_matches && check.xmp_matches);
        let (back, depth) = tiff.samples(64 << 20).expect("BigTIFF samples");
        assert_eq!(depth, 16);
        assert!(back.same_pixels(&image));
    }

    #[test]
    fn writer_rejects_malformed_samples_and_metadata() {
        let metadata = Metadata::default();
        let mut image = gradient(3, 8);
        assert!(encode(&image, 12, &metadata, || false).is_err());
        assert!(matches!(
            encode(&image, 8, &metadata, || true),
            Err(Error::Cancelled)
        ));
        image.width = 0;
        assert!(encode(&image, 8, &metadata, || false).is_err());
        image.width = u32::MAX;
        assert!(encode(&image, 8, &metadata, || false).is_err());
        image.width = 128;
        image.alpha = true;
        assert!(encode(&image, 8, &metadata, || false).is_err());
        image.alpha = false;
        image.data.pop();
        assert!(encode(&image, 8, &metadata, || false).is_err());

        let image = gradient(3, 8);
        let invalid_exif = b"II*\0\x08\0\0\0\x01\0\x69\x87\x04\0\x01\0\0\0\xff\xff\xff\xff\0\0\0\0";
        for len in 0..=invalid_exif.len() {
            let metadata = Metadata {
                exif: Some(invalid_exif[..len].to_vec()),
                ..Metadata::default()
            };
            assert!(encode(&image, 8, &metadata, || false).is_err());
        }
    }
}
