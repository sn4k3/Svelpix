//! vivo X200 Ultra, camera album v2200. Recognize this as a complete
//! layout only. None of these markers is safe to whitelist in isolation.
use crate::jpeg::{JpegInventory, SegmentKind};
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
    let text = std::str::from_utf8(data.get(settings.payload.clone())?).ok()?;
    if !(text.starts_with("niceRunStatus: ") || text.starts_with("hdrForward: "))
        || !text.ends_with(';')
        || !text.bytes().all(|b| (32..=126).contains(&b) || b == b'\n')
        || !["ModuleId: ", "sceneMode: ", "cameraType: ", "zeissColor: "]
            .iter()
            .all(|key| {
                text.split(';')
                    .any(|field| field.trim_start().starts_with(key))
            })
    {
        return None;
    }
    // The camera writes a primary size short by APP6 plus 462–513 bytes
    // (varies per shot, not with the APP6 text); the window adds a margin.
    // The independent second offset must still match EOI exactly.
    let short = inv.eoi_end.checked_sub(primary_size)?;
    if short != 0 && !matches!(short.checked_sub(settings.range.len()), Some(448..=528)) {
        return None;
    }
    // Six consecutive APP4 chunks, each with a repeated identifier. The
    // little-endian length counts that identifier only once.
    let mut total = QTI.len();
    let chunks = rest.get(..6)?;
    for (i, chunk) in chunks.iter().enumerate() {
        let body = data.get(chunk.payload.clone())?;
        if chunk.marker != 0xe4 || body.len() != if i == 5 { 32467 } else { 65533 } {
            return None;
        }
        total += body.strip_prefix(QTI)?.len();
    }
    let start = chunks.first()?.payload.start + QTI.len();
    if u32::from_le_bytes(data.get(start..start + 4)?.try_into().ok()?) as usize != total {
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
    let private = |s: &&crate::jpeg::Segment| matches!(s.kind, UnknownApp | VendorDebug);
    if segments.iter().filter(private).count() != camera_segments {
        return None;
    }
    Some(Layout {
        camera_segments,
        credential,
    })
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
