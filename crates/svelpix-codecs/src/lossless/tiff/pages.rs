use std::collections::BTreeSet;

use fax::{Color, VecWriter, encoder::Encoder};

use super::*;

const MAX_PAGES: usize = 10_000;
const MAX_PIXELS: u64 = 4_000_000_000;
const MAX_BLOCKS: usize = 262_144;
const MAX_BYTES: u64 = 512 << 20;
const LIMIT: Error = Error::Resource("multi-page TIFF working limits");

/// What the pages of a document add up to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Totals {
    pub pixels: u64,
    /// Uncompressed samples.
    pub sample_bytes: u64,
    /// Strips or tiles as stored, and their number.
    pub coded_bytes: u64,
    pub chunks: u64,
}

/// The main IFD chain. Auxiliary directories belong to their individual pages.
#[derive(Debug)]
pub struct TiffDocument<'a> {
    layout: Layout,
    header: &'a [u8],
    pages: Vec<Page<'a>>,
    memory: u64,
}

#[derive(Debug)]
struct Page<'a> {
    fields: Directory<'a>,
    children: ChildDirectories<'a>,
    chunks: Vec<&'a [u8]>,
    dimensions: (u32, u32),
    compression: u32,
    /// Bits per pixel over all channels.
    bits: u32,
    scratch: u64,
}

impl<'a> TiffDocument<'a> {
    /// A cheap routing check. The complete chain must still be parsed.
    pub fn has_pages(data: &[u8]) -> bool {
        let next = || {
            let layout = Layout::parse(data).ok()?;
            let first = usize_of(layout.first(data).ok()?).ok()?;
            let (head, entry, _) = layout.directory_sizes();
            let start = data.get(first..)?;
            let count = usize_of(if layout.big {
                layout.order.long8(start).ok()?
            } else {
                u64::from(layout.order.short(start).ok()?)
            })
            .ok()?;
            layout
                .offset(start.get(head.checked_add(count.checked_mul(entry)?)?..)?)
                .ok()
        };
        next().is_some_and(|next| next != 0)
    }

    pub fn parse(data: &'a [u8]) -> Result<Self, Error> {
        if data.len() as u64 > MAX_BYTES {
            return Err(LIMIT);
        }
        let layout = Layout::parse(data)?;
        let mut reader = Reader {
            data,
            order: layout.order,
            big: layout.big,
            ranges: Vec::new(),
            photo: 0,
            conversion: false,
        };
        let header = reader.block(0, layout.header_len())?;
        let mut next = usize_of(layout.first(data)?)?;
        let mut seen = BTreeSet::new();
        let mut pages = Vec::new();
        let mut total = 0u64;
        let mut entries = 0u64;
        let mut working = 0u64;
        // Each later page's first block and directory, for `check_ranges_with`.
        let mut appended = BTreeMap::new();
        while next != 0 {
            if pages.len() == MAX_PAGES || reader.ranges.len() >= MAX_BLOCKS {
                return Err(LIMIT);
            }
            if next < header.len() || !seen.insert(next) {
                return Err(LAYOUT);
            }
            let first_range = reader.ranges.len();
            let (mut fields, following) = reader.read_ifd(next, 0, true)?;
            let children = reader.children(&mut fields)?;
            entries += fields.len() as u64
                + children
                    .values()
                    .map(|(_, child)| child.len() as u64)
                    .sum::<u64>();
            if entries > MAX_BLOCKS as u64 {
                return Err(LIMIT);
            }
            let page = Page::read(&mut reader, fields, children)?;
            if !pages.is_empty()
                && let Some(start) = reader.ranges[first_range..].iter().map(|r| r.start).min()
            {
                appended.insert(start, next);
            }
            let pixels = page.pixels();
            total = total
                .checked_add(pixels)
                .filter(|&n| n <= MAX_PIXELS)
                .ok_or(LIMIT)?;
            working = working.max(pixels.saturating_mul(32).saturating_add(page.scratch));
            pages.push(page);
            next = following;
        }
        if pages.len() < 2 {
            return Err(INVALID);
        }
        let memory = working.saturating_add(
            (8 << 20) + (data.len() as u64) * 8 + entries * 256 + reader.ranges.len() as u64 * 64,
        );
        reader.check_ranges_with(&appended)?;
        Ok(Self {
            layout,
            header,
            pages,
            memory,
        })
    }

