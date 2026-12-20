//! Classic TIFF. Read and relocate a bounded directory tree separately from
//! sample decoding. The decoder never decides which metadata survives.
use std::collections::BTreeMap;
use std::io::{Cursor, Write};
use std::ops::Range;

use super::{Error, Metadata};
use crate::resize::{Samples, from8, to8};
use flate2::{Compression, write::ZlibEncoder};
use tiff::decoder::{Decoder, Limits};

const INVALID: Error = Error::Invalid("TIFF");
const LAYOUT: Error = Error::Layout("unrelocatable TIFF metadata");
const STORAGE: [u16; 9] = [259, 273, 278, 279, 317, 322, 323, 324, 325];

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
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
struct Field<'a> {
    kind: u16,
    count: u32,
    bytes: &'a [u8],
}
type Directory<'a> = BTreeMap<u16, Field<'a>>;

impl Field<'_> {
    fn number(self, order: Order, index: usize) -> Result<u32, Error> {
        if index >= self.count as usize {
            return Err(INVALID);
        }
        match self.kind {
            3 => order.short(&self.bytes[index * 2..]).map(u32::from),
            4 | 13 => order.long(&self.bytes[index * 4..]),
            _ => Err(INVALID),
        }
    }
}

struct Reader<'a> {
    order: Order,
    data: &'a [u8],
    ranges: Vec<Range<usize>>,
    photo: usize,
}

impl<'a> Reader<'a> {
    fn block(&mut self, offset: usize, size: usize) -> Result<&'a [u8], Error> {
        let end = offset.checked_add(size).ok_or(INVALID)?;
        let bytes = self.data.get(offset..end).ok_or(INVALID)?;
        self.ranges.push(offset..end);
        Ok(bytes)
    }

    fn directory(&mut self, offset: usize, parent: u16) -> Result<Directory<'a>, Error> {
        let order = self.order;
        let n = usize::from(order.short(self.data.get(offset..).ok_or(INVALID)?)?);
        let table = self.block(offset, 6 + n * 12)?;
        if order.long(&table[2 + n * 12..])? != 0 {
            return Err(if parent == 0 {
                Error::Unsupported("multi-page TIFF")
            } else {
                LAYOUT
            });
        }
        let mut fields = Directory::new();
        let entries = table[2..2 + n * 12].as_chunks::<12>().0;
        // A DNG commonly has SubIFDs ahead of its version tag.
        if entries
            .iter()
            .any(|entry| matches!(order.short(entry), Ok(50706 | 50707)))
        {
            return Err(Error::Unsupported("DNG/RAW"));
        }
        for (i, entry) in entries.iter().enumerate() {
            let tag = order.short(entry)?;
            let kind = order.short(&entry[2..])?;
            let count = order.long(&entry[4..])?;
            match tag {
                330 | 37500 | 40965 | 288 | 289 | 513 | 514 | 519..=521 => return Err(LAYOUT),
                34665 | 34853 if parent == 0 && matches!(kind, 4 | 13) && count == 1 => {}
                34665 | 34853 => return Err(LAYOUT),
                _ if kind == 13 => return Err(LAYOUT),
                _ if matches!(kind, 4 | 9) && !known_integer(parent, tag) => return Err(LAYOUT),
                _ => {}
            }
            let width = match kind {
                1 | 2 | 6 | 7 => 1,
                3 | 8 => 2,
                4 | 9 | 11 | 13 => 4,
                5 | 10 | 12 => 8,
                _ => return Err(LAYOUT),
            };
            let len = (count as usize).checked_mul(width).ok_or(INVALID)?;
            let bytes = if len <= 4 {
                &entry[8..8 + len]
            } else {
                self.block(order.long(&entry[8..])? as usize, len)?
            };
            if parent == 0 && tag == 262 {
                if kind != 3 || count != 1 {
                    return Err(INVALID);
                }
                self.photo = offset + 2 + i * 12 + 8;
            }
            if fields.insert(tag, Field { kind, count, bytes }).is_some() {
                return Err(LAYOUT);
            }
        }
        Ok(fields)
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
    retained: Directory<'a>,
    children: BTreeMap<u16, (u16, Directory<'a>)>,
    pub dimensions: (u32, u32),
    photo: usize,
    depth: u32,
    samples: u32,
    planar: bool,
    pub scratch: u64,
}

