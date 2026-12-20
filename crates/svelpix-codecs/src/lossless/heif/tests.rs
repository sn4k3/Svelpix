use super::{
    Error, Heif, bmff, push,
    rebuild::{info, location_box, property_box, tile_file},
    signal,
};
use svelpix_syscodec::{RgbImage, availability, encode_heic};

fn fixture() -> Option<Vec<u8>> {
    if let Err(error) = availability() {
        assert!(
            std::env::var_os("SVELPIX_REQUIRE_HEIC").is_none(),
            "{error}"
        );
        eprintln!("HEIC fixture skipped: {error}");
        return None;
    }
    let pixels = (0..4096)
        .flat_map(|i| {
            let v = (i / 64 + i % 64) as u8;
            [v, v + 10, v + 20]
        })
        .collect();
    Some(
        encode_heic(
            &RgbImage {
                width: 64,
                height: 64,
                pixels,
            },
            0.95,
            None,
        )
        .expect("HEIC fixture"),
    )
}

fn boxed(kind: &[u8; 4], bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    push(&mut out, kind, bytes).expect("fixture box");
    out
}

fn reference(out: &mut Vec<u8>, kind: &[u8; 4], from: u8, to: &[u8]) {
    let mut body = vec![0, from, 0, to.len() as u8];
    body.extend(to.iter().flat_map(|&id| [0, id]));
    push(out, kind, &body).expect("fixture reference");
}

fn derived(encoded: &[u8], auxiliary: Option<&[u8]>, metadata: bool, credential: bool) -> Vec<u8> {
    let source = Heif::parse(encoded, false).expect("system codec source");
    let tile = source
        .items
        .get(&source.primary)
        .expect("system codec tile");
    let mut entries = vec![boxed(b"infe", b"\x02\0\0\0\0\x01\0\0grid\0")];
    let mut extents: Vec<&[u8]> = vec![b"\0\0\x01\x01\0\x80\0\x80"];
    let mut props = source
        .properties
        .iter()
        .map(|p| p.raw.to_vec())
        .collect::<Vec<_>>();
    let mut grid_size = vec![0; 4];
    grid_size.extend_from_slice(&128u32.to_be_bytes().repeat(2));
    props.push(boxed(b"ispe", &grid_size));
    let mut associations = vec![(1, vec![props.len() as u16])];
    let mut refs = vec![0; 4];
    reference(&mut refs, b"dimg", 1, &[2, 3, 4, 5]);
    for id in 2..=5 {
        let mut entry = b"\x02\0\0\x01\0\0\0\0hvc1\0".to_vec();
        entry[5] = id;
        entries.push(boxed(b"infe", &entry));
        extents.push(tile.bytes);
        associations.push((u32::from(id), tile.associations.clone()));
    }
    if let Some(auxiliary) = auxiliary {
        entries.push(boxed(b"infe", b"\x02\0\0\x01\0\x06\0\0hvc1\0"));
        extents.push(tile.bytes);
        let mut auxc = vec![0; 4];
        auxc.extend_from_slice(auxiliary);
        props.push(boxed(b"auxC", &auxc));
        let mut tile_assoc = tile.associations.clone();
        tile_assoc.push(props.len() as u16);
        associations.push((6, tile_assoc));
        reference(&mut refs, b"auxl", 6, &[1]);
    }
    if metadata {
        let mut id = extents.len() as u8 + 1;
        let mut entry = b"\x02\0\0\0\0\0\0\0Exif\0".to_vec();
        entry[5] = id;
        entries.push(boxed(b"infe", &entry));
        extents.push(b"\0\0\0\0II\x2a\0\x08\0\0\0\x02\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\x0f\x01\x02\0\x04\0\0\0Cam\0\0\0\0\0");
        reference(&mut refs, b"cdsc", id, &[1]);
        id += 1;
        let mut entry = b"\x02\0\0\0\0\0\0\0mime\0application/rdf+xml\0".to_vec();
        entry[5] = id;
        entries.push(boxed(b"infe", &entry));
        extents.push(b"test XMP");
        reference(
            &mut refs,
            b"cdsc",
            id,
            &[if auxiliary.is_some() { 6 } else { 1 }],
        );
    }
    if credential {
        let id = extents.len() as u8 + 1;
        let mut entry = b"\x02\0\0\0\0\0\0\0jumb\0".to_vec();
        entry[5] = id;
        entries.push(boxed(b"infe", &entry));
        extents.push(b"test credential");
        reference(&mut refs, b"cdsc", id, &[1]);
    }
    let iprp = property_box(
        associations,
        props.iter().map(|b| {
            (
                bmff::take(&mut b.as_slice()).expect("fixture property"),
                None,
            )
        }),
    )
    .expect("fixture properties");
    let mut meta = vec![0; 4];
    push(&mut meta, b"pitm", &[0, 0, 0, 0, 0, 1]).expect("primary");
    meta.extend_from_slice(
        source
            .meta
            .iter()
            .find(|b| b.kind == *b"hdlr")
            .expect("handler")
            .raw,
    );
    info(
        &mut meta,
        &entries.iter().map(Vec::as_slice).collect::<Vec<_>>(),
    )
    .expect("info");
    push(&mut meta, b"iref", &refs).expect("references");
    push(&mut meta, b"iprp", &iprp).expect("properties");
    push(&mut meta, b"idat", extents[0]).expect("grid descriptor");
    let mut file = boxed(b"ftyp", b"heic\0\0\0\0mif1heic");
    let mut locations = vec![(1, 1, 0, extents[0].len() as u64)];
    let mut offset = file.len()
        + 16
        + meta.len()
        + location_box(&vec![(0, 0, 0, 0); extents.len()])
            .expect("locations")
            .len();
    for (index, item) in extents.iter().enumerate().skip(1) {
        locations.push((index as u32 + 1, 0, offset as u64, item.len() as u64));
        offset += item.len();
    }
    meta.extend_from_slice(&location_box(&locations).expect("locations"));
    push(&mut file, b"meta", &meta).expect("meta");
    push(&mut file, b"mdat", &extents[1..].concat()).expect("payloads");
    file
}