    pub fn page_info(&self) -> impl ExactSizeIterator<Item = ((u32, u32), u32)> + '_ {
        self.pages
            .iter()
            .map(|page| (page.dimensions, page.compression))
    }

    /// Sizes of all pages together.
    pub fn totals(&self) -> Totals {
        let mut totals = Totals::default();
        for page in &self.pages {
            let pixels = page.pixels();
            totals.pixels = totals.pixels.saturating_add(pixels);
            totals.sample_bytes = totals
                .sample_bytes
                .saturating_add(pixels.saturating_mul(u64::from(page.bits)) / 8);
            for chunk in &page.chunks {
                totals.coded_bytes = totals.coded_bytes.saturating_add(chunk.len() as u64);
            }
            totals.chunks = totals.chunks.saturating_add(page.chunks.len() as u64);
        }
        totals
    }

    pub fn check_preview(&self) -> Result<(), Error> {
        let first = &self.pages[0];
        let order = self.layout.order;
        if matches!(first.compression, 1 | 5 | 8 | 32773 | 32946)
            || (first.compression == 4 && first.packed(order)?)
        {
            Ok(())
        } else {
            Err(Error::Unsupported("preview for this TIFF page compression"))
        }
    }

    /// Whether any page carries a Content Credential.
    pub fn has_credentials(&self) -> bool {
        self.pages
            .iter()
            .any(|page| page.fields.contains_key(&C2PA))
    }

    pub fn has_removable_metadata(&self) -> bool {
        self.pages.iter().any(|page| {
            !page.children.is_empty() || page.fields.keys().any(|&tag| descriptive(tag))
        })
    }

    /// Peak working memory estimate, including the largest page and the file buffers.
    pub fn working_memory(&self) -> u64 {
        self.memory
    }

    pub fn check_limits(&self, max_pixels: u64, budget: u64) -> Result<(), Error> {
        if self.memory > budget || self.pages.iter().any(|page| page.pixels() > max_pixels) {
            return Err(LIMIT);
        }
        Ok(())
    }

    pub fn optimize(
        &self,
        budget: u64,
        strip: bool,
        cancelled: impl Fn() -> bool,
    ) -> Result<Vec<u8>, Error> {
        self.check_limits(MAX_PIXELS, budget)?;
        self.rebuild(|out, page| {
            if cancelled() {
                return Err(Error::Cancelled);
            }
            // Comments are metadata too, but never a location.
            if strip && page.jpeg_contains(&[0xe1, 0xed, 0xfe]) {
                return Err(Error::Layout("metadata may be embedded in TIFF JPEG data"));
            }
            let mut original = self.header.to_vec();
            let (_, offset) = page.write(&mut original, self.layout, strip, None, true)?;
            self.layout.set_first(&mut original, offset)?;
            let local = self.standalone_page(&original)?;
            let choice = local.smaller(self, &original, budget, &cancelled)?;
            if let Some(bytes) = choice {
                let candidate = self.standalone_page(&bytes)?;
                candidate.write(out, self.layout, strip, None, true)
            } else {
                page.write(out, self.layout, strip, None, true)
            }
        })
    }

    pub fn metadata_equal(&self, other: &Self, strip: bool) -> bool {
        self.layout.order == other.layout.order
            && self.layout.big == other.layout.big
            && self.pages.len() == other.pages.len()
            && self
                .pages
                .iter()
                .zip(&other.pages)
                .all(|(a, b)| a.metadata_equal(b, strip))
    }

    pub fn samples_equal(
        &self,
        other: &Self,
        budget: u64,
        cancelled: impl Fn() -> bool,
    ) -> Result<bool, Error> {
        self.check_limits(MAX_PIXELS, budget)?;
        other.check_limits(MAX_PIXELS, budget)?;
        if self.pages.len() != other.pages.len() {
            return Ok(false);
        }
        for (a, b) in self.pages.iter().zip(&other.pages) {
            if cancelled() {
                return Err(Error::Cancelled);
            }
            if a.same_storage(b) {
                continue;
            }
            let decode = |doc: &Self, page: &Page<'_>| {
                let mut bytes = doc.header.to_vec();
                let (_, offset) = page.write(&mut bytes, doc.layout, false, None, false)?;
                doc.layout.set_first(&mut bytes, offset)?;
                page.decode(doc.layout, &bytes, budget)
            };
            match (decode(self, a)?, decode(other, b)?) {
                (Some(a), Some(b)) if a == b => {}
                _ => return Ok(false),
            }
        }
        Ok(true)
    }

    /// Remove location tags from every page while copying its pixel storage.
    pub fn remove_location(
        &self,
        mut edit: impl FnMut(u16, &mut [u8]) -> Result<bool, Error>,
    ) -> Result<Option<Vec<u8>>, Error> {
        let mut changed = false;
        let mut edited = Vec::new();
        for page in &self.pages {
            if page.jpeg_contains(&[0xe1, 0xed]) {
                return Err(Error::Layout("location may be embedded in TIFF JPEG data"));
            }
            let mut values = BTreeMap::new();
            changed |= page.children.contains_key(&GPS_IFD);
            for tag in [700, 33723, 34377] {
                if let Some(field) = page.fields.get(&tag) {
                    let mut bytes = field.bytes.to_vec();
                    if edit(tag, &mut bytes)? {
                        changed = true;
                        values.insert(tag, bytes);
                    }
                }
            }
            edited.push(values);
        }
        if !changed {
            return Ok(None);
        }
        let mut values = edited.iter();
        let output = self.rebuild(|out, page| {
            page.write(
                out,
                self.layout,
                false,
                Some(values.next().ok_or(INVALID)?),
                false,
            )
        })?;
        let back = TiffDocument::parse(&output)?;
        if back.pages.len() != self.pages.len()
            || !self
                .pages
                .iter()
                .zip(&back.pages)
                .all(|(a, b)| a.same_storage(b))
        {
            return Err(LAYOUT);
        }
        Ok(Some(output))
    }

    fn rebuild(
        &self,
        mut write: impl FnMut(&mut Vec<u8>, &Page<'a>) -> Result<(usize, u64), Error>,
    ) -> Result<Vec<u8>, Error> {
        let mut out = self.header.to_vec();
        let mut link = if self.layout.big { 8 } else { 4 };
        for page in &self.pages {
            let (next_link, offset) = write(&mut out, page)?;
            let bytes = self.layout.put_offset(offset)?;
            out[link..link + bytes.len()].copy_from_slice(&bytes);
            link = next_link;
            if out.len() as u64 > MAX_BYTES {
                return Err(LIMIT);
            }
        }
        Ok(out)
    }

    fn standalone_page<'b>(&self, bytes: &'b [u8]) -> Result<Page<'b>, Error> {
        let mut reader = Reader {
            data: bytes,
            order: self.layout.order,
            big: self.layout.big,
            ranges: Vec::new(),
            photo: 0,
            conversion: false,
        };
        reader.block(0, self.layout.header_len())?;
        let mut fields = reader.directory(usize_of(self.layout.first(bytes)?)?, 0)?;
        let children = reader.children(&mut fields)?;
        let page = Page::read(&mut reader, fields, children)?;
        reader.check_ranges()?;
        Ok(page)
    }
}

