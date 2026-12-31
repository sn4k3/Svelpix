//! Conservative single-image AVIF item parsing and replacement. The image may
//! have one straight (not premultiplied) alpha plane.
mod alpha;
mod coding;
pub const DEFAULT_SPEED: u8 = 8;

use std::ops::Range;

use super::{
    Error, ExifRewrite, Metadata,
    bmff::{self, BoxRef},
};

pub use alpha::{CodedAlpha, MAX_PIXELS as MAX_ALPHA_PIXELS, Plane as AlphaPlane};
pub use coding::Raster;

/// Encode a still opaque AVIF with the existing scored AV1 encoder.
pub fn encode(
    image: &crate::DecodedImage,
    quantizer: u8,
    speed: u8,
    metadata: &Metadata,
) -> Result<Vec<u8>, Error> {
    encode_with_alpha(image, quantizer, speed, metadata, None)
}

/// [`encode`] with an alpha plane, which is written as it was coded. The
/// colour is then 10-bit, grayscale too.
pub fn encode_with_alpha(
    image: &crate::DecodedImage,
    quantizer: u8,
    speed: u8,
    metadata: &Metadata,
    alpha: Option<&CodedAlpha>,
) -> Result<Vec<u8>, Error> {
    if alpha.is_some_and(|alpha| alpha.dimensions != (image.width, image.height)) {
        return Err(INVALID);
    }
    let raster = Raster::from_rgb(image, metadata.icc.is_some(), alpha.is_some())?;
    let (payload, configuration) = raster.encode(quantizer, speed)?;
    let exif = metadata
        .exif
        .as_ref()
        .map(|bytes| [&[0; 4], bytes.as_slice()].concat());
    let mut items: Vec<(&[u8; 4], &[u8], &[u8])> = vec![(b"av01", b"Color\0", &payload)];
    if let Some(alpha) = alpha {
        items.push((b"av01", b"Alpha\0", &alpha.payload));
    }
    if let Some(bytes) = &exif {
        items.push((b"Exif", b"Exif\0", bytes));
    }
    if let Some(bytes) = &metadata.xmp {
        items.push((b"mime", b"XMP\0application/rdf+xml\0", bytes));
    }

    let mut properties = Vec::new();
    let width = u32::from(image.width).to_be_bytes();
    let height = u32::from(image.height).to_be_bytes();
    push(&mut properties, b"ispe", &[[0; 4], width, height].concat())?;
    push(&mut properties, b"av1C", &configuration)?;
    let (pixi, matrix): (&[u8], u8) = if image.layout == crate::PixelLayout::Gray {
        if alpha.is_some() {
            (b"\0\0\0\0\x01\x0a", 1)
        } else {
            (b"\0\0\0\0\x01\x08", 1)
        }
    } else {
        (b"\0\0\0\0\x03\x0a\x0a\x0a", 6)
    };
    push(&mut properties, b"pixi", pixi)?;
    push(
        &mut properties,
        b"colr",
        &[b'n', b'c', b'l', b'x', 0, 1, 0, 13, 0, matrix, 128],
    )?;
    let mut ipma = vec![0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 4, 1, 0x82, 3, 4];
    if let Some(icc) = &metadata.icc {
        push(
            &mut properties,
            b"colr",
            &[b"prof", icc.as_slice()].concat(),
        )?;
        ipma[10] += 1;
        ipma.push(5);
    }
    if let Some(alpha) = alpha {
        // The image size property is shared; the other three are its own.
        let used = ipma[10];
        push(&mut properties, b"av1C", &alpha.configuration)?;
        push(&mut properties, b"auxC", &[&[0; 4], alpha::URN].concat())?;
        push(&mut properties, b"pixi", b"\0\0\0\0\x01\x0a")?;
        ipma[7] = 2;
        ipma.extend([0, 2, 4, 1, 0x80 | (used + 1), used + 2, used + 3]);
    }
    let mut iprp = Vec::new();
    push(&mut iprp, b"ipco", &properties)?;
    push(&mut iprp, b"ipma", &ipma)?;

    let mut iinf = vec![0, 0, 0, 0, 0, items.len() as u8];
    let mut iref = vec![0; 4];
    for (index, (kind, name, _)) in items.iter().enumerate() {
        let id = (index as u16 + 1).to_be_bytes();
        let info = [b"\x02\0\0\0".as_slice(), &id, &[0; 2], *kind, name].concat();
        push(&mut iinf, b"infe", &info)?;
        if index > 0 {
            let relation = if *kind == b"av01" { b"auxl" } else { b"cdsc" };
            push(&mut iref, relation, &[id, [0, 1], [0, 1]].concat())?;
        }
    }
    let make_meta = |mut offset: u64| -> Result<Vec<u8>, Error> {
        // Use fixed-width absolute offsets so the meta size stays constant.
        let mut iloc = vec![0, 0, 0, 0, 0x88, 0, 0, items.len() as u8];
        for (index, (_, _, bytes)) in items.iter().enumerate() {
            iloc.extend((index as u16 + 1).to_be_bytes());
            iloc.extend([0, 0, 0, 1]); // data reference index and extent count
            iloc.extend(offset.to_be_bytes());
            iloc.extend((bytes.len() as u64).to_be_bytes());
            offset += bytes.len() as u64;
        }
        let mut meta = vec![0; 4];
        push(
            &mut meta,
            b"hdlr",
            b"\0\0\0\0\0\0\0\0pict\0\0\0\0\0\0\0\0\0\0\0\0\0",
        )?;
        push(&mut meta, b"pitm", &[0, 0, 0, 0, 0, 1])?;
        push(&mut meta, b"iloc", &iloc)?;
        push(&mut meta, b"iinf", &iinf)?;
        if items.len() > 1 {
            push(&mut meta, b"iref", &iref)?;
        }
        push(&mut meta, b"iprp", &iprp)?;
        Ok(meta)
    };
    let mut output = Vec::new();
    push(&mut output, b"ftyp", b"avif\0\0\0\0avifmif1miaf")?;
    let offset = output.len() + make_meta(0)?.len() + 16; // meta and mdat box headers
    push(&mut output, b"meta", &make_meta(offset as u64)?)?;
    let data: Vec<u8> = items
        .iter()
        .flat_map(|(_, _, bytes)| bytes.iter().copied())
        .collect();
    push(&mut output, b"mdat", &data)?;
    Ok(output)
}