impl<'a> Tiff<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, Error> {
        let header = data.first_chunk::<8>().ok_or(INVALID)?;
        let order = match &header[..2] {
            b"II" => Order::Little,
            b"MM" => Order::Big,
            _ => return Err(INVALID),
        };
        match order.short(&header[2..])? {
            43 => return Err(Error::Unsupported("BigTIFF")),
            42 => {}
            _ => return Err(INVALID),
        }
        let mut reader = Reader {
            data,
            order,
            ranges: Vec::new(),
            photo: 0,
        };
        reader.block(0, 8)?;
        let mut retained = reader.directory(order.long(&header[4..])? as usize, 0)?;
        let mut children = BTreeMap::new();
        for tag in [34665, 34853] {
            if let Some(field) = retained.remove(&tag) {
                let child = reader.directory(field.number(order, 0)? as usize, tag)?;
                children.insert(tag, (field.kind, child));
            }
        }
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
        if !matches!((photo, samples), (0 | 1 | 3, 1) | (2, 3 | 4))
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
            && (samples != 4 || extra.count != 1 || extra.number(order, 0)? > 2)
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
            let len = counts.number(order, index)? as usize;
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
            reader.block(offsets.number(order, index)? as usize, len)?;
        }
        reader.ranges.sort_unstable_by_key(|r| r.start);
        let mut end = 0;
        for range in reader.ranges {
            if range.start < end || data[end..range.start].iter().any(|&b| b != 0) {
                return Err(LAYOUT);
            }
            end = range.end;
        }
        if data[end..].iter().any(|&b| b != 0) {
            return Err(LAYOUT);
        }
        for tag in STORAGE {
            retained.remove(&tag);
        }
        Ok(Self {
            data,
            order,
            retained,
            children,
            dimensions: (width, height),
            photo: reader.photo,
            depth,
            samples,
            planar,
            scratch,
        })
    }

    fn retained_fields(&self, strip: bool) -> impl Iterator<Item = (&u16, &Field<'a>)> {
        self.retained
            .iter()
            .filter(move |&(&tag, _)| !strip || !matches!(tag, 700 | 33723 | 34377))
    }

    pub fn metadata_equal(&self, other: &Tiff<'_>, strip: bool) -> bool {
        self.order == other.order
            && self.retained_fields(strip).eq(other.retained.iter())
            && if strip {
                other.children.is_empty()
            } else {
                self.children == other.children
            }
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

    fn predict(&self, bytes: &mut [u8], width: u32, planar: bool) -> Result<(), Error> {
        let stride = if planar { 1 } else { self.samples as usize };
        let row = width as usize * stride * (self.depth as usize / 8);
        for line in bytes.chunks_exact_mut(row) {
            if self.depth == 8 {
                for i in (stride..line.len()).rev() {
                    line[i] = line[i].wrapping_sub(line[i - stride]);
                }
            } else {
                for i in (2 * stride..line.len()).step_by(2).rev() {
                    let delta = self
                        .order
                        .short(&line[i..])?
                        .wrapping_sub(self.order.short(&line[i - 2 * stride..])?);
                    line[i..i + 2].copy_from_slice(&self.order.put16(delta));
                }
            }
        }
        Ok(())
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
        let plain = self.encode(&samples, size, planar, 1, strip)?;
        if cancelled() {
            return Err(Error::Cancelled);
        }
        self.predict(&mut samples, size.0, planar)?;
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
                matches!(tag, 270..=274 | 282 | 283 | 296 | 305 | 306 | 315 | 33432)
            })
            .map(|(&tag, &field)| (tag, field))
            .collect();
        if !fields.is_empty() || !self.children.is_empty() {
            let order = self.order;
            let mut out = self.data[..8].to_vec();
            let mut pointers = Vec::new();
            for (&tag, (kind, child)) in &self.children {
                let offset = write_directory(&mut out, order, child)?;
                pointers.push((tag, *kind, order.put32(offset)));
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
                alpha: channels == 4,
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
        let mut out = self.data[..8].to_vec();
        let planes = if planar { self.samples } else { 1 };
        let mut offsets = Vec::new();
        let mut counts = Vec::new();
        for plane in samples.chunks_exact(samples.len() / planes as usize) {
            let start = align(&mut out)?;
            offsets.extend(order.put32(start));
            let mut writer = ZlibEncoder::new(&mut out, Compression::best());
            writer
                .write_all(plane)
                .and_then(|_| writer.finish())
                .map_err(|e| Error::Encode(e.to_string()))?;
            let len = u32::try_from(out.len()).map_err(|_| INVALID)? - start;
            counts.extend(order.put32(len));
        }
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
            (273, 4, planes, &offsets),
            (278, 4, 1, &rows),
            (279, 4, planes, &counts),
            (317, 3, 1, &prediction[..]),
        ] {
            fields.insert(tag, Field { kind, count, bytes });
        }
        let mut pointers = Vec::new();
        if !strip {
            for (&tag, (kind, child)) in &self.children {
                let offset = write_directory(&mut out, order, child)?;
                pointers.push((tag, *kind, order.put32(offset)));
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
        let root = write_directory(&mut out, order, &fields)?;
        out[4..8].copy_from_slice(&order.put32(root));
        Ok(out)
    }
}

fn align(out: &mut Vec<u8>) -> Result<u32, Error> {
    if !out.len().is_multiple_of(2) {
        out.push(0)
    }
    u32::try_from(out.len()).map_err(|_| INVALID)
}

fn write_directory(out: &mut Vec<u8>, order: Order, fields: &Directory<'_>) -> Result<u32, Error> {
    let mut table = order
        .put16(u16::try_from(fields.len()).map_err(|_| LAYOUT)?)
        .to_vec();
    for (&tag, f) in fields {
        table.extend(order.put16(tag));
        table.extend(order.put16(f.kind));
        table.extend(order.put32(f.count));
        if f.bytes.len() <= 4 {
            table.extend_from_slice(f.bytes);
            table.resize(table.len() + 4 - f.bytes.len(), 0);
        } else {
            table.extend(order.put32(align(out)?));
            out.extend_from_slice(f.bytes);
        }
    }
    let offset = align(out)?;
    out.extend(table);
    out.extend([0; 4]);
    Ok(offset)
}
