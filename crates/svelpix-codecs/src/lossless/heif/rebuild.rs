use super::{
    BTreeMap, BoxRef, Error, ExifRewrite, Heif, INVALID, Item, Kind, LAYOUT, RgbImage, exif_tiff,
    push, signal,
};

#[derive(Debug)]
pub struct Decoded {
    pub image: RgbImage,
    tiles: Vec<RgbImage>,
}

use std::borrow::Cow;

use crate::lossless::Metadata;

use signal::{ColourSignal, Signal};

struct Replacement<'a> {
    payload: &'a [u8],
    configuration: Cow<'a, [u8]>,
}

/// The system encoder's `hvcC` declaring the source's colour instead of its
/// own, where the codec keeps the coded values across a decode and an encode
/// ([`svelpix_syscodec::keeps_coded_values`]). The output then describes its
/// samples the way the source described the same samples, through the
/// source's VUI and `colr`. Only full-range source and output qualify,
/// because the range changes the coded values. `None` leaves the encoder's
/// declarations to be compared with the source's.
fn relabel<'a>(
    source: &Signal,
    source_colour: ColourSignal,
    configuration: &'a [u8],
    encoded_colr: Option<BoxRef<'_>>,
    size: (u32, u32),
) -> Result<Option<Cow<'a, [u8]>>, Error> {
    let encoded = signal::read(configuration, size)?;
    let full = |colour: ColourSignal| colour.full_range == Some(true);
    if !svelpix_syscodec::keeps_coded_values()
        || ![
            source.colour,
            source_colour,
            encoded.colour,
            encoded.effective_colour(encoded_colr),
        ]
        .into_iter()
        .all(full)
    {
        return Ok(None);
    }
    if encoded.colour == source.colour {
        return Ok(Some(Cow::Borrowed(configuration)));
    }
    signal::declare(configuration, size, source.colour).map(|c| Some(Cow::Owned(c)))
}

pub(super) fn info(out: &mut Vec<u8>, entries: &[&[u8]]) -> Result<(), Error> {
    let count = u16::try_from(entries.len()).map_err(|_| LAYOUT)?;
    let mut body = vec![0; 4];
    body.extend_from_slice(&count.to_be_bytes());
    for bytes in entries {
        body.extend_from_slice(bytes);
    }
    push(out, b"iinf", &body)
}

pub(super) fn location_box(list: &[(u32, u16, u64, u64)]) -> Result<Vec<u8>, Error> {
    let mut body = vec![2, 0, 0, 0, 0x88, 0];
    body.extend_from_slice(&(list.len() as u32).to_be_bytes());
    for &(id, method, start, length) in list {
        body.extend_from_slice(&id.to_be_bytes());
        body.extend_from_slice(&method.to_be_bytes());
        body.extend_from_slice(&[0, 0, 0, 1]);
        body.extend_from_slice(&start.to_be_bytes());
        body.extend_from_slice(&length.to_be_bytes());
    }
    let mut out = Vec::new();
    push(&mut out, b"iloc", &body)?;
    Ok(out)
}

pub(super) fn property_box<'a>(
    associations: impl IntoIterator<Item = (u32, Vec<u16>)>,
    properties: impl IntoIterator<Item = (BoxRef<'a>, Option<&'a [u8]>)>,
) -> Result<Vec<u8>, Error> {
    let mut ipco = Vec::new();
    for (property, value) in properties {
        if let Some(value) = value {
            push(&mut ipco, &property.kind, value)?;
        } else {
            ipco.extend_from_slice(property.raw);
        }
    }
    let mut ipma = vec![1, 0, 0, 1, 0, 0, 0, 0];
    let mut count = 0u32;
    for (id, indices) in associations {
        if indices.is_empty() {
            continue;
        }
        count += 1;
        ipma.extend_from_slice(&id.to_be_bytes());
        ipma.push(u8::try_from(indices.len()).map_err(|_| LAYOUT)?);
        for index in indices {
            ipma.extend_from_slice(&index.to_be_bytes());
        }
    }
    ipma[4..8].copy_from_slice(&count.to_be_bytes());
    let mut out = Vec::new();
    push(&mut out, b"ipco", &ipco)?;
    push(&mut out, b"ipma", &ipma)?;
    Ok(out)
}