const INVALID: Error = Error::Invalid("AVIF");
const ITEMS: Error = Error::Unsupported("AVIF item layout");
const ADDITIONAL: Error = Error::Unsupported("AVIF auxiliary or additional image");
const BOX: Error = Error::Auxiliary("unknown AVIF box or property");

fn be(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0, |n, &b| (n << 8) | u64::from(b))
}

fn read(rest: &mut &[u8], len: usize) -> Result<u64, Error> {
    let (word, tail) = rest.split_at_checked(len).ok_or(INVALID)?;
    *rest = tail;
    Ok(be(word))
}

fn unique<'a>(boxes: &[BoxRef<'a>], kind: &[u8; 4]) -> Result<Option<BoxRef<'a>>, Error> {
    let mut matching = boxes.iter().copied().filter(|b| &b.kind == kind);
    let first = matching.next();
    if matching.next().is_some() {
        return Err(INVALID);
    }
    Ok(first)
}

fn boxes(mut data: &[u8]) -> Result<Vec<BoxRef<'_>>, Error> {
    let mut result = Vec::new();
    while !data.is_empty() {
        if result.len() >= 128 {
            return Err(ITEMS);
        }
        result.push(bmff::take(&mut data).ok_or(INVALID)?);
    }
    Ok(result)
}

fn push(out: &mut Vec<u8>, kind: &[u8; 4], bytes: &[u8]) -> Result<(), Error> {
    bmff::push(out, kind, bytes).ok_or(INVALID)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Image,
    Alpha,
    Exif,
    Xmp,
}

#[derive(Debug)]
struct Item<'a> {
    id: u32,
    kind: Kind,
    info: &'a [u8],
    storage: u8,
    extent: Range<usize>,
    bytes: &'a [u8],
}

#[derive(Debug)]
pub struct Avif<'a> {
    data: &'a [u8],
    top: Vec<BoxRef<'a>>,
    meta: Vec<BoxRef<'a>>,
    items: Vec<Item<'a>>,
    primary: usize,
    properties: Vec<BoxRef<'a>>,
    associations: BoxRef<'a>,
    property_container: Vec<BoxRef<'a>>,
    configuration: usize,
    alpha: Option<AlphaItem>,
    pub dimensions: (u32, u32),
    pub icc: Option<&'a [u8]>,
    pub nclx: Option<[u16; 4]>,
    pub transformed: bool,
    coded: av1oxide::bitstream::seq_header::SequenceHeader,
}

#[derive(Debug)]
struct AlphaItem {
    item: usize,
    /// Index of its `av1C` property.
    configuration: usize,
    coded: av1oxide::bitstream::seq_header::SequenceHeader,
}

