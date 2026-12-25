//! vivo X200 Ultra, camera album v2200. Recognize this as a complete
//! layout only. None of these markers is safe to whitelist in isolation.
//!
//! HDR shots carry these records around a gain map and are recognized by
//! [`crate::gainmap::parse`]. [`standalone`] recognizes shots without one
//! (such as the 200 MP mode).
use crate::jpeg::{JpegInventory, Segment, SegmentKind};
use std::ops::Range;

const QTI: &[u8] = b"QTI Debug Metadata\0";
const ALBUM_END: &[u8] = b"cameralbum!\0\0\0\0\0\0\0\x1f\0\0\0\0\0\0\0\0\xff\xff\xff\xff\x1b\x2a\x39\x48\x57\x66\x75\x84\x93\xa2\xb1";

// A single complete APP11 JUMBF superbox with the C2PA manifest store UUID.
// This identifies an envelope, it does not authenticate its contents.
const MANIFEST: &[u8] = b"JP\0\x01\0\0\0\x01\0\0\x3e\x74jumb\0\0\0\x1ejumdc2pa\0\x11\0\x10\x80\0\0\xaa\0\x38\x9b\x71\x03c2pa\0";

pub(crate) struct Layout {
    pub camera_segments: usize,
    pub credential: Option<Range<usize>>,
}

pub(crate) fn recognize(
    data: &[u8],
    inv: &JpegInventory,
    map_end: usize,
    primary_size: usize,
) -> Option<Layout> {
    use SegmentKind::*;
    let segments = &inv.segments;
    let [exif, settings, xmp, iso, mpf, icc, rest @ ..] = segments.as_slice() else {
        return None;
    };
    if exif.kind != Exif
        || settings.marker != 0xe6
        || xmp.kind != Xmp
        || iso.kind != IsoGainMap
        || mpf.kind != Mpf
        || !matches!(
            icc.kind,
            Icc {
                sequence: 1,
                count: 1
            }
        )
        || !album(data.get(map_end..)?)
    {
        return None;
    }
    if !camera_settings(
        data.get(settings.payload.clone())?,
        &["niceRunStatus: ", "hdrForward: "],
    ) {
        return None;
    }
    // The camera writes a primary size short by APP6 plus 462–513 bytes
    // (varies per shot, not with the APP6 text); the window adds a margin.
    // The independent second offset must still match EOI exactly.
    let short = inv.eoi_end.checked_sub(primary_size)?;
    if short != 0 && !matches!(short.checked_sub(settings.range.len()), Some(448..=528)) {
        return None;
    }
    if !debug_chunks(data, rest.get(..6)?) {
        return None;
    }
    let credential = match rest.get(6)? {
        seg if seg.marker == 0xeb => {
            let body = data.get(seg.payload.clone())?;
            if body.len() != 15996 || !body.starts_with(MANIFEST) {
                return None;
            }
            Some(seg.range.clone())
        }
        _ => None,
    };
    // Never let an additional unknown segment hitch a ride on this exception.
    // The six QTI chunks may also be recognized on their own (VendorDebug).
    let camera_segments = 7 + usize::from(credential.is_some());
    let private = |s: &&Segment| matches!(s.kind, UnknownApp | VendorDebug);
    if segments.iter().filter(private).count() != camera_segments {
        return None;
    }
    Some(Layout {
        camera_segments,
        credential,
    })
}

/// The same camera records around a plain SDR photo: EXIF, the APP6 settings,
/// one ICC segment, the six QTI chunks and the short album after the image.
/// The chunks may all be absent (removed as camera debug data), never some.
/// The album may be absent too (other optimizers drop it), never altered.
/// Returns how many private segments the layout accounts for.
///
/// Only a comment (the optimization marker) may accompany them. A gain map,
/// XMP, an MPF index, a credential or any other record is not this layout.
pub fn standalone(data: &[u8], inv: &JpegInventory) -> Option<usize> {
    use SegmentKind::*;
    let mut metadata = inv.segments.iter().filter(|s| s.kind.is_metadata());
    let [exif, settings, icc] = [metadata.next()?, metadata.next()?, metadata.next()?];
    let rest: Vec<_> = metadata.cloned().collect();
    let count = rest.iter().take_while(|s| s.marker == 0xe4).count();
    let (chunks, others) = rest.split_at(count);
    let known = inv.metadata_is_leading()
        && exif.kind == Exif
        && settings.marker == 0xe6
        && icc.kind
            == Icc {
                sequence: 1,
                count: 1,
            }
        && others.iter().all(|s| s.kind == Comment)
        && camera_settings(
            data.get(settings.payload.clone())?,
            &["niceRunStatus: ", "hdrForward: ", "shaking: "],
        )
        && (chunks.is_empty() || debug_chunks(data, chunks))
        && (inv.trailing.is_empty() || short_album(data.get(inv.trailing.clone())?));
    known.then_some(1 + chunks.len())
}

/// The printable APP6 key/value list of the camera app. Its first field
/// (`starts`) depends on the camera mode.
fn camera_settings(body: &[u8], starts: &[&str]) -> bool {
    let Ok(text) = std::str::from_utf8(body) else {
        return false;
    };
    starts.iter().any(|start| text.starts_with(start))
        && text.ends_with(';')
        && text.bytes().all(|b| (32..=126).contains(&b) || b == b'\n')
        && ["ModuleId: ", "sceneMode: ", "cameraType: ", "zeissColor: "]
            .iter()
            .all(|key| {
                text.split(';')
                    .any(|field| field.trim_start().starts_with(key))
            })
}

