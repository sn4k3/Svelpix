//! JPEG container handling for Svelpix.
//!
//! * [`jpeg::JpegInventory`] — bounds-checked marker-segment inventory.
//! * [`analyze`] — classification of metadata, HDR gain-map and motion signals.
//! * [`splice_codestream`] / [`verify_splice`] — reassemble an optimized
//!   codestream behind the original, byte-identical metadata prefix, followed
//!   by the original's bytes after EOI (a verified Motion Photo video).
//! * [`motion::parse`] — strict Motion Photo 1.0 layout check.
//!
//! This crate performs no pixel decoding and no I/O.

pub mod exif;
mod fpxr;
pub mod gainmap;
pub mod jpeg;
pub mod location;
pub mod motion;
pub mod optimizers;
mod qti;
pub mod quant;
pub mod vivo;
mod xmp;

use std::ops::Range;

use serde::Serialize;
use thiserror::Error;

use jpeg::{JpegInventory, SegmentKind};

/// Structural error in a JPEG container.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ContainerError {
    #[error("not a JPEG file (missing SOI marker)")]
    NotJpeg,
    #[error("truncated data at offset {offset}")]
    Truncated { offset: usize },
    #[error("invalid marker at offset {offset}")]
    InvalidMarker { offset: usize },
    #[error("invalid segment length at offset {offset}")]
    InvalidLength { offset: usize },
    #[error("invalid frame header at offset {offset}")]
    InvalidFrame { offset: usize },
    #[error("scan before frame header at offset {offset}")]
    ScanBeforeFrame { offset: usize },
    #[error("more than one frame header (hierarchical or multi-frame JPEG)")]
    MultipleFrames,
    #[error("no frame or scan data before EOI")]
    NoImageData,
    #[error("too many marker segments")]
    TooManySegments,
}

/// Result of verifying a reassembled file against its source.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SpliceError {
    #[error("source metadata segments are not all leading; layout unsupported")]
    MetadataNotLeading,
    #[error("container error: {0}")]
    Container(#[from] ContainerError),
    #[error("metadata prefix differs from the source")]
    PrefixMismatch,
    #[error("frame geometry or component layout differs from the source")]
    FrameMismatch,
    #[error("bytes after EOI differ from the source")]
    TrailingMismatch,
}

/// Signals relevant to preservation decisions.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ContainerSignals {
    pub jfif: bool,
    pub exif: bool,
    pub xmp: bool,
    pub extended_xmp_segments: usize,
    pub icc_segments: usize,
    pub icc_complete: bool,
    pub iptc: bool,
    pub comments: usize,
    pub adobe_transform: Option<u8>,
    pub mpf: bool,
    pub iso_gain_map: bool,
    pub adobe_gain_map_xmp: bool,
    pub apple_gain_map_xmp: bool,
    pub gcontainer_xmp: bool,
    pub motion_photo_xmp: bool,
    pub unknown_app_segments: usize,
    pub trailing_bytes: u64,
    pub trailing_looks_like_video: bool,
    pub orientation: Option<u16>,
    pub metadata_leading: bool,
}

impl ContainerSignals {
    /// Any indication of an HDR gain map or multi-picture auxiliary image.
    pub fn hdr_detected(&self) -> bool {
        self.iso_gain_map
            || self.adobe_gain_map_xmp
            || self.apple_gain_map_xmp
            || (self.gcontainer_xmp && !self.motion_photo_xmp)
            || self.mpf
    }

    /// Any indication of an embedded or appended motion video.
    pub fn motion_detected(&self) -> bool {
        self.motion_photo_xmp || self.trailing_looks_like_video
    }
}