impl<'a> Avif<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, Error> {
        let top = boxes(data)?;
        let brands = unique(&top, b"ftyp")?.ok_or(INVALID)?.body;
        if brands.len() < 8 || !brands.len().is_multiple_of(4) {
            return Err(INVALID);
        }
        let brands = brands
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != 1);
        let mut avif = false;
        for (_, brand) in brands {
            match brand {
                b"avis" | b"msf1" => return Err(Error::Unsupported("AVIF image sequence")),
                b"avif" => avif = true,
                _ => {}
            }
        }
        if !avif {
            return Err(INVALID);
        }
        if top
            .iter()
            .any(|b| !matches!(&b.kind, b"ftyp" | b"meta" | b"mdat" | b"free" | b"skip"))
        {
            return Err(BOX);
        }
        let meta = unique(&top, b"meta")?.ok_or(INVALID)?.body;
        let meta = boxes(meta.strip_prefix(&[0; 4]).ok_or(INVALID)?)?;
        if meta.iter().any(|b| {
            !matches!(
                &b.kind,
                b"hdlr" | b"pitm" | b"iinf" | b"iloc" | b"iprp" | b"iref" | b"idat"
            )
        }) {
            return Err(BOX);
        }
        let handler = unique(&meta, b"hdlr")?.ok_or(INVALID)?.body;
        if handler.get(..12) != Some(b"\0\0\0\0\0\0\0\0pict") {
            return Err(ITEMS);
        }
        let primary_data = unique(&meta, b"pitm")?.ok_or(INVALID)?.body;
        let primary_id = match primary_data {
            [0, 0, 0, 0, a, b] => u32::from(u16::from_be_bytes([*a, *b])),
            [1, 0, 0, 0, a, b, c, d] => u32::from_be_bytes([*a, *b, *c, *d]),
            _ => return Err(INVALID),
        };
        let mut info = unique(&meta, b"iinf")?.ok_or(INVALID)?.body;
        let version = read(&mut info, 4)?;
        let count = match version {
            0 => read(&mut info, 2)?,
            1 => read(&mut info, 4)?,
            _ => return Err(ITEMS),
        };
        let entries = boxes(info)?;
        if entries.len() as u64 != count {
            return Err(INVALID);
        }
        // Gain maps also carry additional images. Classify them before the
        // single-image gate regardless of their ordering in iinf.
        if entries.iter().any(|entry| {
            entry.kind == *b"infe"
                && match entry.body.first() {
                    Some(2) => entry.body.get(8..12) == Some(b"tmap"),
                    Some(3) => entry.body.get(10..14) == Some(b"tmap"),
                    _ => false,
                }
        }) {
            return Err(Error::Hdr("AVIF gain map"));
        }
        if !(1..=4).contains(&count) {
            return Err(ITEMS);
        }
        let mut infos = Vec::new();
        for entry in entries {
            if entry.kind != *b"infe" {
                return Err(BOX);
            }
            let mut fields = entry.body;
            let id_len = match read(&mut fields, 4)? {
                0x0200_0000 | 0x0200_0001 => 2,
                0x0300_0000 | 0x0300_0001 => 4,
                _ => return Err(ITEMS),
            };
            let id = read(&mut fields, id_len)? as u32;
            if id == 0
                || infos.iter().any(|&(other, _, _)| id == other)
                || read(&mut fields, 2)? != 0
            {
                return Err(ITEMS);
            }
            let (kind, name) = fields.split_first_chunk::<4>().ok_or(INVALID)?;
            let (_, mime) = name
                .split_at_checked(name.iter().position(|&b| b == 0).ok_or(INVALID)? + 1)
                .ok_or(INVALID)?;
            let kind = match kind {
                b"grid" | b"iden" | b"iovl" => {
                    return Err(Error::Unsupported("AVIF derived image"));
                }
                b"av01" if id == primary_id => Kind::Image,
                b"av01" => Kind::Alpha,
                b"Exif" if mime.is_empty() => Kind::Exif,
                b"mime"
                    if matches!(mime, b"application/rdf+xml\0" | b"application/rdf+xml\0\0") =>
                {
                    Kind::Xmp
                }
                _ => return Err(ITEMS),
            };
            if infos.iter().any(|&(_, other, _)| kind == other) {
                return Err(if kind == Kind::Alpha {
                    ADDITIONAL
                } else {
                    ITEMS
                });
            }
            infos.push((id, kind, entry.raw));
        }
        let primary = infos
            .iter()
            .position(|(_, k, _)| *k == Kind::Image)
            .ok_or(INVALID)?;
        let mdat = unique(&top, b"mdat")?;
        let idat = unique(&meta, b"idat")?;
        let items = locations(
            unique(&meta, b"iloc")?.ok_or(INVALID)?.body,
            infos,
            mdat,
            idat,
            data,
        )?;
        let primary_id = items[primary].id;
        let auxiliary_item = items.iter().position(|item| item.kind == Kind::Alpha);
        let linked = match unique(&meta, b"iref")? {
            Some(iref) => references(iref, &items, primary_id)?,
            None => false,
        };
        if auxiliary_item.is_some() && !linked {
            return Err(ADDITIONAL);
        }

        let property_container = boxes(unique(&meta, b"iprp")?.ok_or(INVALID)?.body)?;
        if property_container.len() != 2 {
            return Err(BOX);
        }
        let properties = boxes(unique(&property_container, b"ipco")?.ok_or(INVALID)?.body)?;
        let associations = unique(&property_container, b"ipma")?.ok_or(INVALID)?;
        let associated = associated_properties(associations.body, properties.len())?;
        let of = |id| {
            associated
                .iter()
                .find(|(item, _)| *item == id)
                .map(|(_, indices)| indices.as_slice())
        };
        let colour = of(primary_id).ok_or(ITEMS)?;
        let auxiliary = match auxiliary_item {
            Some(index) => of(items[index].id).ok_or(ITEMS)?,
            None => &[],
        };
        if associated.len() != 1 + usize::from(auxiliary_item.is_some())
            || (1..=properties.len())
                .any(|index| !colour.contains(&index) && !auxiliary.contains(&index))
        {
            return Err(ITEMS);
        }

        let mut icc = None;
        let mut nclx = None;
        let mut transformed = false;
        for (index, property) in properties.iter().enumerate() {
            let of_colour = colour.contains(&(index + 1));
            let of_alpha = auxiliary.contains(&(index + 1));
            match &property.kind {
                b"ispe" => {}
                b"pixi" if property.body.starts_with(&[0; 4]) => {}
                b"av1C" if property.body.len() == 4 && property.body[0] == 0x81 => {}
                b"colr" if of_alpha => {
                    return Err(Error::Unsupported("AVIF alpha with a colour description"));
                }
                b"colr" => {
                    let (kind, color) = property.body.split_first_chunk::<4>().ok_or(INVALID)?;
                    match kind {
                        b"nclx" if color.len() == 7 && color[6] & 0x7f == 0 && nclx.is_none() => {
                            let transfer = be(&color[2..4]) as u16;
                            if matches!(transfer, 16 | 18) {
                                return Err(Error::Hdr("HDR AVIF"));
                            }
                            nclx = Some([
                                be(&color[..2]) as u16,
                                transfer,
                                be(&color[4..6]) as u16,
                                u16::from(color[6] >> 7),
                            ]);
                        }
                        b"prof" | b"rICC" if !color.is_empty() && icc.is_none() => {
                            icc = Some(color)
                        }
                        _ => return Err(BOX),
                    }
                }
                // Depth maps, gain maps and other auxiliaries stay refused.
                b"auxC"
                    if !of_colour && property.body.strip_prefix(&[0; 4]) == Some(alpha::URN) => {}
                b"auxC" => return Err(Error::Unsupported("AVIF auxiliary image")),
                b"clli" | b"mdcv" => return Err(Error::Hdr("HDR AVIF properties")),
                b"irot" | b"imir" if property.body.len() == 1 => transformed = true,
                b"clap" if property.body.len() == 32 => transformed = true,
                b"pasp" if property.body.len() == 8 => transformed = true,
                _ => return Err(BOX),
            }
        }
        let ispe = item_property(&properties, colour, b"ispe")?
            .ok_or(INVALID)?
            .1
            .body;
        if ispe.len() != 12 || ispe[..4] != [0; 4] {
            return Err(INVALID);
        }
        let dimensions = (be(&ispe[4..8]) as u32, be(&ispe[8..]) as u32);
        if dimensions.0 == 0 || dimensions.1 == 0 {
            return Err(INVALID);
        }
        let configuration = item_property(&properties, colour, b"av1C")?
            .ok_or(INVALID)?
            .0;
        let item = &items[primary];
        let coded = coding::check_obus(item.bytes)?;
        if matches!(coded.trc, 16 | 18) {
            return Err(Error::Hdr("HDR AV1 transfer function"));
        }
        if coded.film_grain_present {
            return Err(Error::Unsupported("AVIF film grain signalling"));
        }
        if (coded.max_width as u32, coded.max_height as u32) != dimensions || !coded.still_picture {
            return Err(Error::Unsupported(
                "AVIF coded dimensions or picture sequence",
            ));
        }
        check_depth(&properties, colour, &coded)?;

        let alpha = match auxiliary_item {
            Some(index) => {
                let size = item_property(&properties, auxiliary, b"ispe")?.ok_or(INVALID)?;
                if size.1.body != ispe {
                    return Err(Error::Unsupported("AVIF alpha size differs from the image"));
                }
                item_property(&properties, auxiliary, b"auxC")?.ok_or(ADDITIONAL)?;
                let (configuration, record) =
                    item_property(&properties, auxiliary, b"av1C")?.ok_or(INVALID)?;
                let header = coding::check_obus(items[index].bytes)?;
                coding::check_alpha_header(&header, record.body, dimensions)?;
                if header.hbd != coded.hbd {
                    return Err(Error::Unsupported(
                        "AVIF alpha depth differs from the image",
                    ));
                }
                check_depth(&properties, auxiliary, &header)?;
                // A transform on one plane alone would misalign the two.
                let transforms = |indices: &[usize]| {
                    indices
                        .iter()
                        .map(|&index| properties[index - 1])
                        .filter(|p| matches!(&p.kind, b"irot" | b"imir" | b"clap" | b"pasp"))
                        .map(|p| p.raw)
                        .collect::<Vec<_>>()
                };
                if transforms(colour) != transforms(auxiliary) {
                    return Err(Error::Unsupported(
                        "AVIF alpha transforms differ from the image",
                    ));
                }
                Some(AlphaItem {
                    item: index,
                    configuration,
                    coded: header,
                })
            }
            None => None,
        };

        for (method, storage) in [(0, mdat), (1, idat)] {
            if let Some(storage) = storage {
                let mut ranges: Vec<_> =
                    items.iter().filter(|item| item.storage == method).collect();
                ranges.sort_by_key(|item| item.extent.start);
                let mut end = 0;
                for item in ranges {
                    if item.extent.start < end
                        || storage.body[end..item.extent.start]
                            .iter()
                            .any(|&byte| byte != 0)
                    {
                        return Err(ITEMS);
                    }
                    end = item.extent.end;
                }
                if storage.body[end..].iter().any(|&byte| byte != 0) {
                    return Err(ITEMS);
                }
            }
        }
        Ok(Self {
            data,
            top,
            meta,
            items,
            primary,
            properties,
            associations,
            property_container,
            configuration,
            alpha,
            dimensions,
            icc,
            nclx,
            transformed,
            coded,
        })
    }

    /// Edit every EXIF and XMP item in place; `None` when nothing changed.
    pub fn edit_metadata(&self, edit: super::MetadataEdit<'_>) -> Result<Option<Vec<u8>>, Error> {
        let blocks = self.items.iter().filter_map(|item| match item.kind {
            Kind::Exif => Some((super::Block::Exif, super::bare_exif(exif_tiff(item.bytes)?))),
            Kind::Xmp => Some((super::Block::Xmp, item.bytes)),
            Kind::Image | Kind::Alpha => None,
        });
        super::edit_slices(self.data, blocks, edit)
    }

    /// Whether the image has an alpha plane.
    pub fn has_alpha(&self) -> bool {
        self.alpha.is_some()
    }

    /// The alpha plane's coded bytes, which optimizing never changes.
    pub fn alpha_data(&self) -> Option<&'a [u8]> {
        self.alpha
            .as_ref()
            .map(|alpha| self.items[alpha.item].bytes)
    }

    pub fn exif_tiff(&self) -> Option<&'a [u8]> {
        self.items
            .iter()
            .find(|item| item.kind == Kind::Exif)
            .and_then(|item| exif_tiff(item.bytes))
    }

    pub fn xmp(&self) -> Option<&'a [u8]> {
        self.items
            .iter()
            .find(|item| item.kind == Kind::Xmp)
            .map(|item| item.bytes)
    }

    pub fn encode(
        &self,
        raster: &Raster,
        quantizer: u8,
        rewrite: Option<ExifRewrite>,
    ) -> Result<Vec<u8>, Error> {
        self.encode_with_speed(raster, quantizer, rewrite, DEFAULT_SPEED)
    }

    pub fn encode_with_speed(
        &self,
        raster: &Raster,
        quantizer: u8,
        rewrite: Option<ExifRewrite>,
        speed: u8,
    ) -> Result<Vec<u8>, Error> {
        let (payload, configuration) = raster.encode(quantizer, speed)?;
        self.rebuild(&payload, &configuration, rewrite, None)
    }

    /// Encode a resampled raster (see [Raster::resampled]) and declare its
    /// new size. Rotated, mirrored, cropped or stretched images are refused.
    pub fn encode_resized(
        &self,
        raster: &Raster,
        quantizer: u8,
        rewrite: Option<ExifRewrite>,
        speed: u8,
    ) -> Result<Vec<u8>, Error> {
        if self.transformed {
            return Err(Error::Unsupported(
                "AVIF with rotation, mirroring, crop or aspect properties cannot be resized",
            ));
        }
        let (payload, configuration) = raster.encode(quantizer, speed)?;
        let (width, height) = raster.size();
        self.rebuild(
            &payload,
            &configuration,
            rewrite,
            Some((u32::from(width), u32::from(height))),
        )
    }

    pub fn metadata_equal(&self, other: &Self, rewrite: Option<ExifRewrite>) -> bool {
        self.rebuild(
            other.items[other.primary].bytes,
            other.properties[other.configuration].body,
            rewrite,
            None,
        )
        .is_ok_and(|bytes| bytes == other.data)
    }

    fn rebuild(
        &self,
        payload: &[u8],
        configuration: &[u8],
        rewrite: Option<ExifRewrite>,
        size: Option<(u32, u32)>,
    ) -> Result<Vec<u8>, Error> {
        let mut locations: Vec<Option<(u64, u64)>> = vec![None; self.items.len()];
        let mut storage = [Vec::new(), Vec::new()];
        for (method, body) in storage.iter_mut().enumerate() {
            let container = if method == 0 {
                unique(&self.top, b"mdat")?
            } else {
                unique(&self.meta, b"idat")?
            };
            let Some(container) = container else { continue };
            let mut items: Vec<_> = self
                .items
                .iter()
                .enumerate()
                .filter(|(_, item)| item.storage as usize == method)
                .collect();
            items.sort_by_key(|(_, item)| item.extent.start);
            let mut end = 0;
            for (index, item) in items {
                body.extend_from_slice(&container.body[end..item.extent.start]);
                end = item.extent.end;
                let minimal;
                let bytes = match (item.kind, rewrite) {
                    (Kind::Image, _) => payload,
                    // The alpha plane is always kept byte for byte.
                    (Kind::Alpha, _) => item.bytes,
                    (Kind::Xmp, Some(_)) => continue,
                    (Kind::Exif, Some(rewrite)) => {
                        let Some(tiff) = exif_tiff(item.bytes).and_then(rewrite) else {
                            continue;
                        };
                        minimal = [&[0; 4], tiff.as_slice()].concat();
                        &minimal
                    }
                    (_, None) => item.bytes,
                };
                locations[index] = Some((body.len() as u64, bytes.len() as u64));
                body.extend_from_slice(bytes);
            }
            body.extend_from_slice(&container.body[end..]);
        }

        let mut ipco = Vec::new();
        for (index, prop) in self.properties.iter().enumerate() {
            if index == self.configuration {
                let shared = self
                    .alpha
                    .as_ref()
                    .is_some_and(|alpha| alpha.configuration == index);
                if shared && prop.body != configuration {
                    return Err(Error::Unsupported(
                        "AVIF image and alpha share one coding configuration",
                    ));
                }
                push(&mut ipco, b"av1C", configuration)?;
            } else if let (b"ispe", Some((width, height))) = (&prop.kind, size) {
                let body = [[0; 4], width.to_be_bytes(), height.to_be_bytes()].concat();
                push(&mut ipco, b"ispe", &body)?;
            } else {
                ipco.extend_from_slice(prop.raw);
            }
        }
        let mut iprp = Vec::new();
        for b in &self.property_container {
            if b.kind == *b"ipco" {
                push(&mut iprp, b"ipco", &ipco)?;
            } else {
                iprp.extend_from_slice(self.associations.raw);
            }
        }
        let mut iinf = vec![0; 4];
        iinf.extend((locations.iter().flatten().count() as u16).to_be_bytes());
        for (item, slot) in self.items.iter().zip(&locations) {
            if slot.is_some() {
                iinf.extend_from_slice(item.info);
            }
        }

        let make_meta = |mdat_base: u64| -> Result<Vec<u8>, Error> {
            // Fixed-width iloc keeps meta's size independent of mdat's position.
            let mut iloc = vec![2, 0, 0, 0, 0x88, 0];
            iloc.extend((locations.iter().flatten().count() as u32).to_be_bytes());
            for (item, slot) in self.items.iter().zip(&locations) {
                let Some((offset, len)) = slot else { continue };
                iloc.extend(item.id.to_be_bytes());
                iloc.extend([0, item.storage, 0, 0, 0, 1]);
                iloc.extend((offset + if item.storage == 0 { mdat_base } else { 0 }).to_be_bytes());
                iloc.extend(len.to_be_bytes());
            }
            let mut meta = vec![0; 4];
            for b in &self.meta {
                match &b.kind {
                    b"iinf" if locations.iter().any(Option::is_none) => {
                        push(&mut meta, &b.kind, &iinf)?
                    }
                    b"iprp" => push(&mut meta, &b.kind, &iprp)?,
                    b"iloc" => push(&mut meta, &b.kind, &iloc)?,
                    b"idat" => push(&mut meta, &b.kind, &storage[1])?,
                    b"iref" if locations.iter().any(Option::is_none) => {
                        let id_len = if b.body[0] == 0 { 2 } else { 4 };
                        let mut body = b.body[..4].to_vec();
                        for relation in boxes(&b.body[4..])? {
                            let from = be(&relation.body[..id_len]) as u32;
                            if self
                                .items
                                .iter()
                                .zip(&locations)
                                .any(|(item, slot)| item.id == from && slot.is_some())
                            {
                                body.extend_from_slice(relation.raw);
                            }
                        }
                        if body.len() > 4 {
                            push(&mut meta, &b.kind, &body)?;
                        }
                    }
                    _ => meta.extend_from_slice(b.raw),
                }
            }
            Ok(meta)
        };

        let meta_len = make_meta(0)?.len() + 8;
        let mut position = 0;
        let mut mdat_base = 0;
        for b in &self.top {
            match &b.kind {
                b"mdat" => {
                    mdat_base = position + 8;
                    break;
                }
                b"meta" => position += meta_len,
                _ => position += b.raw.len(),
            }
        }
        let meta = make_meta(mdat_base as u64)?;
        let mut out = Vec::new();
        for b in &self.top {
            match &b.kind {
                b"meta" => push(&mut out, &b.kind, &meta)?,
                b"mdat" => push(&mut out, &b.kind, &storage[0])?,
                _ => out.extend_from_slice(b.raw),
            }
        }
        Ok(out)
    }
}