fn scalar(fields: &Directory<'_>, order: Order, tag: u16, default: u32) -> Result<u32, Error> {
    match fields.get(&tag) {
        None => Ok(default),
        Some(field) if field.count == 1 => field.number(order, 0),
        _ => Err(INVALID),
    }
}

fn storage_tag(tag: u16) -> bool {
    STORAGE.contains(&tag) || matches!(tag, 292 | 293 | 347)
}

impl<'a> Page<'a> {
    fn read(
        reader: &mut Reader<'a>,
        fields: Directory<'a>,
        children: ChildDirectories<'a>,
    ) -> Result<Self, Error> {
        let order = reader.order;
        let get = |tag, default| scalar(&fields, order, tag, default);
        let width = get(256, 0)?;
        let height = get(257, 0)?;
        let compression = get(259, 1)?;
        if compression == 6 || (fields.contains_key(&347) && compression != 7) {
            return Err(LAYOUT);
        }
        let photo = get(262, 99)?;
        if matches!(photo, 32803 | 34892) {
            return Err(Error::Unsupported("DNG/RAW"));
        }
        let channels = get(277, 1)?;
        let planar = get(284, 1)?;
        if width == 0
            || height == 0
            || !(1..=64).contains(&channels)
            || !matches!(planar, 1 | 2)
            || !matches!(get(266, 1)?, 1 | 2)
        {
            return Err(INVALID);
        }
        if children
            .values()
            .any(|(_, child)| child.keys().any(|&tag| storage_tag(tag)))
        {
            return Err(LAYOUT);
        }
        let bits = fields.get(&258);
        if bits.is_some_and(|f| f.count != 1 && f.count != channels) {
            return Err(INVALID);
        }
        let mut depths = Vec::with_capacity(channels as usize);
        for channel in 0..channels {
            let depth = match bits {
                Some(f) => f.number(order, if f.count == 1 { 0 } else { channel as usize })?,
                None => 1,
            };
            if !(1..=64).contains(&depth) {
                return Err(LAYOUT);
            }
            depths.push(depth);
        }
        let tiled = fields.contains_key(&324);
        let (offset_tag, size_tag, cols, rows) = if tiled {
            if [273, 278, 279].iter().any(|tag| fields.contains_key(tag)) {
                return Err(LAYOUT);
            }
            (324, 325, get(322, 0)?, get(323, 0)?)
        } else {
            if [322, 323, 325].iter().any(|tag| fields.contains_key(tag)) {
                return Err(LAYOUT);
            }
            (273, 279, width, get(278, height)?.min(height))
        };
        if rows == 0 || cols == 0 {
            return Err(INVALID);
        }
        let per_plane = u64::from(width.div_ceil(cols)) * u64::from(height.div_ceil(rows));
        let planes = if planar == 2 { channels } else { 1 };
        let count = per_plane.checked_mul(u64::from(planes)).ok_or(LIMIT)?;
        if count > MAX_BLOCKS.saturating_sub(reader.ranges.len()) as u64 {
            return Err(LIMIT);
        }
        let offsets = fields.get(&offset_tag).ok_or(INVALID)?;
        let sizes = fields.get(&size_tag).ok_or(INVALID)?;
        if u64::from(offsets.count) != count || u64::from(sizes.count) != count {
            return Err(INVALID);
        }
        let row_bytes = |depth: u32| (u64::from(cols) * u64::from(depth)).div_ceil(8);
        let chunky = depths.iter().sum();
        let scratch = row_bytes(if planar == 2 {
            depths.iter().copied().max().ok_or(INVALID)?
        } else {
            chunky
        })
        .saturating_mul(u64::from(rows));
        let mut chunks = Vec::with_capacity(count as usize);
        for i in 0..count as usize {
            let len = sizes.wide(order, i)?;
            if len == 0 {
                return Err(INVALID);
            }
            if compression == 1 {
                let rows_in_chunk = if tiled {
                    rows
                } else {
                    rows.min(height - (i as u64 % per_plane) as u32 * rows)
                };
                let depth = if planar == 2 {
                    depths[i / per_plane as usize]
                } else {
                    chunky
                };
                if row_bytes(depth).saturating_mul(u64::from(rows_in_chunk)) != len {
                    return Err(INVALID);
                }
            }
            chunks.push(reader.block(usize_of(offsets.wide(order, i)?)?, usize_of(len)?)?);
        }
        Ok(Self {
            fields,
            children,
            chunks,
            dimensions: (width, height),
            compression,
            bits: chunky,
            scratch,
        })
    }