/// Classify the metadata, HDR and motion signals of a parsed JPEG.
pub fn analyze(data: &[u8], inv: &JpegInventory) -> ContainerSignals {
    let mut s = ContainerSignals {
        trailing_bytes: inv.trailing.len() as u64,
        metadata_leading: inv.metadata_is_leading(),
        ..ContainerSignals::default()
    };
    let mut icc_seen = Vec::new();
    let mut icc_count = None;
    for seg in &inv.segments {
        let payload = &data[seg.payload.clone()];
        match seg.kind {
            SegmentKind::Jfif | SegmentKind::Jfxx => s.jfif = true,
            SegmentKind::Exif => {
                s.exif = true;
                if s.orientation.is_none() {
                    s.orientation = exif::orientation(&payload[6..]);
                }
            }
            SegmentKind::Xmp => {
                s.xmp = true;
                scan_xmp(&payload[jpeg::XMP_ID.len()..], &mut s);
            }
            SegmentKind::ExtendedXmp => {
                s.extended_xmp_segments += 1;
                scan_xmp(&payload[jpeg::EXTENDED_XMP_ID.len()..], &mut s);
            }
            SegmentKind::Icc { sequence, count } => {
                s.icc_segments += 1;
                icc_seen.push(sequence);
                if *icc_count.get_or_insert(count) != count {
                    icc_count = Some(0);
                }
            }
            SegmentKind::Iptc => s.iptc = true,
            SegmentKind::Comment => s.comments += 1,
            SegmentKind::Adobe { transform } => s.adobe_transform = Some(transform),
            SegmentKind::Mpf => s.mpf = true,
            SegmentKind::IsoGainMap => s.iso_gain_map = true,
            SegmentKind::UnknownApp => s.unknown_app_segments += 1,
            _ => {}
        }
    }
    if let Some(count) = icc_count {
        icc_seen.sort_unstable();
        s.icc_complete = count > 0
            && icc_seen.len() == usize::from(count)
            && icc_seen.iter().copied().eq(1..=count);
    }
    let trailing = &data[inv.trailing.clone()];
    s.trailing_looks_like_video = trailing.windows(4).take(64).any(|w| w == b"ftyp");
    s
}

fn scan_xmp(xmp: &[u8], s: &mut ContainerSignals) {
    // Plain substring search: XMP is never parsed as XML here, so no entity
    // expansion or external resolution can occur.
    let has = |needle: &[u8]| xmp.windows(needle.len()).any(|w| w == needle);
    if has(b"http://ns.adobe.com/hdr-gain-map/1.0/") || has(b"hdrgm:") {
        s.adobe_gain_map_xmp = true;
    }
    if has(b"http://ns.apple.com/HDRGainMap/1.0/") || has(b"HDRGainMap") {
        s.apple_gain_map_xmp = true;
    }
    if has(b"http://ns.google.com/photos/1.0/container/") || has(b"GContainer") {
        s.gcontainer_xmp = true;
    }
    if has(b"MotionPhoto") || has(b"MicroVideo") {
        s.motion_photo_xmp = true;
    }
}

/// Reassemble `encoded` (a complete JPEG produced by an encoder) behind the
/// byte-identical metadata prefix of `original`.
///
/// The output is `original[..metadata_prefix_end]` followed by the encoder's
/// tables, frame and scans through EOI. Because the prefix is unchanged, every
/// preserved APPn/COM segment keeps its exact bytes *and* absolute file offset,
/// so offset-bearing metadata (EXIF thumbnails, MakerNotes) stays valid.
/// The original's bytes after EOI follow unchanged. Callers only splice files
/// whose trailing bytes were accepted (none, or a verified Motion Photo video,
/// whose directory locates it from the end of the file).
pub fn splice_codestream(
    original: &[u8],
    original_inv: &JpegInventory,
    encoded: &[u8],
) -> Result<Vec<u8>, SpliceError> {
    splice_codestream_moving(original, original_inv, encoded, &[])
}

/// [`splice_codestream`] for a source whose metadata segments in `moved`
/// (whole-segment ranges of `original`) sit after the image tables: they are
/// appended, unchanged and in order, to the leading metadata. Every other
/// metadata segment must lead. Used for MPF indexes that encoders place just
/// before the scan (their offsets are then rewritten by the caller).
pub fn splice_codestream_moving(
    original: &[u8],
    original_inv: &JpegInventory,
    encoded: &[u8],
    moved: &[Range<usize>],
) -> Result<Vec<u8>, SpliceError> {
    splice_with_comment(original, original_inv, encoded, moved, "")
}