/// Six consecutive APP4 chunks, each with a repeated identifier. The
/// little-endian length counts that identifier only once.
fn debug_chunks(data: &[u8], chunks: &[Segment]) -> bool {
    let mut total = QTI.len();
    for (i, chunk) in chunks.iter().enumerate() {
        let Some(body) = data
            .get(chunk.payload.clone())
            .filter(|b| chunk.marker == 0xe4 && b.len() == if i == 5 { 32467 } else { 65533 })
            .and_then(|b| b.strip_prefix(QTI))
        else {
            return false;
        };
        total += body.len();
    }
    chunks.len() == 6
        && data
            .get(chunks[0].payload.start + QTI.len()..)
            .and_then(|b| b.first_chunk::<4>())
            .is_some_and(|b| u32::from_le_bytes(*b) as usize == total)
}

fn album(tail: &[u8]) -> bool {
    short_album(tail) || stream_album(tail)
}

/// Portrait-mode records that let the gallery re-edit the blur: seven
/// `streamdata` blocks (depth and blur data, the unblurred original and a
/// second camera image) described from the end by fixed-kind `streaminfo`
/// sizes. Everything is length-prefixed from the end; no record points into
/// the primary image, so it survives a re-encode byte for byte.
const STREAM_KINDS: [[u8; 5]; 7] = [
    [0, 2, 0, 2, 5],
    [0, 2, 0, 0x64, 0x0a],
    [0, 6, 0, 1, 6],
    [0, 2, 0, 0x13, 6],
    [0, 2, 0, 0x15, 5],
    [0, 2, 0, 1, 1],
    [0, 3, 0, 2, 1],
];
const STREAM_END: &[u8] = b"\0\0\x08\x9c\0\0\0\0\x1b\x2a\x39\x48\x57\x66\x75\x84\x93\xa2\xb2";
const DATA: &[u8] = b"streamdata";
const INFO: &[u8] = b"streaminfo";

fn stream_album(tail: &[u8]) -> bool {
    let record = INFO.len() + 9;
    let mut count = b"streamcount\0\x07\0\0\0\x02".to_vec();
    count.resize(count.len() + 36, 0);
    count.extend(STREAM_END);
    let Some(info_start) = tail
        .len()
        .checked_sub(count.len() + STREAM_KINDS.len() * record)
    else {
        return false;
    };
    if !tail.ends_with(&count) {
        return false;
    }
    let mut pos = 0usize;
    for (i, kind) in STREAM_KINDS.iter().enumerate() {
        let info = &tail[info_start + i * record..][..record];
        if !info.starts_with(INFO) || info[INFO.len()..INFO.len() + 5] != *kind {
            return false;
        }
        let size = u32::from_be_bytes([info[15], info[16], info[17], info[18]]) as usize;
        let Some(body) = pos
            .checked_add(DATA.len())
            .and_then(|start| tail.get(pos..start.checked_add(size)?))
        else {
            return false;
        };
        let Some(body) = body.strip_prefix(DATA) else {
            return false;
        };
        let valid = match i {
            2 => body.len() == 72 && body.starts_with(b"DEGS\0\x02"),
            // The unblurred original and the second camera image.
            5 | 6 => body.starts_with(b"\xff\xd8\xff\xe1") && body.ends_with(b"\xff\xd9"),
            _ => !body.is_empty(),
        };
        if !valid {
            return false;
        }
        pos += DATA.len() + size;
    }
    pos == info_start
}

fn short_album(tail: &[u8]) -> bool {
    if !(511..=514).contains(&tail.len())
        || !tail.starts_with(b"streamdataDEGS\0\x02")
        || &tail[78..118] != b"DEGEstreaminfo\0\x06\0\x01\x06\0\0\0\x48streamcount\0\x01vivo"
        || !tail.ends_with(ALBUM_END)
    {
        return false;
    }
    let mut pos = 16;
    for id in [1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12] {
        if tail[pos..pos + 2] != [0xfe, id] {
            return false;
        }
        pos += if id <= 2 { 4 } else { 6 };
    }
    let end = tail.len() - ALBUM_END.len() - 4;
    let json = &tail[118..end];
    if tail[end..end + 4] != (json.len() as u32).to_be_bytes() {
        return false;
    }
    // Locked to the known, self-contained schema. No file-relative offsets.
    let Some(mode) = json
        .strip_prefix(br#"{"com.android.camera.joint.fullview.orientation":0,"com.android.camera.fisheye":-1,"com.android.camera.takenmodel":"vivo X200 Ultra","com.android.camera.watermarkVersion":null,"com.android.camera.camerafacing":"#)
        .and_then(|b| b.strip_suffix(br#","version":2200,"com.android.camera.project":"PD2454","com.android.camera.joint.fullview":false}"#))
    else {return false;};
    matches!(
        mode,
        br#""0","com.android.camera.moduleid":"photo""#
            | br#""0","com.android.camera.moduleid":"scenery""#
            | br#""1","com.android.camera.moduleid":"portrait""#
    )
}