    /// Whether a JPEG strip, tile or table holds one of these markers.
    fn jpeg_contains(&self, markers: &[u8]) -> bool {
        self.compression == 7
            && self
                .chunks
                .iter()
                .copied()
                .chain(self.fields.get(&347).map(|field| field.bytes))
                .any(|bytes| {
                    bytes
                        .windows(2)
                        .any(|marker| marker[0] == 0xff && markers.contains(&marker[1]))
                })
    }

    fn pixels(&self) -> u64 {
        u64::from(self.dimensions.0) * u64::from(self.dimensions.1)
    }

    fn retained(&self, strip: bool) -> impl Iterator<Item = (&u16, &Field<'_>)> {
        self.fields.iter().filter(move |&(&tag, _)| {
            !(tag == C2PA || storage_tag(tag) || strip && descriptive(tag))
        })
    }

    fn metadata_equal(&self, other: &Self, strip: bool) -> bool {
        self.retained(strip).eq(other.retained(false))
            && if strip {
                other.children.is_empty()
            } else {
                self.children == other.children
            }
    }

    fn same_storage(&self, other: &Self) -> bool {
        let storage = |tag| storage_tag(tag) && !matches!(tag, 273 | 279 | 324 | 325);
        self.fields
            .iter()
            .filter(|&(&tag, _)| storage(tag))
            .eq(other.fields.iter().filter(|&(&tag, _)| storage(tag)))
            && self.chunks == other.chunks
    }