/// Append one JPEG COM after all preserved metadata, before the first table.
pub fn splice_with_comment(
    original: &[u8],
    original_inv: &JpegInventory,
    encoded: &[u8],
    moved: &[Range<usize>],
    comment: &str,
) -> Result<Vec<u8>, SpliceError> {
    check_moved(original_inv, moved)?;
    let enc_inv = JpegInventory::parse(encoded)?;
    let prefix = &original[..original_inv.metadata_prefix_end()];
    let body = &encoded[enc_inv.metadata_prefix_end()..enc_inv.eoi_end];
    let trailing = &original[original_inv.trailing.clone()];
    let moved_len: usize = moved.iter().map(Range::len).sum();
    let extra = if comment.is_empty() {
        0
    } else {
        comment.len() + 4
    };
    let mut out =
        Vec::with_capacity(prefix.len() + moved_len + body.len() + trailing.len() + extra);
    out.extend_from_slice(prefix);
    for r in moved {
        out.extend_from_slice(&original[r.clone()]);
    }
    if !comment.is_empty() {
        let len = u16::try_from(comment.len() + 2).map_err(|_| SpliceError::PrefixMismatch)?;
        out.extend_from_slice(&[0xff, 0xfe]);
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(comment.as_bytes());
    }
    out.extend_from_slice(body);
    out.extend_from_slice(trailing);
    Ok(out)
}

/// Every metadata segment leads, except exactly the `moved` ones, which lie
/// between the leading metadata and the first scan.
fn check_moved(inv: &JpegInventory, moved: &[Range<usize>]) -> Result<(), SpliceError> {
    let prefix_end = inv.metadata_prefix_end();
    let first_scan = inv
        .segments
        .iter()
        .find(|s| s.kind == SegmentKind::StartOfScan)
        .map_or(inv.eoi_end, |s| s.range.start);
    let late: Vec<&Range<usize>> = inv
        .segments
        .iter()
        .filter(|s| s.kind.is_metadata() && s.range.start >= prefix_end)
        .map(|s| &s.range)
        .collect();
    let same = late.len() == moved.len() && late.iter().zip(moved).all(|(a, b)| *a == b);
    if !same || moved.iter().any(|r| r.end > first_scan) {
        return Err(SpliceError::MetadataNotLeading);
    }
    Ok(())
}

/// Re-parse a reassembled output and verify the preservation invariants of
/// [`splice_codestream`].
pub fn verify_splice(
    original: &[u8],
    original_inv: &JpegInventory,
    output: &[u8],
) -> Result<JpegInventory, SpliceError> {
    verify_splice_moving(original, original_inv, output, &[])
}

/// [`verify_splice`] for [`splice_codestream_moving`]: the output's leading
/// metadata is the source's leading metadata followed by the `moved`
/// segments, byte for byte.
pub fn verify_splice_moving(
    original: &[u8],
    original_inv: &JpegInventory,
    output: &[u8],
    moved: &[Range<usize>],
) -> Result<JpegInventory, SpliceError> {
    verify_with_comment(original, original_inv, output, moved, "")
}

/// Verify the original prefix, moved segments and the exact additional COM.
pub fn verify_with_comment(
    original: &[u8],
    original_inv: &JpegInventory,
    output: &[u8],
    moved: &[Range<usize>],
    comment: &str,
) -> Result<JpegInventory, SpliceError> {
    check_moved(original_inv, moved)?;
    let out_inv = JpegInventory::parse(output)?;
    let lead = original_inv.metadata_prefix_end();
    if original.get(..lead) != output.get(..lead) {
        return Err(SpliceError::PrefixMismatch);
    }
    let mut offset = lead;
    for r in moved {
        let bytes = original.get(r.clone()).ok_or(SpliceError::PrefixMismatch)?;
        let end = offset
            .checked_add(bytes.len())
            .ok_or(SpliceError::PrefixMismatch)?;
        if output.get(offset..end) != Some(bytes) {
            return Err(SpliceError::PrefixMismatch);
        }
        offset = end;
    }
    if !comment.is_empty() {
        let segment = out_inv
            .segments
            .iter()
            .find(|s| s.range.start == offset)
            .ok_or(SpliceError::PrefixMismatch)?;
        if segment.kind != SegmentKind::Comment
            || output.get(segment.payload.clone()) != Some(comment.as_bytes())
        {
            return Err(SpliceError::PrefixMismatch);
        }
        offset = segment.range.end;
    }
    if out_inv.metadata_prefix_end() != offset || !out_inv.metadata_is_leading() {
        return Err(SpliceError::PrefixMismatch);
    }
    let (a, b) = (&original_inv.frame, &out_inv.frame);
    if a.width != b.width
        || a.height != b.height
        || a.precision != b.precision
        || a.components.len() != b.components.len()
    {
        return Err(SpliceError::FrameMismatch);
    }
    if output.get(out_inv.trailing.clone()) != original.get(original_inv.trailing.clone()) {
        return Err(SpliceError::TrailingMismatch);
    }
    Ok(out_inv)
}

