//! JPEG marker-segment inventory.
//!
//! The parser never allocates proportionally to attacker-controlled length
//! fields: it records byte ranges into the caller's buffer. Every offset is
//! bounds-checked; malformed input yields [`ContainerError`], never a panic.

use std::ops::Range;

use serde::Serialize;

use crate::ContainerError;

/// Upper bound on the number of marker segments accepted in one file.
pub const MAX_SEGMENTS: usize = 65_536;

const SOI: u8 = 0xD8;
const EOI: u8 = 0xD9;
const SOS: u8 = 0xDA;

/// How the frame is coded (from the SOFn marker).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameCoding {
    Baseline,
    ExtendedSequential,
    Progressive,
    Lossless,
    Hierarchical,
    ArithmeticSequential,
    ArithmeticProgressive,
    ArithmeticLossless,
}

impl FrameCoding {
    fn from_marker(marker: u8) -> Option<Self> {
        Some(match marker {
            0xC0 => Self::Baseline,
            0xC1 => Self::ExtendedSequential,
            0xC2 => Self::Progressive,
            0xC3 => Self::Lossless,
            0xC5..=0xC7 | 0xCD..=0xCF => Self::Hierarchical,
            0xC9 => Self::ArithmeticSequential,
            0xCA => Self::ArithmeticProgressive,
            0xCB => Self::ArithmeticLossless,
            _ => return None,
        })
    }

    /// Localization key for a human-readable label (catalog key, not a contract).
    pub fn l10n_key(self) -> &'static str {
        match self {
            Self::Baseline => "jpeg-coding-baseline",
            Self::ExtendedSequential => "jpeg-coding-extended-sequential",
            Self::Progressive => "jpeg-coding-progressive",
            Self::Lossless => "jpeg-coding-lossless",
            Self::Hierarchical => "jpeg-coding-hierarchical",
            Self::ArithmeticSequential => "jpeg-coding-arithmetic-sequential",
            Self::ArithmeticProgressive => "jpeg-coding-arithmetic-progressive",
            Self::ArithmeticLossless => "jpeg-coding-arithmetic-lossless",
        }
    }

    /// Huffman-coded, non-hierarchical, lossy DCT frame.
    pub fn is_huffman_dct(self) -> bool {
        matches!(
            self,
            Self::Baseline | Self::ExtendedSequential | Self::Progressive
        )
    }
}

/// One frame component and its sampling factors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct FrameComponent {
    pub id: u8,
    pub h_sampling: u8,
    pub v_sampling: u8,
    pub quant_table: u8,
}

/// Parsed SOFn header.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FrameInfo {
    pub coding: FrameCoding,
    pub precision: u8,
    pub width: u16,
    pub height: u16,
    pub components: Vec<FrameComponent>,
}

/// Classification of a marker segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum SegmentKind {
    Jfif,
    Jfxx,
    Exif,
    Xmp,
    ExtendedXmp,
    Icc {
        sequence: u8,
        count: u8,
    },
    Iptc,
    Mpf,
    /// Adobe APP14; `transform` is the colour transform flag.
    Adobe {
        transform: u8,
    },
    /// ISO 21496-1 gain-map metadata (APP2 URN identifier).
    IsoGainMap,
    /// APP2 belonging to a recognized, leading FlashPix extension.
    FlashPix,
    /// Camera settings recorded as a printable APP6 key/value list.
    CameraSettings,
    /// A complete, self-consistent group of Qualcomm camera debug APP4
    /// chunks ("QTI Debug Metadata"): an opaque record that refers to
    /// nothing else in the file.
    VendorDebug,
    /// APPn with an unrecognized identifier.
    UnknownApp,
    Comment,
    Frame,
    HuffmanTable,
    ArithmeticConditioning,
    QuantTable,
    RestartInterval,
    StartOfScan,
    NumberOfLines,
    /// Any other marker with a length field (APPn excluded).
    Other,
}