fn locations<'a>(
    mut data: &[u8],
    infos: Vec<(u32, Kind, &'a [u8])>,
    mdat: Option<BoxRef<'a>>,
    idat: Option<BoxRef<'a>>,
    file: &'a [u8],
) -> Result<Vec<Item<'a>>, Error> {
    let version = read(&mut data, 4)?;
    let id_len = match version {
        0 | 0x0100_0000 => 2,
        0x0200_0000 => 4,
        _ => return Err(ITEMS),
    };
    let sizes = read(&mut data, 2)?;
    let [offset_size, length_size, base_size, index_size] =
        [12, 8, 4, 0].map(|shift| (sizes >> shift & 15) as usize);
    if index_size != 0
        || [offset_size, length_size, base_size]
            .iter()
            .any(|&width| !matches!(width, 0 | 4 | 8))
        || length_size == 0
    {
        return Err(ITEMS);
    }
    if read(&mut data, id_len)? as usize != infos.len() {
        return Err(INVALID);
    }
    let mut found = Vec::new();
    for _ in &infos {
        let id = read(&mut data, id_len)? as u32;
        let storage = if version != 0 { read(&mut data, 2)? } else { 0 };
        let Some(container) = (match storage {
            0 => mdat,
            1 => idat,
            _ => return Err(ITEMS),
        }) else {
            return Err(INVALID);
        };
        if read(&mut data, 2)? != 0 {
            return Err(ITEMS);
        }
        let base = read(&mut data, base_size)?;
        let count = read(&mut data, 2)?;
        if !(1..=16).contains(&count) {
            return Err(ITEMS);
        }
        let origin = if storage == 0 {
            (container.body.as_ptr() as usize)
                .checked_sub(file.as_ptr() as usize)
                .ok_or(INVALID)?
        } else {
            0
        };
        let mut extent: Option<Range<usize>> = None;
        for _ in 0..count {
            let offset = base
                .checked_add(read(&mut data, offset_size)?)
                .ok_or(INVALID)?;
            let len = usize::try_from(read(&mut data, length_size)?).map_err(|_| INVALID)?;
            let start = usize::try_from(offset)
                .map_err(|_| INVALID)?
                .checked_sub(origin)
                .ok_or(INVALID)?;
            let end = start.checked_add(len).ok_or(INVALID)?;
            if let Some(extent) = &mut extent {
                if extent.end != start {
                    return Err(ITEMS);
                }
                extent.end = end;
            } else {
                extent = Some(start..end);
            }
        }
        let extent = extent.ok_or(INVALID)?;
        let bytes = container
            .body
            .get(extent.clone())
            .filter(|b| !b.is_empty())
            .ok_or(INVALID)?;
        if found.iter().any(|(other, _, _, _)| *other == id) {
            return Err(INVALID);
        }
        found.push((id, storage as u8, extent, bytes));
    }
    if !data.is_empty() {
        return Err(INVALID);
    }
    infos
        .into_iter()
        .map(|(id, kind, info)| {
            let (_, storage, extent, bytes) = found.iter().find(|f| f.0 == id).ok_or(INVALID)?;
            Ok(Item {
                id,
                kind,
                info,
                storage: *storage,
                extent: extent.clone(),
                bytes,
            })
        })
        .collect()
}