fn property_indices(
    list: &[BoxRef<'_>],
    item: &Item<'_>,
    keep: impl Fn(&[u8; 4]) -> bool,
) -> Vec<usize> {
    item.indices()
        .filter(|&index| keep(&list[index].kind))
        .collect()
}

fn rgb_size(width: u32, height: u32) -> Result<usize, Error> {
    usize::try_from(
        u64::from(width)
            .checked_mul(u64::from(height))
            .and_then(|n| n.checked_mul(3))
            .ok_or(INVALID)?,
    )
    .map_err(|_| INVALID)
}

pub(super) fn tile_file(
    properties: &[BoxRef<'_>],
    item: &Item<'_>,
    color: Option<BoxRef<'_>>,
) -> Result<Vec<u8>, Error> {
    let selected = property_indices(properties, item, |kind| {
        matches!(kind, b"ispe" | b"hvcC" | b"pixi")
    });
    let indices = selected
        .iter()
        .map(|&index| properties[index])
        .chain(color)
        .collect::<Vec<_>>();
    let iprp = property_box(
        [(1, (1..=indices.len() as u16).collect())],
        indices.into_iter().map(|property| (property, None)),
    )?;
    let mut meta = vec![0; 4];
    push(
        &mut meta,
        b"hdlr",
        b"\0\0\0\0\0\0\0\0pict\0\0\0\0\0\0\0\0\0\0\0\0\0",
    )?;
    push(&mut meta, b"pitm", &[0, 0, 0, 0, 0, 1])?;
    let mut entry = Vec::new();
    push(&mut entry, b"infe", b"\x02\0\0\0\0\x01\0\0hvc1\0")?;
    info(&mut meta, &[&entry])?;
    push(&mut meta, b"iprp", &iprp)?;
    let mut out = Vec::new();
    push(&mut out, b"ftyp", b"heic\0\0\0\0mif1heic")?;
    let size = item.bytes.len() as u64;
    let offset = out.len() + 16 + meta.len() + location_box(&[(1, 0, 0, size)])?.len();
    meta.extend_from_slice(&location_box(&[(1, 0, offset as u64, size)])?);
    push(&mut out, b"meta", &meta)?;
    push(&mut out, b"mdat", item.bytes)?;
    Ok(out)
}

fn compose(dimensions: (u32, u32), columns: u32, tiles: &[RgbImage]) -> Result<RgbImage, Error> {
    let (width, height) = dimensions;
    let length = rgb_size(width, height)?;
    let mut pixels = Vec::new();
    pixels
        .try_reserve_exact(length)
        .map_err(|e| Error::Decode(e.to_string()))?;
    pixels.resize(length, 0);
    for (i, tile) in tiles.iter().enumerate() {
        let x = (i as u32 % columns) * tile.width;
        let y = (i as u32 / columns) * tile.height;
        let copy_width = (width - x).min(tile.width) as usize * 3;
        let rows = (height - y).min(tile.height) as usize;
        let stride = tile.width as usize * 3;
        for row in 0..rows {
            let from = row * stride;
            let to = ((y as usize + row) * width as usize + x as usize) * 3;
            pixels[to..to + copy_width].copy_from_slice(&tile.pixels[from..from + copy_width]);
        }
    }
    Ok(RgbImage {
        width,
        height,
        pixels,
    })
}

/// Attach portable metadata to a fresh system-encoded HEIC still.
pub fn attach_metadata(file: Vec<u8>, metadata: &Metadata) -> Result<Vec<u8>, Error> {
    if *metadata == Metadata::default() {
        return Ok(file);
    }

    let image = Heif::parse(&file, false)?;
    if image.credentials
        || image.transformed
        || image
            .items
            .values()
            .any(|item| !matches!(item.kind, Kind::Image | Kind::Grid))
    {
        return Err(LAYOUT);
    }

    let mut entries = Vec::new();
    let mut payloads = Vec::new();
    let mut links: Vec<_> = image
        .references
        .iter()
        .map(|r| (r.kind, r.from, r.to.clone()))
        .collect();
    for (&id, item) in &image.items {
        entries.push(item.entry.to_vec());
        payloads.push((id, item.bytes.to_vec()));
    }
    let mut last_id = image.items.keys().max().copied().ok_or(INVALID)?;
    let mut add_item = |kind: &[u8; 4], name: &[u8], bytes| {
        let id = last_id.checked_add(1).ok_or(LAYOUT)?;
        let short = u16::try_from(id).map_err(|_| LAYOUT)?;
        let mut body = vec![2, 0, 0, 0];
        body.extend_from_slice(&short.to_be_bytes());
        body.extend_from_slice(&[0, 0]);
        body.extend_from_slice(kind);
        body.extend_from_slice(name);
        let mut entry = Vec::new();
        push(&mut entry, b"infe", &body)?;
        entries.push(entry);
        payloads.push((id, bytes));
        links.push((*b"cdsc", id, vec![image.primary]));
        last_id = id;
        Ok(())
    };
    if let Some(exif) = &metadata.exif {
        add_item(b"Exif", b"\0", [&[0; 4], exif.as_slice()].concat())?;
    }
    if let Some(xmp) = &metadata.xmp {
        add_item(b"mime", b"\0application/rdf+xml\0", xmp.clone())?;
    }

    let mut properties: Vec<_> = image.properties.iter().map(|&p| (p, None)).collect();
    let mut icc_box = Vec::new();
    let icc_index = if let Some(icc) = &metadata.icc {
        push(&mut icc_box, b"colr", &[b"prof", icc.as_slice()].concat())?;
        let property = super::boxes(&icc_box)?.into_iter().next().ok_or(INVALID)?;
        properties.push((property, None));
        Some(u16::try_from(properties.len()).map_err(|_| LAYOUT)?)
    } else {
        None
    };
    let associations = image.items.iter().map(|(&id, item)| {
        let mut list = item.associations.clone();
        if let Some(icc) = icc_index.filter(|_| id == image.primary) {
            // Keep the encoder's bitstream and tile colour declarations.
            list.retain(|&association| {
                image.properties[usize::from(association & 0x7fff) - 1].kind != *b"colr"
            });
            list.push(icc);
        }
        (id, list)
    });
    let iprp = property_box(associations, properties)?;
    let packed = image.pack(image.primary, &entries, &payloads, &links, &iprp)?;
    Heif::parse(&packed, false)?;
    Ok(packed)
}

impl Heif<'_> {
    pub fn decode(&self, cancelled: impl Fn() -> bool) -> Result<Decoded, Error> {
        let mut tiles = Vec::new();
        let main_color = self.items[&self.primary].property(&self.properties, b"colr")?;
        for id in &self.tiles {
            if cancelled() {
                return Err(Error::Cancelled);
            }
            let item = &self.items[id];
            let dimensions = item.dimensions.ok_or(INVALID)?;
            let config = self.properties[item.configuration.ok_or(INVALID)?].body;
            let signal = signal::read(config, dimensions)?;
            signal::payload(item.bytes, signal.nal_width)?;
            let tile_color = item.property(&self.properties, b"colr")?;
            if self.tiles.len() > 1
                && tile_color
                    .is_some_and(|tile| main_color.is_none_or(|main| tile.body != main.body))
            {
                return Err(Error::Color(
                    "HEIF grid tile colour differs from the primary colour",
                ));
            }
            let color = tile_color.or(main_color);
            if self.icc.is_none()
                && (!signal.metric_supported()
                    || !signal.effective_colour(color).metric_supported())
            {
                return Err(Error::Color(
                    "unsupported HEIF colour signalling for scoring",
                ));
            }
            let file = tile_file(&self.properties, item, color)?;
            let raster = svelpix_syscodec::decode_heic(
                &file,
                u64::from(dimensions.0) * u64::from(dimensions.1),
                &cancelled,
            )
            .map_err(|error| system_codec(error, Error::Decode))?;
            if (raster.width, raster.height) != dimensions
                || raster.pixels.len() != rgb_size(raster.width, raster.height)?
            {
                return Err(INVALID);
            }
            tiles.push(raster);
        }
        let image = compose(self.dimensions, self.columns, &tiles)?;
        Ok(Decoded { image, tiles })
    }

    pub fn encode(
        &self,
        source: &Decoded,
        quality: u8,
        rewrite: Option<ExifRewrite>,
        cancelled: impl Fn() -> bool,
    ) -> Result<Vec<u8>, Error> {
        let request = self.tiles.first().and_then(|id| {
            let item = &self.items[id];
            let configuration = self.properties[item.configuration?].body;
            signal::read(configuration, item.dimensions?)
                .ok()?
                .colour
                .request()
        });
        let encoded = source
            .tiles
            .iter()
            .map(|tile| {
                if cancelled() {
                    return Err(Error::Cancelled);
                }
                svelpix_syscodec::encode_heic(tile, f32::from(quality) / 100.0, request, &cancelled)
                    .map_err(|error| system_codec(error, Error::Encode))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let parsed = encoded
            .iter()
            .map(|file| Heif::parse(file, false))
            .collect::<Result<Vec<_>, _>>()?;
        let main_color = self.items[&self.primary].property(&self.properties, b"colr")?;
        let replacements = self
            .tiles
            .iter()
            .copied()
            .zip(&parsed)
            .map(|(id, output)| {
                if output.tiles != [output.primary] || output.credentials {
                    return Err(LAYOUT);
                }
                let original = &self.items[&id];
                let candidate = &output.items[&output.primary];
                let size = original.dimensions.ok_or(INVALID)?;
                if candidate.dimensions != Some(size) {
                    return Err(LAYOUT);
                }
                let configuration = output.properties[candidate.configuration.ok_or(INVALID)?].body;
                let old = self.properties[original.configuration.ok_or(INVALID)?].body;
                let source_signal = signal::read(old, size)?;
                let source_color = original.property(&self.properties, b"colr")?.or(main_color);
                let source_color = source_signal.effective_colour(source_color);
                let encoded_colr = candidate.property(&output.properties, b"colr")?;
                let relabelled = relabel(
                    &source_signal,
                    source_color,
                    configuration,
                    encoded_colr,
                    size,
                )?;
                // A relabelled tile takes the source's declarations and colr.
                let (configuration, encoded_signal, encoded_color) = match relabelled {
                    Some(configuration) => {
                        let encoded = signal::read(&configuration, size)?;
                        (configuration, encoded, source_color)
                    }
                    None => {
                        let encoded = signal::read(configuration, size)?;
                        let colour = encoded.effective_colour(encoded_colr);
                        (Cow::Borrowed(configuration), encoded, colour)
                    }
                };
                // Compare the encoder's declarations before rebuilding with the source colr.
                if source_color.matrix != encoded_color.matrix
                    || source_color.full_range != encoded_color.full_range
                {
                    return Err(Error::Color(
                        "HEVC encoder colour matrix differs from the source",
                    ));
                }
                if source_signal != encoded_signal {
                    return Err(Error::Unsupported(
                        "HEVC encoder changed bit depth, chroma or colour signalling",
                    ));
                }
                Ok((
                    id,
                    Replacement {
                        payload: candidate.bytes,
                        configuration,
                    },
                ))
            })
            .collect::<Result<BTreeMap<_, _>, _>>()?;
        self.rebuild(&replacements, rewrite)
    }

    /// Quarter turns of the primary image's `irot`, which the display applies.
    pub fn quarter_turns(&self) -> u8 {
        self.items.get(&self.primary).map_or(0, |main| {
            main.indices()
                .map(|i| self.properties[i])
                .find(|p| p.kind == *b"irot")
                .and_then(|p| p.body.first())
                .map_or(0, |turns| turns & 3)
        })
    }

    /// A HEIF of `image` encoded by the system codec, carrying this file's colour
    /// property, rotation, mirroring and EXIF/XMP. Thumbnails, gain maps and
    /// credentials describe the old picture and are left out.
    pub fn resized(
        &self,
        image: &RgbImage,
        quality: u8,
        rewrite: Option<ExifRewrite>,
        cancelled: impl Fn() -> bool,
    ) -> Result<Vec<u8>, Error> {
        let main = self.items.get(&self.primary).ok_or(INVALID)?;
        if main
            .indices()
            .any(|i| matches!(&self.properties[i].kind, b"clap" | b"pasp"))
        {
            return Err(Error::Unsupported(
                "HEIF with crop or aspect properties cannot be resized",
            ));
        }
        if cancelled() {
            return Err(Error::Cancelled);
        }
        let tile = self
            .tiles
            .first()
            .and_then(|id| self.items.get(id))
            .ok_or(INVALID)?;
        let source_signal = signal::read(
            self.properties[tile.configuration.ok_or(INVALID)?].body,
            tile.dimensions.ok_or(INVALID)?,
        )?;
        let file = svelpix_syscodec::encode_heic(
            image,
            f32::from(quality) / 100.0,
            source_signal.colour.request(),
            &cancelled,
        )
        .map_err(|error| system_codec(error, Error::Encode))?;
        let output = Heif::parse(&file, false)?;
        if output.credentials
            || output.transformed
            || output.dimensions != (image.width, image.height)
            || output
                .items
                .values()
                .any(|i| !matches!(i.kind, Kind::Image | Kind::Grid))
        {
            return Err(LAYOUT);
        }
        let main_color = main.property(&self.properties, b"colr")?;
        let tile_color = tile.property(&self.properties, b"colr")?;
        let source_colour = source_signal.effective_colour(tile_color.or(main_color));
        let mut relabelled = BTreeMap::new();
        for id in &output.tiles {
            let item = output.items.get(id).ok_or(INVALID)?;
            let index = item.configuration.ok_or(INVALID)?;
            let size = item.dimensions.ok_or(INVALID)?;
            let encoded_colr = item.property(&output.properties, b"colr")?;
            let configuration = output.properties[index].body;
            // A relabelled tile takes the source's declarations and colr.
            let (encoded, colour) = match relabel(
                &source_signal,
                source_colour,
                configuration,
                encoded_colr,
                size,
            )? {
                Some(configuration) => {
                    let encoded = signal::read(&configuration, size)?;
                    if let Cow::Owned(configuration) = configuration {
                        relabelled.insert(index, configuration);
                    }
                    (encoded, source_colour)
                }
                None => {
                    let encoded = signal::read(configuration, size)?;
                    let colour = encoded.effective_colour(encoded_colr);
                    (encoded, colour)
                }
            };
            if colour.matrix != source_colour.matrix
                || colour.full_range != source_colour.full_range
            {
                return Err(Error::Color(
                    "HEVC encoder colour matrix differs from the source",
                ));
            }
            if !source_signal.same_coding(&encoded) {
                return Err(Error::Unsupported(
                    "HEVC encoder changed bit depth, chroma or colour signalling",
                ));
            }
        }

        // Properties: the encoder's own minus its colour and its zero
        // rotation (macOS writes one), then the source's.
        let mut properties: Vec<(BoxRef<'_>, Option<&[u8]>)> = Vec::new();
        let mut remap = vec![0u16; output.properties.len()];
        for (index, property) in output.properties.iter().enumerate() {
            if matches!(&property.kind, b"irot" | b"imir") && !super::identity_rotation(*property) {
                return Err(LAYOUT);
            }
            if property.kind != *b"colr" && property.kind != *b"irot" {
                properties.push((*property, relabelled.get(&index).map(Vec::as_slice)));
                remap[index] = u16::try_from(properties.len()).map_err(|_| LAYOUT)?;
            }
        }
        let mut add = |property, essential: u16| -> Result<u16, Error> {
            properties.push((property, None));
            Ok(essential | u16::try_from(properties.len()).map_err(|_| LAYOUT)?)
        };
        let single = output.tiles == [output.primary];
        let primary_colour = main_color.or(if single { tile_color } else { None });
        let primary_colour = primary_colour.map(|p| add(p, 0)).transpose()?;
        let tile_colour = match tile_color.or(main_color) {
            Some(p) if !single => Some(add(p, 0)?),
            _ => None,
        };
        let mut transforms = Vec::new();
        for (&association, index) in main.associations.iter().zip(main.indices()) {
            let property = self.properties[index];
            if matches!(&property.kind, b"irot" | b"imir") {
                transforms.push(add(property, association & 0x8000)?);
            }
        }
        let mut associations = Vec::new();
        for (&id, item) in &output.items {
            let mut list: Vec<u16> = item
                .associations
                .iter()
                .zip(item.indices())
                .filter(|&(_, index)| remap[index] != 0)
                .map(|(&association, index)| (association & 0x8000) | remap[index])
                .collect();
            if id == output.primary {
                list.extend(primary_colour);
                list.extend(&transforms);
            } else if output.tiles.contains(&id) {
                list.extend(tile_colour);
            }
            associations.push((id, list));
        }

        // Items: the encoder's images, then the source's metadata described by them.
        let mut next = output.items.keys().max().copied().unwrap_or(0) + 1;
        let mut entries: Vec<Vec<u8>> = Vec::new();
        let mut payloads: Vec<(u32, Vec<u8>)> = Vec::new();
        let mut links: Vec<([u8; 4], u32, Vec<u32>)> = output
            .references
            .iter()
            .map(|r| (r.kind, r.from, r.to.clone()))
            .collect();
        for (&id, item) in &output.items {
            entries.push(item.entry.to_vec());
            payloads.push((id, item.bytes.to_vec()));
        }
        for item in self.items.values() {
            if item.hdr_metadata {
                continue;
            }
            let (kind, name, bytes): (&[u8; 4], &[u8], Vec<u8>) = match item.kind {
                Kind::Exif => match rewrite {
                    None => (b"Exif", b"\0", item.bytes.to_vec()),
                    Some(rewrite) => match exif_tiff(item.bytes).and_then(rewrite) {
                        Some(tiff) => (b"Exif", b"\0", [&[0; 4], tiff.as_slice()].concat()),
                        None => continue,
                    },
                },
                Kind::Xmp if rewrite.is_none() => {
                    (b"mime", b"\0application/rdf+xml\0", item.bytes.to_vec())
                }
                _ => continue,
            };
            let id = next;
            next += 1;
            let short = u16::try_from(id).map_err(|_| LAYOUT)?;
            let mut body = vec![2, 0, 0, 0];
            body.extend_from_slice(&short.to_be_bytes());
            body.extend_from_slice(&[0, 0]);
            body.extend_from_slice(kind);
            body.extend_from_slice(name);
            let mut entry = Vec::new();
            push(&mut entry, b"infe", &body)?;
            entries.push(entry);
            payloads.push((id, bytes));
            links.push((*b"cdsc", id, vec![output.primary]));
        }

        let iprp = property_box(associations, properties)?;
        self.pack(output.primary, &entries, &payloads, &links, &iprp)
    }

    fn pack(
        &self,
        primary: u32,
        entries: &[Vec<u8>],
        payloads: &[(u32, Vec<u8>)],
        links: &[([u8; 4], u32, Vec<u32>)],
        iprp: &[u8],
    ) -> Result<Vec<u8>, Error> {
        let wide = links
            .iter()
            .flat_map(|(_, from, to)| std::iter::once(from).chain(to))
            .any(|&id| id > 0xffff);
        let mut refs = vec![u8::from(wide), 0, 0, 0];
        let put = |body: &mut Vec<u8>, value: u32| {
            if wide {
                body.extend_from_slice(&value.to_be_bytes());
            } else {
                body.extend_from_slice(&(value as u16).to_be_bytes());
            }
        };
        for (kind, from, to) in links {
            let mut body = Vec::new();
            put(&mut body, *from);
            let count = u16::try_from(to.len()).map_err(|_| LAYOUT)?;
            body.extend_from_slice(&count.to_be_bytes());
            for &target in to {
                put(&mut body, target);
            }
            push(&mut refs, kind, &body)?;
        }
        let entry_slices: Vec<&[u8]> = entries.iter().map(Vec::as_slice).collect();
        let hdlr = super::one(&self.meta, b"hdlr")?.ok_or(INVALID)?;
        let ftyp = super::one(&self.top, b"ftyp")?.ok_or(INVALID)?;
        let make_meta = |base: u64| -> Result<Vec<u8>, Error> {
            let mut meta = vec![0; 4];
            meta.extend_from_slice(hdlr.raw);
            let mut pitm = vec![1, 0, 0, 0];
            pitm.extend_from_slice(&primary.to_be_bytes());
            push(&mut meta, b"pitm", &pitm)?;
            info(&mut meta, &entry_slices)?;
            if refs.len() > 4 {
                push(&mut meta, b"iref", &refs)?;
            }
            push(&mut meta, b"iprp", iprp)?;
            let mut offset = base;
            let list: Vec<(u32, u16, u64, u64)> = payloads
                .iter()
                .map(|(id, bytes)| {
                    let start = offset;
                    offset += bytes.len() as u64;
                    (*id, 0, start, bytes.len() as u64)
                })
                .collect();
            meta.extend_from_slice(&location_box(&list)?);
            Ok(meta)
        };
        let meta_len = make_meta(0)?.len() as u64 + 8;
        let base = ftyp.raw.len() as u64 + meta_len + 8;
        let mut out = ftyp.raw.to_vec();
        push(&mut out, b"meta", &make_meta(base)?)?;
        let mdat: Vec<u8> = payloads
            .iter()
            .flat_map(|(_, b)| b.iter().copied())
            .collect();
        push(&mut out, b"mdat", &mdat)?;
        Ok(out)
    }

    pub fn metadata_equal(&self, candidate: &Self, rewrite: Option<ExifRewrite>) -> bool {
        if self.tiles != candidate.tiles || self.dimensions != candidate.dimensions {
            return false;
        }
        let replacements = self
            .tiles
            .iter()
            .map(|&id| {
                let original = &self.items[&id];
                let item = candidate.items.get(&id)?;
                let size = original.dimensions?;
                let old = self.properties[original.configuration?].body;
                let new = candidate.properties[item.configuration?].body;
                if item.dimensions != Some(size)
                    || signal::read(old, size).ok()? != signal::read(new, size).ok()?
                {
                    return None;
                }
                Some((
                    id,
                    Replacement {
                        payload: item.bytes,
                        configuration: Cow::Borrowed(new),
                    },
                ))
            })
            .collect::<Option<BTreeMap<_, _>>>();
        replacements.is_some_and(|replacements| {
            self.rebuild(&replacements, rewrite)
                .is_ok_and(|bytes| bytes == candidate.data)
        })
    }

    fn rebuild(
        &self,
        replacements: &BTreeMap<u32, Replacement<'_>>,
        rewrite: Option<ExifRewrite>,
    ) -> Result<Vec<u8>, Error> {
        let mut entries = Vec::new();
        let mut data = [Vec::new(), Vec::new()];
        let mut locations = Vec::new();
        let mut kept = BTreeMap::new();
        let mut property_kept = vec![true; self.properties.len()];
        for item in self.items.values() {
            if item.gain_map {
                for index in item.indices() {
                    property_kept[index] = false;
                }
            }
        }
        let mut ordered = self.items.iter().collect::<Vec<_>>();
        ordered.sort_by_key(|(_, item)| (item.storage, item.offset));
        let storage = [
            super::one(&self.top, b"mdat")?,
            super::one(&self.meta, b"idat")?,
        ];
        let mut previous_end = [0; 2];
        for (&id, item) in ordered {
            let body = storage[item.storage].ok_or(INVALID)?.body;
            data[item.storage].extend_from_slice(&body[previous_end[item.storage]..item.offset]);
            previous_end[item.storage] = item.offset + item.bytes.len();
            if item.hdr_metadata {
                continue;
            }
            let replacement;
            let bytes = match item.kind {
                Kind::Image if item.gain_map => continue,
                Kind::Credentials => continue,
                Kind::Xmp if rewrite.is_some() => continue,
                Kind::Exif if rewrite.is_some() => {
                    let Some(tiff) =
                        exif_tiff(item.bytes).and_then(|b| rewrite.and_then(|rewrite| rewrite(b)))
                    else {
                        continue;
                    };
                    replacement = [&[0; 4], tiff.as_slice()].concat();
                    &replacement
                }
                _ => replacements
                    .get(&id)
                    .map_or(item.bytes, |replacement| replacement.payload),
            };
            for index in item.indices() {
                property_kept[index] = true;
            }
            entries.push(item.entry);
            let store = &mut data[item.storage];
            locations.push((
                id,
                item.storage as u16,
                store.len() as u64,
                bytes.len() as u64,
            ));
            store.extend_from_slice(bytes);
            kept.insert(id, item);
        }
        for (i, body) in storage.into_iter().enumerate() {
            if let Some(body) = body {
                data[i].extend_from_slice(&body.body[previous_end[i]..]);
            }
        }
        let mut remap = vec![0; self.properties.len()];
        let mut next = 1u16;
        let mut properties = self
            .properties
            .iter()
            .copied()
            .enumerate()
            .filter_map(|(index, property)| {
                if !property_kept[index] {
                    return None;
                }
                remap[index] = next;
                next += 1;
                Some((property, None))
            })
            .collect::<Vec<_>>();

        // A shared hvcC may need separate entries once the system encoder has encoded each tile
        // independently. Keep the original value at its slot for unmodified images.
        let mut configurations: BTreeMap<usize, Vec<(&[u8], u16)>> = BTreeMap::new();
        for (&id, item) in &kept {
            if !replacements.contains_key(&id)
                && let Some(index) = item.configuration
            {
                configurations
                    .entry(index)
                    .or_insert_with(|| vec![(self.properties[index].body, remap[index])]);
            }
        }
        let mut overrides = BTreeMap::new();
        for (&id, replacement) in replacements {
            let configuration: &[u8] = &replacement.configuration;
            let index = kept
                .get(&id)
                .and_then(|item| item.configuration)
                .ok_or(INVALID)?;
            let variants = configurations.entry(index).or_default();
            if let Some((_, position)) = variants.iter().find(|(body, _)| *body == configuration) {
                overrides.insert(id, *position);
            } else {
                let position = if variants.is_empty() {
                    let position = remap[index];
                    properties[usize::from(position) - 1].1 = Some(configuration);
                    position
                } else {
                    properties.push((self.properties[index], Some(configuration)));
                    u16::try_from(properties.len()).map_err(|_| LAYOUT)?
                };
                variants.push((configuration, position));
                overrides.insert(id, position);
            }
        }
        let changed_associations = kept.len() != self.items.len()
            || overrides.iter().any(|(id, &new)| {
                kept[id]
                    .configuration
                    .is_some_and(|index| remap[index] != new)
            });
        let mut iprp = property_box(
            kept.iter().map(|(&id, item)| {
                (
                    id,
                    item.associations
                        .iter()
                        .zip(item.indices())
                        .map(|(&old, index)| {
                            let position = if item.configuration == Some(index) {
                                overrides.get(&id).copied().unwrap_or(remap[index])
                            } else {
                                remap[index]
                            };
                            (old & 0x8000) | position
                        })
                        .collect(),
                )
            }),
            properties,
        )?;
        let original_iprp = super::one(&self.meta, b"iprp")?.ok_or(INVALID)?;
        let mut iprp_children = super::boxes(&iprp)?;
        let ipco = super::one(&iprp_children, b"ipco")?.ok_or(INVALID)?;
        let rebuilt_ipma = super::one(&iprp_children, b"ipma")?.ok_or(INVALID)?;
        iprp_children = super::boxes(original_iprp.body)?;
        let mut properties = Vec::new();
        for child in iprp_children {
            let bytes = match &child.kind {
                b"ipco" => ipco.raw,
                b"ipma" if !changed_associations => child.raw,
                b"ipma" => rebuilt_ipma.raw,
                _ => return Err(INVALID),
            };
            properties.extend_from_slice(bytes);
        }
        iprp = properties;
        let mut iinf = Vec::new();
        info(&mut iinf, &entries)?;
        let mut refs = match super::one(&self.meta, b"iref")? {
            Some(original) => original.body.get(..4).ok_or(INVALID)?.to_vec(),
            None => Vec::new(),
        };
        for r in &self.references {
            if kept.contains_key(&r.from) && r.to.iter().all(|id| kept.contains_key(id)) {
                refs.extend_from_slice(r.raw);
            }
        }
        let make_meta = |locations: &[(u32, u16, u64, u64)]| -> Result<Vec<u8>, Error> {
            let mut meta = vec![0; 4];
            for original in &self.meta {
                match &original.kind {
                    b"iloc" => meta.extend_from_slice(&location_box(locations)?),
                    b"iinf" if kept.len() != self.items.len() => meta.extend_from_slice(&iinf),
                    b"iprp" => push(&mut meta, b"iprp", &iprp)?,
                    b"iref" if refs.len() == 4 => {}
                    b"iref" => push(&mut meta, b"iref", &refs)?,
                    b"idat" if original.body != data[1] => push(&mut meta, b"idat", &data[1])?,
                    _ => meta.extend_from_slice(original.raw),
                }
            }
            Ok(meta)
        };
        // Credentials never survive a re-encode; Samsung capture info is metadata.
        let dropped =
            |b: &BoxRef<'_>| b.kind == *b"jumb" || (b.kind == *b"sefd" && rewrite.is_some());
        let meta = make_meta(&locations)?;
        let before_mdat: usize = self
            .top
            .iter()
            .take_while(|b| b.kind != *b"mdat")
            .filter(|b| !dropped(b))
            .map(|b| {
                if b.kind == *b"meta" {
                    meta.len() + 8
                } else {
                    b.raw.len()
                }
            })
            .sum();
        let base = (before_mdat + 8) as u64;
        for (_, method, start, _) in &mut locations {
            if *method == 0 {
                *start += base;
            }
        }
        let meta = make_meta(&locations)?;
        let mut out = Vec::new();
        for original in &self.top {
            match &original.kind {
                b"meta" => push(&mut out, b"meta", &meta)?,
                b"mdat" => push(&mut out, b"mdat", &data[0])?,
                _ if dropped(original) => {}
                _ => out.extend_from_slice(original.raw),
            }
        }
        Ok(out)
    }
}

/// A system codec failure; `failed` names the direction it happened in.
fn system_codec(error: svelpix_syscodec::Error, failed: fn(String) -> Error) -> Error {
    match error {
        svelpix_syscodec::Error::Codec(message) => failed(message),
        svelpix_syscodec::Error::Stalled(message) => Error::Stalled(message),
        svelpix_syscodec::Error::Cancelled => Error::Cancelled,
    }
}