impl SegmentKind {
    /// Metadata/application segments (APPn and COM).
    pub fn is_metadata(self) -> bool {
        matches!(
            self,
            Self::Jfif
                | Self::Jfxx
                | Self::Exif
                | Self::Xmp
                | Self::ExtendedXmp
                | Self::Icc { .. }
                | Self::Iptc
                | Self::Mpf
                | Self::Adobe { .. }
                | Self::IsoGainMap
                | Self::FlashPix
                | Self::CameraSettings
                | Self::VendorDebug
                | Self::UnknownApp
                | Self::Comment
        )
    }
}

/// A marker segment located in the source buffer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Segment {
    pub marker: u8,
    pub kind: SegmentKind,
    /// Range of the whole segment (from the 0xFF marker prefix through the
    /// end of its length-delimited payload).
    pub range: Range<usize>,
    /// Range of the payload (after the 2-byte length).
    pub payload: Range<usize>,
    /// For SOS: entropy-coded data following the header.
    pub entropy: Option<Range<usize>>,
}

/// Complete marker inventory of a JPEG file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct JpegInventory {
    pub file_len: usize,
    pub segments: Vec<Segment>,
    pub frame: FrameInfo,
    /// Offset one past the EOI marker.
    pub eoi_end: usize,
    /// Bytes after EOI (appended payloads such as motion video).
    pub trailing: Range<usize>,
    pub scan_count: usize,
}

impl JpegInventory {
    /// Parse a complete JPEG file from memory.
    pub fn parse(data: &[u8]) -> Result<Self, ContainerError> {
        if data.len() < 4 || data[0] != 0xFF || data[1] != SOI {
            return Err(ContainerError::NotJpeg);
        }
        let mut segments = Vec::new();
        let mut frame: Option<FrameInfo> = None;
        let mut scan_count = 0usize;
        let mut pos = 2usize;

        loop {
            if segments.len() >= MAX_SEGMENTS {
                return Err(ContainerError::TooManySegments);
            }
            let marker_start = pos;
            if byte(data, pos)? != 0xFF {
                return Err(ContainerError::InvalidMarker { offset: pos });
            }
            // Optional fill bytes before a marker.
            while byte(data, pos)? == 0xFF {
                pos += 1;
            }
            let marker = byte(data, pos)?;
            pos += 1;
            match marker {
                EOI => {
                    if frame.is_none() || scan_count == 0 {
                        return Err(ContainerError::NoImageData);
                    }
                    let eoi_end = pos;
                    let frame = frame.ok_or(ContainerError::NoImageData)?;
                    crate::fpxr::classify(data, &mut segments);
                    crate::qti::classify(data, &mut segments);
                    return Ok(Self {
                        file_len: data.len(),
                        segments,
                        frame,
                        eoi_end,
                        trailing: eoi_end..data.len(),
                        scan_count,
                    });
                }
                0x00 | SOI | 0x01 | 0xD0..=0xD7 => {
                    return Err(ContainerError::InvalidMarker {
                        offset: marker_start,
                    });
                }
                _ => {}
            }

            let len = usize::from(u16::from_be_bytes([byte(data, pos)?, byte(data, pos + 1)?]));
            if len < 2 {
                return Err(ContainerError::InvalidLength { offset: pos });
            }
            let payload = pos + 2..pos + len;
            let end = pos
                .checked_add(len)
                .ok_or(ContainerError::Truncated { offset: pos })?;
            if end > data.len() {
                return Err(ContainerError::Truncated { offset: pos });
            }
            let body = &data[payload.clone()];
            let kind = classify(marker, body);

            let mut entropy = None;
            match kind {
                SegmentKind::Frame => {
                    if frame.is_some() {
                        return Err(ContainerError::MultipleFrames);
                    }
                    frame = Some(parse_frame(marker, body, pos)?);
                }
                SegmentKind::StartOfScan => {
                    if frame.is_none() {
                        return Err(ContainerError::ScanBeforeFrame { offset: pos });
                    }
                    scan_count += 1;
                    let scan_end = skip_entropy(data, end);
                    entropy = Some(end..scan_end);
                }
                _ => {}
            }

            segments.push(Segment {
                marker,
                kind,
                range: marker_start..end,
                payload,
                entropy: entropy.clone(),
            });
            pos = entropy.map_or(end, |e| e.end);
        }
    }