#[test]
fn heic_requires_matching_effective_matrix_and_range() {
    let Some(encoded) = fixture() else { return };
    let native = Heif::parse(&encoded, false).expect("system codec source");
    let tile = &native.items[&native.primary];
    let pixels = native.decode(|| false).expect("system codec native decode");
    native
        .encode(&pixels, 95, None, || false)
        .expect("matching signal");

    let hdr = native.properties[tile.configuration.expect("hvcC")].body;
    let vui = signal::read(hdr, native.dimensions).expect("system codec VUI");
    let property = tile.property(&native.properties, b"colr").expect("colr");
    let declared = vui.effective_colour(property);
    eprintln!(
        "HEIC effective colour {declared:?}, VUI {:?}, nclx present {}",
        vui.effective_colour(None),
        property.is_some_and(|p| p.body.starts_with(b"nclx"))
    );

    let icc = boxed(b"colr", b"profICC fixture");
    assert_eq!(
        vui.effective_colour(bmff::take(&mut icc.as_slice())),
        vui.effective_colour(None),
        "ICC leaves the YCbCr signal to the VUI",
    );

    let mut cases = vec![(1, declared.full_range.unwrap_or(false))];
    if let Some(full_range) = declared.full_range {
        cases.push((declared.matrix, !full_range));
    }
    for (matrix, full_range) in cases {
        let nclx = boxed(
            b"colr",
            &[
                b"nclx".as_slice(),
                &1u16.to_be_bytes(),
                &13u16.to_be_bytes(),
                &matrix.to_be_bytes(),
                &[u8::from(full_range) << 7],
            ]
            .concat(),
        );
        let source = tile_file(&native.properties, tile, bmff::take(&mut nclx.as_slice()))
            .expect("nclx fixture");
        let source = Heif::parse(&source, false).expect("source with nclx");
        let decoded = source.decode(|| false).expect("decode nclx fixture");
        // The same request the replacement makes, from the tile's VUI.
        let raw =
            encode_heic(&decoded.image, 0.95, vui.colour.request()).expect("replacement reference");
        let raw = Heif::parse(&raw, false).expect("system codec replacement container");
        let item = &raw.items[&raw.primary];
        let configuration = raw.properties[item.configuration.expect("hvcC")].body;
        let signal = signal::read(configuration, raw.dimensions).expect("replacement VUI");
        let actual =
            signal.effective_colour(item.property(&raw.properties, b"colr").expect("colr"));
        let result = source.encode(&decoded, 95, None, || false);
        if actual.matrix == matrix && actual.full_range == Some(full_range) {
            result.expect("system codec declared the matching matrix and range");
        } else {
            assert!(
                matches!(
                    result,
                    Err(Error::Color(
                        "HEVC encoder colour matrix differs from the source"
                    ))
                ),
                "{result:?}"
            );
        }
    }
}