fn exif_tiff(bytes: &[u8]) -> Option<&[u8]> {
    let (offset, rest) = bytes.split_first_chunk::<4>()?;
    rest.get(u32::from_be_bytes(*offset) as usize..)
}

/// Check every item reference; whether the alpha item is linked to the image.
fn references(reference: BoxRef<'_>, items: &[Item<'_>], primary: u32) -> Result<bool, Error> {
    let (version, rest) = reference.body.split_first_chunk::<4>().ok_or(INVALID)?;
    let id_len = match version {
        [0, 0, 0, 0] => 2,
        [1, 0, 0, 0] => 4,
        _ => return Err(ITEMS),
    };
    let mut seen = Vec::new();
    let mut linked = false;
    for relation in boxes(rest)? {
        if relation.kind == *b"dimg" {
            return Err(Error::Unsupported("AVIF derived image"));
        }
        if relation.kind == *b"prem" {
            return Err(Error::Unsupported("premultiplied AVIF alpha"));
        }
        let mut fields = relation.body;
        let from = read(&mut fields, id_len)? as u32;
        let item = items.iter().find(|i| i.id == from).ok_or(ITEMS)?;
        let expected = match item.kind {
            Kind::Image => return Err(ITEMS),
            Kind::Alpha if relation.kind != *b"auxl" => return Err(ADDITIONAL),
            Kind::Alpha => b"auxl",
            Kind::Exif | Kind::Xmp => b"cdsc",
        };
        if relation.kind != *expected
            || read(&mut fields, 2)? != 1
            || read(&mut fields, id_len)? as u32 != primary
            || !fields.is_empty()
            || seen.contains(&from)
        {
            return Err(ITEMS);
        }
        linked |= item.kind == Kind::Alpha;
        seen.push(from);
    }
    Ok(linked)
}