    fn packed(&self, order: Order) -> Result<bool, Error> {
        let get = |tag, default| scalar(&self.fields, order, tag, default);
        Ok(matches!(self.compression, 1 | 4 | 5 | 8 | 32773 | 32946)
            && (self.compression != 4 || self.dimensions.0 <= u32::from(u16::MAX))
            && !self.fields.contains_key(&324)
            && !self.fields.contains_key(&292)
            && get(293, 0)? == 0
            && get(277, 1)? == 1
            && get(258, 1)? == 1
            && get(339, 1)? == 1
            && matches!(get(262, 99)?, 0 | 1)
            && get(266, 1)? == 1
            && get(284, 1)? == 1
            && get(317, 1)? == 1)
    }

    fn decode(&self, layout: Layout, bytes: &[u8], budget: u64) -> Result<Option<Vec<u8>>, Error> {
        if self.packed(layout.order)? {
            let (width, height) = self.dimensions;
            let stride = width.div_ceil(8) as usize;
            let size = (stride as u64) * u64::from(height);
            if size > budget || self.scratch > budget {
                return Err(LIMIT);
            }
            let mut input = bytes.to_vec();
            let mut reader = Reader {
                data: bytes,
                order: layout.order,
                big: layout.big,
                ranges: Vec::new(),
                photo: 0,
                conversion: false,
            };
            reader.directory(usize_of(layout.first(bytes)?)?, 0)?;
            input[reader.photo..reader.photo + 2].copy_from_slice(&layout.order.put16(1));
            let decode_error = |e: tiff::TiffError| Error::Decode(e.to_string());
            let mut limits = Limits::default();
            limits.decoding_buffer_size = usize_of(budget)?;
            limits.intermediate_buffer_size = limits.decoding_buffer_size;
            let mut decoder = Decoder::new(Cursor::new(input))
                .map_err(decode_error)?
                .with_limits(limits);
            let mut samples = vec![0; usize_of(size)?];
            decoder
                .read_image_bytes(&mut samples)
                .map_err(decode_error)?;
            if !width.is_multiple_of(8) {
                let mask = 0xff << (8 - width % 8);
                for row in samples.chunks_exact_mut(stride) {
                    row[stride - 1] &= mask;
                }
            }
            return Ok(Some(samples));
        }
        if !matches!(self.compression, 1 | 5 | 8 | 32773 | 32946)
            || self.fields.contains_key(&292)
            || self.fields.contains_key(&293)
        {
            return Ok(None);
        }
        match Tiff::parse(bytes) {
            Ok(tiff) => tiff.decode(budget).map(Some),
            Err(Error::Unsupported(_)) => Ok(None),
            Err(err) => Err(err),
        }
    }

    fn smaller(
        &self,
        document: &TiffDocument<'_>,
        original: &[u8],
        budget: u64,
        cancelled: &impl Fn() -> bool,
    ) -> Result<Option<Vec<u8>>, Error> {
        let layout = document.layout;
        let Some(samples) = self.decode(layout, original, budget)? else {
            return Ok(None);
        };
        let mut best = None;
        let mut consider = |candidate: Vec<u8>| -> Result<(), Error> {
            if candidate.len() < best.as_ref().map_or(original.len(), Vec::len) {
                let page = document.standalone_page(&candidate)?;
                if self.metadata_equal(&page, false)
                    && page.decode(layout, &candidate, budget)?.as_deref() == Some(&samples)
                {
                    best = Some(candidate);
                }
            }
            Ok(())
        };
        if self.packed(layout.order)? {
            consider(self.encode_packed(layout, original, 8, &deflate_strip(&samples)?)?)?;
            // Bound fax work per row as well as over the whole document.
            let (width, _) = self.dimensions;
            if width <= 65_535 {
                let mut encoder = Encoder::new(VecWriter::new());
                for row in samples.chunks_exact(width.div_ceil(8) as usize) {
                    if cancelled() {
                        return Err(Error::Cancelled);
                    }
                    let colors = (0..width as usize).map(|x| {
                        if row[x / 8] & (0x80 >> (x % 8)) == 0 {
                            Color::White
                        } else {
                            Color::Black
                        }
                    });
                    encoder
                        .encode_line(colors, width as u16)
                        .map_err(|_| Error::Encode("TIFF Group 4".into()))?;
                }
                let fax = encoder
                    .finish()
                    .map_err(|_| Error::Encode("TIFF Group 4".into()))?
                    .finish();
                consider(self.encode_packed(layout, original, 4, &fax)?)?;
            }
        } else {
            let tiff = Tiff::parse(original)?;
            consider(tiff.smallest(
                samples.clone(),
                tiff.dimensions,
                tiff.planar,
                false,
                cancelled,
            )?)?;
        }
        Ok(best)
    }

