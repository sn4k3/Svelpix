//! JPEG: marker segments, frame, tables, gain map and motion video.

use svelpix_container::jpeg::{
    EXTENDED_XMP_ID, FrameCoding, FrameInfo, JpegInventory, SegmentKind, XMP_ID,
};
use svelpix_container::{analyze, gainmap, motion, optimizers, quant};

use super::{Found, Table, Text, Value, be16, density, key, named, number, raw, row, yes_no};

/// Codes per length of the tables in ITU-T T.81 Annex K.3, which encoders
/// use when they do not optimize the Huffman coding.
const STANDARD_HUFFMAN: [[u8; 16]; 4] = [
    [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0],
    [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0],
    [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 125],
    [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 119],
];

fn segment_name(marker: u8, kind: SegmentKind) -> String {
    let marker = match marker {
        0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => {
            format!("SOF{}", marker - 0xC0)
        }
        0xC4 => "DHT".into(),
        0xCC => "DAC".into(),
        0xDA => "SOS".into(),
        0xDB => "DQT".into(),
        0xDC => "DNL".into(),
        0xDD => "DRI".into(),
        0xE0..=0xEF => format!("APP{}", marker - 0xE0),
        0xFE => "COM".into(),
        other => format!("0x{other:02X}"),
    };
    let detail = match kind {
        SegmentKind::Jfif => "JFIF",
        SegmentKind::Jfxx => "JFXX",
        SegmentKind::Exif => "EXIF",
        SegmentKind::Xmp => "XMP",
        SegmentKind::ExtendedXmp => "Extended XMP",
        SegmentKind::Icc { sequence, count } => {
            return format!("{marker} ICC {sequence}/{count}");
        }
        SegmentKind::Iptc => "Photoshop / IPTC",
        SegmentKind::Mpf => "MPF",
        SegmentKind::Adobe { .. } => "Adobe",
        SegmentKind::IsoGainMap => "ISO 21496-1",
        SegmentKind::FlashPix => "FlashPix",
        SegmentKind::CameraSettings => "Camera settings",
        SegmentKind::VendorDebug => "Camera debug data",
        _ => return marker,
    };
    format!("{marker} {detail}")
}

fn color_model(frame: &FrameInfo, adobe: Option<u8>) -> Text {
    let ids: Vec<u8> = frame.components.iter().map(|c| c.id).collect();
    Text::Raw(
        match (ids.as_slice(), adobe) {
            ([_], _) => return Text::Key("inspect-gray"),
            ([_, _, _], Some(0)) | (b"RGB", _) => "RGB",
            ([_, _, _], _) => "YCbCr",
            ([_, _, _, _], Some(2)) => "YCCK",
            ([_, _, _, _], _) => "CMYK",
            _ => "?",
        }
        .into(),
    )
}

/// `4:2:0` where that notation fits, otherwise every component's factors.
fn sampling(frame: &FrameInfo) -> Option<String> {
    let [luma, chroma @ ..] = frame.components.as_slice() else {
        return None;
    };
    let first = chroma.first()?;
    let even = chroma.len() == 2
        && chroma
            .iter()
            .all(|c| (c.h_sampling, c.v_sampling) == (first.h_sampling, first.v_sampling));
    let ratio = |a: u8, b: u8| (b != 0 && a.is_multiple_of(b)).then(|| a / b);
    let common = match (
        ratio(luma.h_sampling, first.h_sampling),
        ratio(luma.v_sampling, first.v_sampling),
    ) {
        (Some(1), Some(1)) => Some("4:4:4"),
        (Some(2), Some(1)) => Some("4:2:2"),
        (Some(2), Some(2)) => Some("4:2:0"),
        (Some(1), Some(2)) => Some("4:4:0"),
        (Some(4), Some(1)) => Some("4:1:1"),
        (Some(4), Some(2)) => Some("4:1:0"),
        _ => None,
    };
    Some(match common.filter(|_| even) {
        Some(name) => name.into(),
        None => frame
            .components
            .iter()
            .map(|c| format!("{}×{}", c.h_sampling, c.v_sampling))
            .collect::<Vec<_>>()
            .join(", "),
    })
}