    /// Segments of a given kind, in file order.
    pub fn segments_of(
        &self,
        pred: impl Fn(SegmentKind) -> bool,
    ) -> impl Iterator<Item = &Segment> {
        self.segments.iter().filter(move |s| pred(s.kind))
    }

    /// The embedded ICC profile, reassembled from its APP2 chunks in sequence
    /// order. `None` when there is no profile or the chunks are not exactly
    /// `1..=count` (missing, duplicated or inconsistent counts).
    pub fn icc_profile(&self, data: &[u8]) -> Option<Vec<u8>> {
        // Chunk body: "ICC_PROFILE\0", sequence, count, profile bytes.
        const HEADER: usize = 14;
        let mut chunks: Vec<(u8, u8, &[u8])> = Vec::new();
        for s in self.segments_of(|k| matches!(k, SegmentKind::Icc { .. })) {
            let SegmentKind::Icc { sequence, count } = s.kind else {
                continue;
            };
            let body = data.get(s.payload.clone())?;
            chunks.push((sequence, count, body.get(HEADER..)?));
        }
        let count = chunks.first()?.1;
        if count == 0 || chunks.len() != usize::from(count) || chunks.iter().any(|c| c.1 != count) {
            return None;
        }
        chunks.sort_unstable_by_key(|c| c.0);
        if !chunks.iter().map(|c| c.0).eq(1..=count) {
            return None;
        }
        Some(chunks.iter().flat_map(|c| c.2.iter().copied()).collect())
    }

    /// Byte offset of the first segment that is not APPn/COM. All bytes
    /// before it are the "metadata prefix" (SOI plus leading metadata).
    pub fn metadata_prefix_end(&self) -> usize {
        self.segments
            .iter()
            .find(|s| !s.kind.is_metadata())
            .map_or(self.eoi_end, |s| s.range.start)
    }

    /// True if every APPn/COM segment precedes all tables, frame and scans.
    pub fn metadata_is_leading(&self) -> bool {
        let prefix_end = self.metadata_prefix_end();
        self.segments
            .iter()
            .filter(|s| s.kind.is_metadata())
            .all(|s| s.range.end <= prefix_end)
    }

    /// Only self-contained metadata before the first scan can be moved.
    /// In particular Exif MakerNotes can contain absolute file offsets.
    pub fn relocatable_metadata(
        &self,
        verified_mpf: Option<&Range<usize>>,
    ) -> Option<Vec<Range<usize>>> {
        let start = self.metadata_prefix_end();
        let mut moved = Vec::new();
        let mut in_scan = false;
        for seg in &self.segments {
            in_scan |= seg.kind == SegmentKind::StartOfScan;
            if seg.range.start < start || !seg.kind.is_metadata() {
                continue;
            }
            let movable = match seg.kind {
                SegmentKind::Comment
                | SegmentKind::Icc { .. }
                | SegmentKind::CameraSettings
                | SegmentKind::Xmp
                | SegmentKind::ExtendedXmp
                | SegmentKind::IsoGainMap => true,
                SegmentKind::Mpf => verified_mpf == Some(&seg.range),
                _ => false,
            };
            if in_scan || !movable {
                return None;
            }
            moved.push(seg.range.clone());
        }
        Some(moved)
    }
}

fn byte(data: &[u8], pos: usize) -> Result<u8, ContainerError> {
    data.get(pos)
        .copied()
        .ok_or(ContainerError::Truncated { offset: pos })
}

/// Skip entropy-coded data. Returns the offset of the next real marker (or
/// the end of the buffer if none is found, which later fails as truncated).
fn skip_entropy(data: &[u8], mut i: usize) -> usize {
    while i < data.len() {
        if data[i] != 0xFF {
            i += 1;
            continue;
        }
        match data.get(i + 1) {
            // Stuffed zero or restart marker: still entropy data.
            Some(0x00) | Some(0xD0..=0xD7) => i += 2,
            // Fill byte: the next 0xFF may start a marker.
            Some(0xFF) => i += 1,
            Some(_) => return i,
            None => return data.len(),
        }
    }
    data.len()
}