/// The property associations of at most the image and its alpha plane.
fn associated_properties(
    mut fields: &[u8],
    property_count: usize,
) -> Result<Vec<(u32, Vec<usize>)>, Error> {
    let (header, rest) = fields.split_first_chunk::<4>().ok_or(INVALID)?;
    fields = rest;
    if header[0] > 1 || header[1..3] != [0, 0] || header[3] > 1 {
        return Err(ITEMS);
    }
    let entries = read(&mut fields, 4)?;
    if !(1..=2).contains(&entries) {
        return Err(ITEMS);
    }
    let (width, mask) = if header[3] == 1 {
        (2, 0x7fff)
    } else {
        (1, 0x7f)
    };
    let mut result: Vec<(u32, Vec<usize>)> = Vec::new();
    for _ in 0..entries {
        let item = read(&mut fields, if header[0] == 0 { 2 } else { 4 })? as u32;
        if result.iter().any(|&(other, _)| other == item) {
            return Err(ITEMS);
        }
        let count = read(&mut fields, 1)?;
        let mut indices = Vec::new();
        for _ in 0..count {
            let index = (read(&mut fields, width)? & mask) as usize;
            if index == 0 || index > property_count || indices.contains(&index) {
                return Err(ITEMS);
            }
            indices.push(index);
        }
        result.push((item, indices));
    }
    if !fields.is_empty() {
        return Err(INVALID);
    }
    Ok(result)
}

/// The one property of `kind` among an item's, with its position.
fn item_property<'a>(
    properties: &[BoxRef<'a>],
    indices: &[usize],
    kind: &[u8; 4],
) -> Result<Option<(usize, BoxRef<'a>)>, Error> {
    let mut matching = indices
        .iter()
        .map(|&index| (index - 1, properties[index - 1]))
        .filter(|(_, property)| &property.kind == kind);
    let first = matching.next();
    if matching.next().is_some() {
        return Err(INVALID);
    }
    Ok(first)
}

/// An item's `pixi`, when present, must agree with its sequence header.
fn check_depth(
    properties: &[BoxRef<'_>],
    indices: &[usize],
    coded: &av1oxide::bitstream::seq_header::SequenceHeader,
) -> Result<(), Error> {
    let Some((_, pixi)) = item_property(properties, indices, b"pixi")? else {
        return Ok(());
    };
    let count = if coded.monochrome { 1 } else { 3 };
    if pixi.body.len() != 5 + count
        || pixi.body[4] as usize != count
        || pixi.body[5..]
            .iter()
            .any(|&depth| depth != 8 + 2 * coded.hbd)
    {
        return Err(ITEMS);
    }
    Ok(())
}