/// Codes per length of every Huffman table, in file order.
fn huffman(data: &[u8], inventory: &JpegInventory) -> Vec<Table> {
    let mut tables = Vec::new();
    for segment in inventory.segments_of(|k| k == SegmentKind::HuffmanTable) {
        let mut rest = data.get(segment.payload.clone()).unwrap_or_default();
        while let Some((class, counts)) = rest
            .split_first()
            .and_then(|(class, body)| Some((class, body.first_chunk::<16>()?)))
        {
            let codes: usize = counts.iter().map(|&n| usize::from(n)).sum();
            tables.push(Table {
                label: Text::Raw(if class >> 4 == 0 { "DC" } else { "AC" }.into()),
                id: (class & 15).to_string(),
                columns: 16,
                values: counts.iter().map(|&n| u16::from(n)).collect(),
            });
            rest = rest.get(17 + codes..).unwrap_or_default();
        }
    }
    tables
}

pub fn read(data: &[u8], found: &mut Found) -> Option<()> {
    let inventory = match JpegInventory::parse(data) {
        Ok(inventory) => inventory,
        Err(error) => {
            found
                .image
                .push(row("inspect-problem", raw(error.to_string())));
            return None;
        }
    };
    let signals = analyze(data, &inventory);
    let frame = &inventory.frame;
    found.size = Some((frame.width.into(), frame.height.into()));
    found.channels = u32::try_from(frame.components.len()).ok();
    found.depth = Some(frame.precision.into());
    let color = color_model(frame, signals.adobe_transform);
    let has_chroma = matches!(&color, Text::Raw(name) if name.starts_with("YC"));
    found.color = Some(color);
    found.method = Some(Text::Key(frame.coding.l10n_key()));
    found.lossless = Some(matches!(
        frame.coding,
        FrameCoding::Lossless | FrameCoding::ArithmeticLossless
    ));

    let mut coded = 0;
    found.part("SOI", 0, 2);
    for segment in &inventory.segments {
        let body = data.get(segment.payload.clone()).unwrap_or_default();
        found.part(
            segment_name(segment.marker, segment.kind),
            segment.range.start,
            segment.range.len(),
        );
        match segment.kind {
            SegmentKind::Exif if found.exif.is_none() => {
                found.exif = body.get(6..).map(<[u8]>::to_vec);
            }
            SegmentKind::Xmp => found
                .xmp
                .extend(body.get(XMP_ID.len()..).map(<[u8]>::to_vec)),
            SegmentKind::Iptc if found.iptc.is_none() => found.iptc = Some(body.to_vec()),
            SegmentKind::Comment => found.text("COM", body),
            SegmentKind::CameraSettings => found.text("APP6", body),
            SegmentKind::Jfif if body.len() >= 12 => {
                let unit = match body[7] {
                    1 => Some("dpi"),
                    2 => Some("dpcm"),
                    _ => None,
                };
                if let (Some(x), Some(y)) = (be16(body, 8), be16(body, 10)) {
                    found.image.extend(density(x.into(), y.into(), unit));
                }
            }
            SegmentKind::RestartInterval => {
                if let Some(interval) = be16(body, 0) {
                    found
                        .compression
                        .push(row("inspect-restart", number(interval)));
                }
            }
            _ => {}
        }
        if let Some(entropy) = &segment.entropy {
            coded += entropy.len();
            found.structure.push(row(
                "inspect-scan-data",
                Value::Part {
                    offset: entropy.start as u64,
                    bytes: entropy.len() as u64,
                },
            ));
        }
    }
    found.part("EOI", inventory.eoi_end - 2, 2);
    // The remaining parts belong to one packet, split by offset.
    found.xmp.extend(extended_xmp(data, &inventory));
    found.coded = Some(coded as u64);
    found.icc = inventory.icc_profile(data);

    if let Some(sampling) = sampling(frame).filter(|_| has_chroma) {
        found
            .compression
            .push(row("inspect-subsampling", raw(sampling)));
    }
    found
        .compression
        .push(row("inspect-scans", number(inventory.scan_count as u32)));
    if let Some(quality) = quant::estimate_quality(data, &inventory) {
        found
            .compression
            .push(row("cli-inspect-quality", number(quality.quality)));
        found.encoder.push(row(
            "inspect-quant-tables",
            key(if quality.exact {
                "inspect-tables-standard"
            } else {
                "inspect-tables-custom"
            }),
        ));
    }
    found.huffman = huffman(data, &inventory);
    if !found.huffman.is_empty() {
        let standard = found.huffman.iter().all(|t| {
            STANDARD_HUFFMAN
                .iter()
                .any(|s| s.map(u16::from) == *t.values)
        });
        found.encoder.push(row(
            "inspect-huffman-tables",
            key(if standard {
                "inspect-tables-standard"
            } else {
                "inspect-tables-optimized"
            }),
        ));
    }
    if let Some(tool) = optimizers::signature(data, &inventory) {
        found.encoder.push(row("inspect-optimized-by", raw(tool)));
    }
    if let Some(transform) = signals.adobe_transform {
        found
            .encoder
            .push(named("Adobe APP14 transform", number(transform)));
    }
    let luma = frame.components.first().map(|c| c.quant_table);
    found.quant = quant::tables(data, &inventory)
        .unwrap_or_default()
        .into_iter()
        .map(|table| Table {
            label: Text::Key(match luma {
                Some(id) if has_chroma && id == table.id => "inspect-table-luma",
                Some(_) if has_chroma => "inspect-table-chroma",
                _ => "inspect-table",
            }),
            id: table.id.to_string(),
            columns: 8,
            values: table.values.to_vec(),
        })
        .collect();

    if signals.hdr_detected() {
        found.hdr.push(row("cli-inspect-hdr", yes_no(true)));
        match gainmap::parse(data, &inventory) {
            Ok(map) => {
                found.hdr.push(row(
                    "inspect-gain-map-size",
                    raw(format!("{} × {}", map.map_width, map.map_height)),
                ));
                found
                    .hdr
                    .push(row("inspect-gain-map-format", raw(map.metadata.label())));
                found.hdr.push(row(
                    "inspect-gain-map-boost",
                    raw(format!("{:.2}×", map.params.max.exp2())),
                ));
                found.hdr.push(row(
                    "inspect-gain-map-bytes",
                    Value::Bytes(map.gain_map.len() as u64),
                ));
            }
            Err(error) => found
                .hdr
                .push(row("inspect-detail", raw(error.to_string()))),
        }
    }
    if signals.motion_detected() {
        found.hdr.push(row("cli-inspect-motion", yes_no(true)));
        match motion::parse(data, &inventory) {
            Ok(video) => {
                found
                    .hdr
                    .push(row("inspect-video-format", raw(video.video_mime)));
                found.hdr.push(row(
                    "inspect-video-bytes",
                    Value::Bytes(video.video.len() as u64),
                ));
            }
            Err(error) => found
                .hdr
                .push(row("inspect-detail", raw(error.to_string()))),
        }
    }
    if !inventory.trailing.is_empty() {
        found.structure.push(row(
            "inspect-trailing",
            Value::Part {
                offset: inventory.trailing.start as u64,
                bytes: inventory.trailing.len() as u64,
            },
        ));
    }
    Some(())
}

/// Extended XMP parts in offset order. After the identifier come a 32-byte
/// digest, the full length and the part's offset.
fn extended_xmp(data: &[u8], inventory: &JpegInventory) -> Option<Vec<u8>> {
    let mut parts: Vec<(u32, &[u8])> = inventory
        .segments_of(|k| k == SegmentKind::ExtendedXmp)
        .filter_map(|s| {
            let body = data.get(s.payload.clone())?.get(EXTENDED_XMP_ID.len()..)?;
            Some((super::be32(body, 36)?, body.get(40..)?))
        })
        .collect();
    parts.sort_by_key(|p| p.0);
    (!parts.is_empty()).then(|| parts.iter().flat_map(|p| p.1).copied().collect())
}
