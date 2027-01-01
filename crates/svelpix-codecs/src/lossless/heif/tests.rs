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
    let encoded = encode_heic(
        &RgbImage {
            width: 64,
            height: 64,
            pixels,
        },
        0.95,
        None,
        &|| false,
    )
    .expect("HEIC fixture");
    // The system encoder's layout differs by platform. Dump the bytes when
    // the parser refuses them, so a CI log is enough to reproduce it.
    if let Err(error) = Heif::parse(&encoded, false) {
        let hex: String = encoded.iter().map(|b| format!("{b:02x}")).collect();
        panic!("system codec HEIC refused: {error:?}\n{hex}");
    }
    Some(encoded)
}

/// `hvcC` NAL unit arrays: the array type byte and its NAL units.
type Arrays = Vec<(u8, Vec<Vec<u8>>)>;

/// The `hvcC` header and its NAL unit arrays.
fn arrays(configuration: &[u8]) -> (Vec<u8>, Arrays) {
    let (head, mut tail) = configuration.split_at(23);
    let mut arrays = Vec::new();
    for _ in 0..head[22] {
        let count = usize::from(u16::from_be_bytes([tail[1], tail[2]]));
        let kind = tail[0];
        tail = &tail[3..];
        let mut nals = Vec::new();
        for _ in 0..count {
            let size = usize::from(u16::from_be_bytes([tail[0], tail[1]]));
            nals.push(tail[2..2 + size].to_vec());
            tail = &tail[2 + size..];
        }
        arrays.push((kind, nals));
    }
    (head.to_vec(), arrays)
}

fn record(head: &[u8], arrays: &[(u8, Vec<Vec<u8>>)]) -> Vec<u8> {
    let mut out = head.to_vec();
    out[22] = arrays.len() as u8;
    for (kind, nals) in arrays {
        out.push(*kind);
        out.extend_from_slice(&(nals.len() as u16).to_be_bytes());
        for nal in nals {
            out.extend_from_slice(&(nal.len() as u16).to_be_bytes());
            out.extend_from_slice(nal);
        }
    }
    out
}