// A camera scene label (including HDR) is not an embedded auxiliary image.
// Recognize the text record, never arbitrary bytes with the same APP number.
fn camera_settings(body: &[u8]) -> bool {
    if !body.starts_with(b"ModuleId: ") || !body.iter().all(|b| (32..=126).contains(b)) {
        return false;
    }
    let Ok(text) = std::str::from_utf8(body) else {
        return false;
    };
    let Some(fields) = text.trim_end().strip_suffix(';') else {
        return false;
    };
    let mut scene = false;
    let mut camera = false;
    for field in fields.split(';') {
        let Some((key, value)) = field.trim_start().split_once(':') else {
            return false;
        };
        if key.is_empty()
            || !key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            || value.contains(':')
        {
            return false;
        }
        match key {
            "ModuleId" if value.trim().is_empty() => return false,
            "sceneMode" => scene = !value.trim().is_empty(),
            "cameraType" => camera = !value.trim().is_empty(),
            _ => {}
        }
    }
    scene && camera
}

fn classify(marker: u8, body: &[u8]) -> SegmentKind {
    match marker {
        0xE0 if body.starts_with(b"JFIF\0") => SegmentKind::Jfif,
        0xE0 if body.starts_with(b"JFXX\0") => SegmentKind::Jfxx,
        0xE1 if body.starts_with(b"Exif\0\0") => SegmentKind::Exif,
        0xE1 if body.starts_with(XMP_ID) => SegmentKind::Xmp,
        0xE1 if body.starts_with(EXTENDED_XMP_ID) => SegmentKind::ExtendedXmp,
        0xE2 if body.starts_with(b"ICC_PROFILE\0") && body.len() >= 14 => SegmentKind::Icc {
            sequence: body[12],
            count: body[13],
        },
        0xE2 if body.starts_with(b"MPF\0") => SegmentKind::Mpf,
        0xE2 if body.starts_with(ISO_GAIN_MAP_ID) => SegmentKind::IsoGainMap,
        0xE6 if camera_settings(body) => SegmentKind::CameraSettings,
        0xED if body.starts_with(b"Photoshop 3.0\0") => SegmentKind::Iptc,
        0xEE if body.starts_with(b"Adobe") && body.len() >= 12 => SegmentKind::Adobe {
            transform: body[11],
        },
        0xE0..=0xEF => SegmentKind::UnknownApp,
        0xFE => SegmentKind::Comment,
        0xC4 => SegmentKind::HuffmanTable,
        0xCC => SegmentKind::ArithmeticConditioning,
        0xDB => SegmentKind::QuantTable,
        0xDD => SegmentKind::RestartInterval,
        SOS => SegmentKind::StartOfScan,
        0xDC => SegmentKind::NumberOfLines,
        m if FrameCoding::from_marker(m).is_some() => SegmentKind::Frame,
        _ => SegmentKind::Other,
    }
}

/// Identifier before a standard XMP packet.
pub const XMP_ID: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
/// Identifier before one part of an extended XMP packet.
pub const EXTENDED_XMP_ID: &[u8] = b"http://ns.adobe.com/xmp/extension/\0";
pub(crate) const ISO_GAIN_MAP_ID: &[u8] = b"urn:iso:std:iso:ts:21496:-1\0";