const GAIN_MAP: &[u8] = b"urn:com:apple:photo:2020:aux:hdrgainmap\0";

#[test]
fn heic_grid_and_metadata_round_trip() {
    let Some(encoded) = fixture() else { return };
    let data = derived(&encoded, None, true, false);
    let source = Heif::parse(&data, false).expect("source grid");
    let decoded = source.decode(|| false).expect("system codec tiles");
    assert_eq!((decoded.image.width, decoded.image.height), (128, 128));
    for rewrite in [
        None,
        Some(
            (|tiff: &[u8]| {
                assert!(tiff.windows(3).any(|b| b == b"Cam"));
                Some(b"II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0".to_vec())
            }) as super::ExifRewrite,
        ),
    ] {
        let output = source
            .encode(&decoded, 95, rewrite, || false)
            .expect("system codec grid encode");
        let candidate = Heif::parse(&output, false).expect("rebuilt grid iloc");
        assert_eq!(candidate.tiles, [2, 3, 4, 5]);
        assert!(source.metadata_equal(&candidate, rewrite));
        let tiff = candidate.exif_tiff().expect("orientation");
        assert_eq!(tiff[18], 6);
        assert_eq!(tiff.windows(3).any(|b| b == b"Cam"), rewrite.is_none());
        assert_eq!(
            candidate
                .items
                .values()
                .any(|item| item.kind == super::Kind::Xmp),
            rewrite.is_none()
        );
        assert_eq!(
            candidate
                .decode(|| false)
                .expect("rebuilt tiles")
                .image
                .pixels
                .len(),
            128 * 128 * 3
        );
    }
}

#[test]
fn heic_apple_gain_map_discard_and_credentials_inventory() {
    let Some(encoded) = fixture() else { return };
    let data = derived(&encoded, Some(GAIN_MAP), true, true);
    assert!(matches!(Heif::parse(&data, false), Err(Error::Hdr(_))));
    let source = Heif::parse(&data, true).expect("discardable gain map");
    assert!(source.hdr_discarded && source.credentials);
    let decoded = source.decode(|| false).expect("SDR base tiles");
    let output = source
        .encode(&decoded, 95, None, || false)
        .expect("without gain map");
    let candidate = Heif::parse(&output, false).expect("SDR HEIF");
    assert!(source.metadata_equal(&candidate, None));
    assert!(!candidate.hdr_discarded && !candidate.credentials);
    assert!(
        !candidate
            .items
            .values()
            .any(|item| item.gain_map || item.hdr_metadata || item.kind == super::Kind::Xmp)
    );
    assert!(
        candidate
            .properties
            .iter()
            .all(|property| property.kind != *b"auxC")
    );
}

#[test]
fn heic_auxiliary_sequence_hdr_unknown_and_corrupt_skip() {
    let Some(encoded) = fixture() else { return };
    let depth = derived(
        &encoded,
        Some(b"urn:mpeg:hevc:2015:auxid:2\0"),
        false,
        false,
    );
    assert!(matches!(
        Heif::parse(&depth, true),
        Err(Error::Unsupported(_))
    ));
    let mut sequence = encoded.clone();
    sequence[8..12].copy_from_slice(b"msf1");
    assert!(matches!(
        Heif::parse(&sequence, false),
        Err(Error::Unsupported(_))
    ));
    let mut unknown = encoded.clone();
    unknown.extend_from_slice(&boxed(b"wxyz", b"unknown"));
    assert!(matches!(
        Heif::parse(&unknown, false),
        Err(Error::Auxiliary(_))
    ));
    assert!(matches!(
        super::color(
            bmff::take(&mut boxed(b"colr", b"nclx\0\x09\0\x10\0\x09\0").as_slice())
                .expect("HDR property")
        ),
        Err(Error::Hdr(_))
    ));
    for length in (0..encoded.len()).step_by(7) {
        assert!(Heif::parse(&encoded[..length], false).is_err());
    }
}