#[cfg(test)]
pub(crate) mod test_support {
    /// Build a structurally valid (not necessarily decodable) 8x8 grayscale
    /// baseline JPEG with the given leading APPn segments.
    pub fn minimal_jpeg(apps: &[(u8, Vec<u8>)]) -> Vec<u8> {
        let mut d = vec![0xFF, 0xD8];
        for (marker, payload) in apps {
            d.extend_from_slice(&[0xFF, *marker]);
            let len = u16::try_from(payload.len() + 2).expect("small");
            d.extend_from_slice(&len.to_be_bytes());
            d.extend_from_slice(payload);
        }
        // DQT
        d.extend_from_slice(&[0xFF, 0xDB, 0x00, 0x43, 0x00]);
        d.extend_from_slice(&[1u8; 64]);
        // SOF0: 8-bit, 8x8, 1 component
        d.extend_from_slice(&[
            0xFF, 0xC0, 0x00, 0x0B, 0x08, 0x00, 0x08, 0x00, 0x08, 0x01, 0x01, 0x11, 0x00,
        ]);
        // DHT (DC table 0 with one code)
        d.extend_from_slice(&[0xFF, 0xC4, 0x00, 0x14, 0x00]);
        d.extend_from_slice(&[1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        d.push(0x00);
        // SOS
        d.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3F, 0x00]);
        // entropy data with a stuffed byte and a restart marker
        d.extend_from_slice(&[0x12, 0xFF, 0x00, 0x34, 0xFF, 0xD0, 0x56]);
        d.extend_from_slice(&[0xFF, 0xD9]);
        d
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use test_support::minimal_jpeg;

    #[test]
    fn detects_hdr_and_motion_signals() {
        let xmp = [
            jpeg::XMP_ID,
            b"<x hdrgm:Version=\"1.0\" GCamera:MotionPhoto=\"1\"/>",
        ]
        .concat();
        let mut data = minimal_jpeg(&[(0xE1, xmp)]);
        data.extend_from_slice(b"\0\0\0\x18ftypisom");
        let inv = JpegInventory::parse(&data).expect("parse");
        let s = analyze(&data, &inv);
        assert!(s.adobe_gain_map_xmp && s.hdr_detected());
        assert!(s.motion_photo_xmp && s.trailing_looks_like_video && s.motion_detected());
    }

    #[test]
    fn plain_file_has_no_signals() {
        let data = minimal_jpeg(&[(0xE0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0".to_vec())]);
        let inv = JpegInventory::parse(&data).expect("parse");
        let s = analyze(&data, &inv);
        assert!(!s.hdr_detected() && !s.motion_detected());
        assert!(s.jfif && s.metadata_leading);
    }

    #[test]
    fn icc_completeness() {
        let inconsistent = minimal_jpeg(&[
            (0xE2, b"ICC_PROFILE\0\x01\x02a".to_vec()),
            (0xE2, b"ICC_PROFILE\0\x02\x03b".to_vec()),
        ]);
        assert!(
            !analyze(
                &inconsistent,
                &JpegInventory::parse(&inconsistent).expect("jpeg")
            )
            .icc_complete
        );
        let data = minimal_jpeg(&[
            (0xE2, b"ICC_PROFILE\0\x01\x02a".to_vec()),
            (0xE2, b"ICC_PROFILE\0\x02\x02b".to_vec()),
        ]);
        let inv = JpegInventory::parse(&data).expect("parse");
        assert!(analyze(&data, &inv).icc_complete);
        let data = minimal_jpeg(&[(0xE2, b"ICC_PROFILE\0\x02\x02b".to_vec())]);
        let inv = JpegInventory::parse(&data).expect("parse");
        assert!(!analyze(&data, &inv).icc_complete);
    }

    #[test]
    fn splice_keeps_prefix_byte_exact() {
        let exif = b"Exif\0\0II*\0\x08\0\0\0\0\0".to_vec();
        let original = minimal_jpeg(&[(0xE1, exif)]);
        let orig_inv = JpegInventory::parse(&original).expect("parse");
        let encoded = minimal_jpeg(&[(0xE0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0".to_vec())]);
        let out = splice_codestream(&original, &orig_inv, &encoded).expect("splice");
        let prefix = orig_inv.metadata_prefix_end();
        assert_eq!(&out[..prefix], &original[..prefix]);
        let out_inv = verify_splice(&original, &orig_inv, &out).expect("verify");
        assert!(out_inv.segments.iter().all(|s| s.kind != SegmentKind::Jfif));
    }

    #[test]
    fn optimization_marker_preserves_existing_comments_and_detects_changes() {
        let original = minimal_jpeg(&[(0xFE, b"camera note".to_vec())]);
        let inv = JpegInventory::parse(&original).expect("parse");
        let stamp = "Optimized by Test 1.0 | profile=balanced";
        let mut out =
            splice_with_comment(&original, &inv, &minimal_jpeg(&[]), &[], stamp).expect("splice");
        let verified = verify_with_comment(&original, &inv, &out, &[], stamp).expect("verify");
        let comments: Vec<_> = verified
            .segments
            .iter()
            .filter(|s| s.kind == SegmentKind::Comment)
            .map(|s| s.payload.clone())
            .collect();
        assert_eq!(comments.len(), 2);
        assert_eq!(&out[comments[0].clone()], b"camera note");
        assert_eq!(&out[comments[1].clone()], stamp.as_bytes());
        for range in comments {
            out[range.start] ^= 1;
            assert!(verify_with_comment(&original, &inv, &out, &[], stamp).is_err());
            out[range.start] ^= 1;
        }
    }

    #[test]
    fn splice_moves_only_the_listed_late_segments() {
        // A COM segment between the tables and the scan.
        let mut original = minimal_jpeg(&[(0xE1, b"Exif\0\0II*\0\x08\0\0\0\0\0".to_vec())]);
        let inv = JpegInventory::parse(&original).expect("parse");
        let sos = inv
            .segments
            .iter()
            .find(|s| s.kind == SegmentKind::StartOfScan)
            .expect("scan")
            .range
            .start;
        original.splice(sos..sos, *b"\xFF\xFE\0\x04hi");
        let inv = JpegInventory::parse(&original).expect("parse");
        assert!(!inv.metadata_is_leading());
        let late = sos..sos + 6;
        let short = late.start..late.end - 1;
        let encoded = minimal_jpeg(&[]);
        assert_eq!(
            splice_codestream(&original, &inv, &encoded).err(),
            Some(SpliceError::MetadataNotLeading)
        );
        assert_eq!(
            splice_codestream_moving(&original, &inv, &encoded, std::slice::from_ref(&short)).err(),
            Some(SpliceError::MetadataNotLeading)
        );
        let moved = [late.clone()];
        let out = splice_codestream_moving(&original, &inv, &encoded, &moved).expect("splice");
        let out_inv = verify_splice_moving(&original, &inv, &out, &moved).expect("verify");
        assert!(out_inv.metadata_is_leading());
        let lead = inv.metadata_prefix_end();
        assert_eq!(&out[..lead], &original[..lead]);
        assert_eq!(&out[lead..lead + 6], &original[late]);
        // Verification without the move, or of a changed moved segment, fails.
        assert!(verify_splice(&original, &inv, &out).is_err());
        let mut bad = out.clone();
        bad[lead + 5] ^= 1;
        assert_eq!(
            verify_splice_moving(&original, &inv, &bad, &moved).err(),
            Some(SpliceError::PrefixMismatch)
        );
    }

    #[test]
    fn splice_keeps_motion_video_byte_exact_and_verify_checks_it() {
        let video = motion::fixture::mp4();
        let mut original = minimal_jpeg(&[(0xE1, motion::fixture::xmp(video.len(), None))]);
        original.extend_from_slice(&video);
        let orig_inv = JpegInventory::parse(&original).expect("parse");
        // A different (longer) codestream: the video moves but stays intact.
        let mut encoded = minimal_jpeg(&[]);
        let eoi = encoded.len() - 2;
        encoded.splice(eoi..eoi, [0x77, 0x78]);
        let out = splice_codestream(&original, &orig_inv, &encoded).expect("splice");
        assert!(out.ends_with(&video));
        let out_inv = verify_splice(&original, &orig_inv, &out).expect("verify");
        let m = motion::parse(&out, &out_inv).expect("still a motion photo");
        assert_eq!(&out[m.video], video.as_slice());
        // Any change after EOI is rejected.
        let mut bad = out.clone();
        *bad.last_mut().expect("byte") ^= 1;
        assert_eq!(
            verify_splice(&original, &orig_inv, &bad).err(),
            Some(SpliceError::TrailingMismatch)
        );
        bad.truncate(bad.len() - 1);
        assert_eq!(
            verify_splice(&original, &orig_inv, &bad).err(),
            Some(SpliceError::TrailingMismatch)
        );
    }
}