fn parse_frame(marker: u8, body: &[u8], offset: usize) -> Result<FrameInfo, ContainerError> {
    let coding = FrameCoding::from_marker(marker).ok_or(ContainerError::InvalidFrame { offset })?;
    if body.len() < 6 {
        return Err(ContainerError::InvalidFrame { offset });
    }
    let precision = body[0];
    let height = u16::from_be_bytes([body[1], body[2]]);
    let width = u16::from_be_bytes([body[3], body[4]]);
    let count = usize::from(body[5]);
    if count == 0 || body.len() != 6 + count * 3 || width == 0 {
        return Err(ContainerError::InvalidFrame { offset });
    }
    let components = body[6..]
        .as_chunks::<3>()
        .0
        .iter()
        .map(|c| FrameComponent {
            id: c[0],
            h_sampling: c[1] >> 4,
            v_sampling: c[1] & 0x0F,
            quant_table: c[2],
        })
        .collect::<Vec<_>>();
    if components
        .iter()
        .any(|c| !(1..=4).contains(&c.h_sampling) || !(1..=4).contains(&c.v_sampling))
    {
        return Err(ContainerError::InvalidFrame { offset });
    }
    Ok(FrameInfo {
        coding,
        precision,
        width,
        height,
        components,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::minimal_jpeg;

    #[test]
    fn parses_minimal_baseline() {
        let data = minimal_jpeg(&[]);
        let inv = JpegInventory::parse(&data).expect("parse");
        assert_eq!(inv.frame.coding, FrameCoding::Baseline);
        assert_eq!((inv.frame.width, inv.frame.height), (8, 8));
        assert_eq!(inv.scan_count, 1);
        assert!(inv.trailing.is_empty());
        assert!(inv.metadata_is_leading());
    }

    #[test]
    fn classifies_app_segments_and_trailing() {
        let mut data = minimal_jpeg(&[
            (0xE1, b"Exif\0\0MM\0*\0\0\0\x08\0\0".to_vec()),
            (0xE2, b"MPF\0xxxx".to_vec()),
            (0xE2, b"ICC_PROFILE\0\x01\x01abc".to_vec()),
            (0xEB, b"vendor".to_vec()),
        ]);
        data.extend_from_slice(b"\0\0\0\x18ftypmp42");
        let inv = JpegInventory::parse(&data).expect("parse");
        let kinds: Vec<_> = inv.segments.iter().map(|s| s.kind).collect();
        assert!(kinds.contains(&SegmentKind::Exif));
        assert!(kinds.contains(&SegmentKind::Mpf));
        assert!(kinds.contains(&SegmentKind::Icc {
            sequence: 1,
            count: 1
        }));
        assert!(kinds.contains(&SegmentKind::UnknownApp));
        assert_eq!(inv.trailing.len(), 12);
    }

    #[test]
    fn icc_profile_reassembles_chunks_in_sequence_order() {
        let chunk = |seq: u8, count: u8, bytes: &[u8]| {
            let mut b = b"ICC_PROFILE\0".to_vec();
            b.extend_from_slice(&[seq, count]);
            b.extend_from_slice(bytes);
            (0xE2, b)
        };
        let profile = |apps: &[(u8, Vec<u8>)]| {
            let data = minimal_jpeg(apps);
            JpegInventory::parse(&data)
                .expect("parse")
                .icc_profile(&data)
        };
        // Stored out of order: reassembled by sequence number.
        assert_eq!(
            profile(&[chunk(2, 2, b"def"), chunk(1, 2, b"abc")]),
            Some(b"abcdef".to_vec())
        );
        assert_eq!(profile(&[]), None);
        // Missing, duplicated, inconsistent or zero counts are rejected.
        assert_eq!(profile(&[chunk(1, 2, b"abc")]), None);
        assert_eq!(profile(&[chunk(1, 2, b"a"), chunk(1, 2, b"b")]), None);
        assert_eq!(profile(&[chunk(1, 2, b"a"), chunk(2, 3, b"b")]), None);
        assert_eq!(profile(&[chunk(0, 0, b"a")]), None);
    }

    #[test]
    fn rejects_non_jpeg_and_truncation() {
        assert_eq!(
            JpegInventory::parse(b"PNG\0\0\0"),
            Err(ContainerError::NotJpeg)
        );
        let data = minimal_jpeg(&[]);
        for cut in 2..data.len() - 1 {
            assert!(JpegInventory::parse(&data[..cut]).is_err(), "cut at {cut}");
        }
    }

    #[test]
    fn rejects_bad_length() {
        let mut data = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x01];
        data.extend_from_slice(&[0xFF, 0xD9]);
        assert!(matches!(
            JpegInventory::parse(&data),
            Err(ContainerError::InvalidLength { .. })
        ));
    }

    proptest::proptest! {
        #[test]
        fn never_panics_on_arbitrary_input(bytes in proptest::collection::vec(proptest::num::u8::ANY, 0..512)) {
            let _ = JpegInventory::parse(&bytes);
        }

        #[test]
        fn never_panics_on_mutated_jpeg(idx in 0usize..64, val in proptest::num::u8::ANY) {
            let mut data = minimal_jpeg(&[(0xE1, b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0".to_vec())]);
            let i = idx % data.len();
            data[i] = val;
            let _ = JpegInventory::parse(&data);
        }
    }
}