#[test]
fn hvcc_accepts_several_pps_and_declarative_sei() {
    let Some(encoded) = fixture() else { return };
    let native = Heif::parse(&encoded, false).expect("system codec source");
    let tile = &native.items[&native.primary];
    let configuration = native.properties[tile.configuration.expect("hvcC")].body;
    let size = native.dimensions;
    let before = signal::read(configuration, size).expect("fixture VUI");
    let (head, original) = arrays(configuration);
    assert_eq!(record(&head, &original), configuration, "fixture helpers");
    let with = |extra: Arrays, edit: &dyn Fn(&mut Arrays)| {
        let mut arrays = original.clone();
        edit(&mut arrays);
        arrays.extend(extra);
        record(&head, &arrays)
    };
    let pps = |arrays: &mut Arrays| {
        let (_, nals) = arrays
            .iter_mut()
            .find(|(kind, _)| kind & 63 == 34)
            .expect("PPS array");
        nals.push(nals[0].clone());
    };
    let sei = |payload: &[u8]| (0x80 | 39, vec![[&[39 << 1, 1][..], payload].concat()]);

    // Apple's encoder may store more than one PPS and SEI next to them.
    let light_level = sei(&[144, 4, 0, 1, 0, 2, 0x80]);
    for accepted in [
        with(vec![], &pps),
        with(vec![light_level.clone()], &|_| {}),
        with(vec![light_level, sei(&[147, 1, 1, 0x80])], &pps),
    ] {
        assert_eq!(
            signal::read(&accepted, size).expect("accepted hvcC"),
            before
        );
        let declared = signal::declare(&accepted, size, before.colour).expect("same colour");
        assert_eq!(declared, accepted, "declare keeps every array and NAL unit");
    }

    // HDR through SEI, malformed SEI, a second SPS, an array type outside
    // the parameter sets, or a NAL unit in the wrong array still refuse.
    assert!(matches!(
        signal::read(&with(vec![sei(&[147, 1, 18, 0x80])], &|_| {}), size),
        Err(Error::Hdr(_))
    ));
    let sps = |arrays: &mut Arrays| {
        let (_, nals) = arrays
            .iter_mut()
            .find(|(kind, _)| kind & 63 == 33)
            .expect("SPS array");
        nals.push(nals[0].clone());
    };
    for refused in [
        with(vec![sei(&[144, 4, 0, 1])], &|_| {}),
        with(vec![], &sps),
        with(vec![(35, vec![vec![35 << 1, 1, 0x10]])], &|_| {}),
        with(vec![(39, vec![vec![34 << 1, 1, 0x80]])], &|_| {}),
        with(vec![(39, vec![])], &|_| {}),
    ] {
        assert!(signal::read(&refused, size).is_err());
    }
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
    // A grid declares the colour its tiles carry (macOS tiles have a colr).
    let mut grid = vec![props.len() as u16];
    grid.extend(tile.associations.iter().copied().filter(|&association| {
        source.properties[usize::from(association & 0x7fff) - 1].kind == *b"colr"
    }));
    let mut associations = vec![(1, grid)];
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
        let raw = encode_heic(&decoded.image, 0.95, vui.colour.request(), &|| false)
            .expect("replacement reference");
        let raw = Heif::parse(&raw, false).expect("system codec replacement container");
        let item = &raw.items[&raw.primary];
        let configuration = raw.properties[item.configuration.expect("hvcC")].body;
        let signal = signal::read(configuration, raw.dimensions).expect("replacement VUI");
        let actual =
            signal.effective_colour(item.property(&raw.properties, b"colr").expect("colr"));
        let result = source.encode(&decoded, 95, None, || false);
        // Where the codec keeps the coded values, a full-range output takes
        // the source's declarations.
        let kept = svelpix_syscodec::keeps_coded_values()
            && full_range
            && vui.colour.full_range == Some(true)
            && signal.colour.full_range == Some(true)
            && actual.full_range == Some(true);
        if kept || (actual.matrix == matrix && actual.full_range == Some(full_range)) {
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

/// The fixture with its tile's SPS declaring `colour`, as a camera would.
fn declared(native: &Heif<'_>, colour: signal::ColourSignal) -> Option<Vec<u8>> {
    let tile = &native.items[&native.primary];
    let index = tile.configuration.expect("hvcC");
    let configuration = native.properties[index].body;
    let body = match signal::declare(configuration, native.dimensions, colour) {
        Ok(body) => body,
        Err(error) => {
            eprintln!("fixture SPS cannot declare {colour:?}: {error:?}");
            return None;
        }
    };
    let hvcc = boxed(b"hvcC", &body);
    let mut properties = native.properties.clone();
    properties[index] = bmff::take(&mut hvcc.as_slice()).expect("hvcC box");
    Some(tile_file(&properties, tile, None).expect("declared fixture"))
}

#[test]
fn unspecified_colour_matrix_respects_container_signalling() {
    let Some(encoded) = fixture() else { return };
    let native = Heif::parse(&encoded, false).expect("system codec source");
    let tile = &native.items[&native.primary];
    let configuration = native.properties[tile.configuration.expect("hvcC")].body;
    let signal = signal::read(configuration, native.dimensions).expect("fixture VUI");
    let bare = tile_file(&native.properties, tile, None).expect("no container colour");
    assert_eq!(
        Heif::parse(&bare, false)
            .expect("parse bare image")
            .has_unspecified_colour_matrix()
            .expect("read bare image colour"),
        signal.colour.matrix == 2
    );

    for (matrix, unspecified) in [(1, false), (2, true)] {
        let colr = boxed(
            b"colr",
            &[b'n', b'c', b'l', b'x', 0, 1, 0, 13, 0, matrix, 128],
        );
        let colour = bmff::take(&mut colr.as_slice()).expect("NCLX property");
        let tagged = tile_file(&native.properties, tile, Some(colour)).expect("tagged image");
        assert_eq!(
            Heif::parse(&tagged, false)
                .expect("parse tagged image")
                .has_unspecified_colour_matrix()
                .expect("read tagged image colour"),
            unspecified
        );
    }
}

#[test]
fn declare_rewrites_only_the_colour_fields() {
    let Some(encoded) = fixture() else { return };
    let native = Heif::parse(&encoded, false).expect("system codec source");
    let tile = &native.items[&native.primary];
    let configuration = native.properties[tile.configuration.expect("hvcC")].body;
    let before = signal::read(configuration, native.dimensions).expect("fixture VUI");
    assert_eq!(
        signal::declare(configuration, native.dimensions, before.colour).expect("same colour"),
        configuration,
        "declaring the current colour keeps every byte"
    );
    for colour in [(5, 1, 5, true), (1, 13, 6, false), (2, 2, 2, true)] {
        let colour = signal::ColourSignal {
            primaries: colour.0,
            transfer: colour.1,
            matrix: colour.2,
            full_range: Some(colour.3),
        };
        let Ok(body) = signal::declare(configuration, native.dimensions, colour) else {
            // Only an SPS without a colour description refuses, and only colours it cannot hold.
            assert_ne!(
                (colour.primaries, colour.transfer, colour.matrix),
                (2, 2, 2)
            );
            continue;
        };
        let after = signal::read(&body, native.dimensions).expect("declared VUI");
        assert_eq!(after.colour, colour);
        assert_eq!(after.nal_width, before.nal_width);
    }
    let undeclared = signal::ColourSignal {
        full_range: None,
        ..before.colour
    };
    assert!(signal::declare(configuration, native.dimensions, undeclared).is_err());
}

#[test]
fn heic_full_range_camera_colour_is_kept_or_refused() {
    let Some(encoded) = fixture() else { return };
    let native = Heif::parse(&encoded, false).expect("system codec source");
    for full_range in [true, false] {
        // BT.601 primaries and matrix with the BT.709 transfer, as Samsung cameras declare.
        let colour = signal::ColourSignal {
            primaries: 5,
            transfer: 1,
            matrix: 5,
            full_range: Some(full_range),
        };
        assert!(colour.metric_supported());
        let Some(data) = declared(&native, colour) else {
            return;
        };
        let source = Heif::parse(&data, false).expect("camera colour fixture");
        let decoded = source
            .decode(|| false)
            .expect("decode camera colour fixture");
        let results = [
            source.encode(&decoded, 90, None, || false),
            source.resized(&decoded.image, 90, None, || false),
        ];
        for result in results {
            match result {
                Ok(output) => {
                    let output = Heif::parse(&output, false).expect("output container");
                    let item = &output.items[&output.primary];
                    let configuration = output.properties[item.configuration.expect("hvcC")].body;
                    let signal = signal::read(configuration, output.dimensions).expect("VUI");
                    assert_eq!(signal.colour, colour, "output declares the source colour");
                    output.decode(|| false).expect("output decodes");
                }
                Err(Error::Color(_)) => {
                    // A codec that converts with another matrix or range is refused, never relabelled.
                    assert!(
                        !(svelpix_syscodec::keeps_coded_values() && full_range),
                        "full range is kept where the codec keeps coded values"
                    );
                }
                Err(error) => panic!("{error:?}"),
            }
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

/// macOS ImageIO writes light level and mastering display boxes for SDR
/// output. With an SDR transfer they are hints, not HDR; malformed ones stay unknown.
#[test]
fn heic_sdr_light_level_hints_are_accepted_and_malformed_ones_skipped() {
    let Some(encoded) = fixture() else { return };
    let native = Heif::parse(&encoded, false).expect("system codec source");
    let tile = &native.items[&native.primary];
    // Three primaries and the white point, then maximum and minimum luminance.
    let mastering = [1u16.to_be_bytes(); 8].concat().into_iter();
    let mastering = mastering
        .chain(1000u32.to_be_bytes())
        .chain(50u32.to_be_bytes());
    let cases = [
        (boxed(b"clli", &[0, 100, 0, 50]), true),
        (boxed(b"mdcv", &mastering.collect::<Vec<_>>()), true),
        (boxed(b"clli", &[0, 100, 0]), false),
        (boxed(b"mdcv", &[0; 23]), false),
    ];
    for (hint, accepted) in cases {
        let file = tile_file(&native.properties, tile, bmff::take(&mut hint.as_slice()))
            .expect("fixture with hint");
        let parsed = Heif::parse(&file, false);
        if accepted {
            let source = parsed.expect("SDR hint accepted");
            assert!(!source.hdr_discarded);
            source.decode(|| false).expect("decode with hint");
        } else {
            assert!(matches!(parsed, Err(Error::Auxiliary(_))), "{hint:?}");
        }
    }
}

/// A Samsung SEF trailer: entry records, the SEFH directory, its length and
/// the SEFT marker.
fn sef(entries: &[(&[u8], u16, &[u8])]) -> Vec<u8> {
    let mut data = Vec::new();
    let mut directory = Vec::new();
    let mut records = Vec::new();
    for &(name, kind, value) in entries {
        let start = data.len();
        data.extend_from_slice(&[0, 0]);
        data.extend_from_slice(&kind.to_le_bytes());
        data.extend_from_slice(&(name.len() as u32).to_le_bytes());
        data.extend_from_slice(name);
        data.extend_from_slice(value);
        records.push((kind, start, data.len() - start));
    }
    directory.extend_from_slice(b"SEFH");
    directory.extend_from_slice(&106u32.to_le_bytes());
    directory.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for (kind, start, length) in records {
        directory.extend_from_slice(&[0, 0]);
        directory.extend_from_slice(&kind.to_le_bytes());
        directory.extend_from_slice(&((data.len() - start) as u32).to_le_bytes());
        directory.extend_from_slice(&(length as u32).to_le_bytes());
    }
    let length = directory.len() as u32;
    data.extend_from_slice(&directory);
    data.extend_from_slice(&length.to_le_bytes());
    data.extend_from_slice(b"SEFT");
    data
}

const CAPTURE: [(&[u8], u16, &[u8]); 3] = [
    (b"Image_UTC_Data", 0x0a01, b"1700000000000"),
    (b"MCC_Data", 0x0aa1, b"001"),
    (b"Camera_Capture_Mode_Info", 0x0c61, b"1"),
];

#[test]
fn samsung_trailer_accepts_only_capture_info() {
    let capture = sef(&CAPTURE);
    assert!(super::samsung_capture_info(&capture));
    assert!(super::samsung_capture_info(&sef(&CAPTURE[..1])));
    // Motion photos, re-edit data and other entries keep the file skipped.
    let motion = sef(&[CAPTURE[0], (b"MotionPhoto_Data", 0x0a30, b"video")]);
    assert!(!super::samsung_capture_info(&motion));
    // An entry whose own header disagrees with the directory.
    let mut mismatched = capture.clone();
    mismatched[2] ^= 1;
    assert!(!super::samsung_capture_info(&mismatched));
    // Bytes no entry accounts for.
    let mut gap = vec![0];
    gap.extend_from_slice(&capture);
    assert!(!super::samsung_capture_info(&gap));
    for length in 0..capture.len() {
        assert!(!super::samsung_capture_info(&capture[..length]));
    }
    assert!(!super::samsung_capture_info(&sef(&[])));
}

#[test]
fn data_reference_must_be_self_contained() {
    let dinf = boxed(b"dinf", super::SELF_CONTAINED);
    let child = bmff::take(&mut dinf.as_slice()).expect("dinf");
    assert!(super::known_meta_child(&child));
    // A url entry without the self-contained flag points to another file.
    let mut external = super::SELF_CONTAINED.to_vec();
    *external.last_mut().expect("flags") = 0;
    let external = boxed(b"dinf", &external);
    let child = bmff::take(&mut external.as_slice()).expect("dinf");
    assert!(!super::known_meta_child(&child));
    let unknown = boxed(b"wxyz", b"");
    assert!(!super::known_meta_child(
        &bmff::take(&mut unknown.as_slice()).expect("box")
    ));
}

#[test]
fn heic_samsung_trailer_is_kept_or_stripped() {
    let Some(encoded) = fixture() else { return };
    let trailer = boxed(b"sefd", &sef(&CAPTURE));
    let mut data = encoded.clone();
    data.extend_from_slice(&trailer);
    let source = Heif::parse(&data, false).expect("Samsung capture info");
    let decoded = source.decode(|| false).expect("decode");
    let strip = Some((|_: &[u8]| None) as super::ExifRewrite);
    for rewrite in [None, strip] {
        let output = source
            .encode(&decoded, 95, rewrite, || false)
            .expect("encode");
        let candidate = Heif::parse(&output, false).expect("rebuilt");
        assert!(source.metadata_equal(&candidate, rewrite));
        let kept = output.windows(trailer.len()).any(|w| w == trailer);
        assert_eq!(kept, rewrite.is_none());
    }
    let mut motion = encoded;
    motion.extend_from_slice(&boxed(
        b"sefd",
        &sef(&[(b"MotionPhoto_Data", 0x0a30, b"video")]),
    ));
    assert!(matches!(
        Heif::parse(&motion, false),
        Err(Error::Auxiliary(_))
    ));
}

/// A 64x64 HEIC written by macOS ImageIO (from a CI fixture dump): coded
/// 160x64 with a crop, nclx colr, clli and a zero `irot`.
const MACOS_HEIC: &str = concat!(
    "000000246674797068656963000000006d6966314d6950726d6961664d694842",
    "68656963000001856d657461000000000000002168646c720000000000000000",
    "70696374000000000000000000000000000000002464696e660000001c647265",
    "6600000000000000010000000c75726c20000000010000000e7069746d000000",
    "0000010000002369696e6600000000000100000015696e666502000000000100",
    "006876633100000000e569707270000000c46970636f00000013636f6c726e63",
    "6c78000200020006800000000c636c6c6900cb00400000001469737065000000",
    "0000000040000000400000000969726f74000000001070697869000000000308",
    "08080000007068766343010370000000b000000000001ef000fcfdf8f800000b",
    "03a00001001740010c01ffff037000000300b0000003000003001e7024a10001",
    "0022420101037000000300b0000003000003001ea0142041c18f887b91655370",
    "20206008a2000100094401c060acb21014c90000001969706d61000000000000",
    "00010001068102038405860000001e696c6f6300000000440000010001000000",
    "01000001b900000086000000016d6461740000000000000096000000822801af",
    "a3db8085366314ad7653fa9f16305be0a0ae0883fd3b1d1f88a06faa674a6fb6",
    "1e5f7bc3abffec3b8e7c2bf8394e85b75cb3fd5befd4fd307b08d8f76b9f016d",
    "80317fbe98a92a0339416626969c7dcc3fd5e3dffff6f31ffff2add4af168056",
    "fccd6402c5ab4201bfac51e8f2a6d1bb96fcedca47627b0c9c4ed80d79414d",
);

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).expect("hex"))
        .collect()
}

#[test]
fn macos_heic_with_zero_rotation_is_untransformed() {
    let mut bytes = unhex(MACOS_HEIC);
    let heif = Heif::parse(&bytes, false).expect("macOS HEIC");
    assert_eq!(heif.dimensions, (64, 64));
    assert!(!heif.transformed, "a zero irot leaves the image as it is");
    assert_eq!(heif.quarter_turns(), 0);
    let irot = bytes.windows(4).position(|w| w == b"irot").expect("irot") + 4;
    bytes[irot] = 1;
    let turned = Heif::parse(&bytes, false).expect("rotated macOS HEIC");
    assert!(turned.transformed);
    assert_eq!(turned.quarter_turns(), 1);
}