    fn encode_packed(
        &self,
        layout: Layout,
        original: &[u8],
        compression: u16,
        payload: &[u8],
    ) -> Result<Vec<u8>, Error> {
        let code = layout.order.put16(compression);
        let rows = layout.order.put32(self.dimensions.1);
        let zero = layout.order.put32(0);
        let mut page = Page {
            fields: self.fields.clone(),
            children: self.children.clone(),
            chunks: vec![payload],
            dimensions: self.dimensions,
            compression: u32::from(compression),
            bits: self.bits,
            scratch: self.scratch,
        };
        for tag in [292, 293, 317] {
            page.fields.remove(&tag);
        }
        for (tag, kind, bytes) in [(259, 3, &code[..]), (278, 4, &rows[..])] {
            page.fields.insert(
                tag,
                Field {
                    kind,
                    count: 1,
                    bytes,
                },
            );
        }
        if compression == 4 {
            page.fields.insert(
                293,
                Field {
                    kind: 4,
                    count: 1,
                    bytes: &zero,
                },
            );
        }
        let mut out = original[..layout.header_len()].to_vec();
        let (_, offset) = page.write(&mut out, layout, false, None, false)?;
        layout.set_first(&mut out, offset)?;
        Ok(out)
    }

    fn write(
        &self,
        out: &mut Vec<u8>,
        layout: Layout,
        strip: bool,
        edits: Option<&BTreeMap<u16, Vec<u8>>>,
        unsigned: bool,
    ) -> Result<(usize, u64), Error> {
        let mut pointers = Vec::new();
        if !strip {
            for (&tag, (kind, fields)) in &self.children {
                if tag == GPS_IFD && edits.is_some() {
                    continue;
                }
                let offset = write_ifd(out, layout, fields)?;
                let bytes = if matches!(kind, 16 | 18) {
                    layout.order.put64(offset).to_vec()
                } else {
                    layout
                        .order
                        .put32(u32::try_from(offset).map_err(|_| LAYOUT)?)
                        .to_vec()
                };
                pointers.push((tag, *kind, bytes));
            }
        }
        let mut offsets = Vec::new();
        let mut sizes = Vec::new();
        for chunk in &self.chunks {
            offsets.extend(layout.put_offset(align_wide(out))?);
            sizes.extend(layout.put_offset(chunk.len() as u64)?);
            out.extend_from_slice(chunk);
        }
        let mut fields = self.fields.clone();
        if strip {
            fields.retain(|&tag, _| !descriptive(tag));
        }
        if unsigned {
            fields.remove(&C2PA);
        }
        for (tag, bytes) in edits.into_iter().flatten() {
            fields.get_mut(tag).ok_or(INVALID)?.bytes = bytes;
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
        let (offset_tag, size_tag) = if fields.contains_key(&324) {
            (324, 325)
        } else {
            (273, 279)
        };
        let kind = if layout.big { 16 } else { 4 };
        let count = u32::try_from(self.chunks.len()).map_err(|_| LIMIT)?;
        fields.insert(
            offset_tag,
            Field {
                kind,
                count,
                bytes: &offsets,
            },
        );
        fields.insert(
            size_tag,
            Field {
                kind,
                count,
                bytes: &sizes,
            },
        );
        let offset = write_ifd(out, layout, &fields)?;
        Ok((out.len() - layout.directory_sizes().2, offset))
    }
}
