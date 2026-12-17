//! Motion Photo 1.0 (JPEG primary image) layout check.
//!
//! Format: <https://developer.android.com/media/platform/motion-photo-format>.
//! The primary JPEG carries Camera and Container XMP; the video follows the
//! JPEG (after optional padding) and ends the file. Every location in the
//! directory is derived from the primary image length plus `Padding`, or from
//! the end of the file, so re-encoding the primary image while keeping the XMP
//! and every byte after EOI identical keeps the directory valid.
//!
//! Only strict layouts are accepted: one standard XMP segment (no extended
//! XMP), attribute-form directory items, declared sizes that match the bytes
//! after EOI exactly, and a video made of complete ISO-BMFF boxes starting
//! with `ftyp` and containing `moov`. The directory is either
//!
//! - a `Primary` `image/jpeg` item and a `MotionPhoto` `video/mp4` or
//!   `video/quicktime` item, or
//! - a `Primary` item, a `GainMap` `image/jpeg` item and the `MotionPhoto`
//!   item, in that order (Ultra HDR motion photos; the gain map itself is
//!   verified by [`crate::gainmap::parse`]).
//!
//! The deprecated MicroVideo v1 form (`GCamera:MicroVideo="1"`,
//! `MicroVideoVersion="1"`, `MicroVideoOffset` equal to every byte after EOI,
//! and no Container directory) is accepted as well: its offset counts from the
//! end of the file, so it stays valid when the primary image changes length.
//! Everything else (vendor trailers, other item orders) is rejected. XMP is
//! never parsed as XML: no entities, no external resources.

use std::ops::Range;

use thiserror::Error;

use crate::jpeg::JpegInventory;
use crate::xmp::{self, XmpError};

const CAMERA_NS: &str = "http://ns.google.com/photos/1.0/camera/";
pub(crate) const CONTAINER_NS: &str = "http://ns.google.com/photos/1.0/container/";
pub(crate) const ITEM_NS: &str = "http://ns.google.com/photos/1.0/container/item/";
/// Upper bound on top-level boxes walked in the video.
const MAX_BOXES: usize = 10_000;

/// A Motion Photo whose layout was verified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MotionPhoto {
    /// Every byte after the primary image's EOI (padding and video).
    pub trailing: Range<usize>,
    /// Padding between EOI and the video (`Item:Padding` of the primary item).
    pub padding: usize,
    /// The video bytes.
    pub video: Range<usize>,
    /// `Item:Mime` of the video item (`video/mp4` for MicroVideo).
    pub video_mime: &'static str,
    /// The gain-map item of an Ultra HDR motion photo.
    pub gain_map: Option<Range<usize>>,
    /// Legacy MicroVideo v1 layout (no Container directory).
    pub micro_video: bool,
}

/// Why a file is not a supported Motion Photo.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MotionError {
    #[error("no XMP metadata")]
    NoXmp,
    #[error("XMP split over several segments (extended XMP)")]
    SplitXmp,
    #[error("XMP is not valid UTF-8")]
    XmpEncoding,
    #[error("Camera:MotionPhoto is not 1")]
    NotMotionPhoto,
    #[error("unsupported Motion Photo directory: {0}")]
    Directory(&'static str),
    #[error("directory declares {declared} bytes after the image, the file has {actual}")]
    LengthMismatch { declared: u64, actual: u64 },
    #[error("video is not a complete MP4/QuickTime file: {0}")]
    Video(&'static str),
}

impl From<XmpError> for MotionError {
    fn from(e: XmpError) -> Self {
        match e {
            XmpError::Missing => Self::NoXmp,
            XmpError::Split => Self::SplitXmp,
            XmpError::Encoding => Self::XmpEncoding,
            XmpError::Structure(s) => Self::Directory(s),
        }
    }
}

/// Verify the Motion Photo layout of a parsed JPEG.
pub fn parse(data: &[u8], inv: &JpegInventory) -> Result<MotionPhoto, MotionError> {
    let xmp = xmp::standard_packet(data, inv)?;
    let camera = xmp::prefix(xmp, CAMERA_NS)?.ok_or(MotionError::NotMotionPhoto)?;
    if xmp::single_attr(xmp, camera, "MotionPhoto")? != Some("1") {
        return micro_video(data, inv, xmp, camera);
    }
    let items = xmp::directory(xmp, CONTAINER_NS, ITEM_NS)?;
    let (primary, gain_map, video) = match items.as_slice() {
        [primary, video] => (primary, None, video),
        [primary, map, video] => (primary, Some(map), video),
        _ => {
            return Err(MotionError::Directory(
                "expected a primary image, an optional gain map and a video item",
            ));
        }
    };
    if primary.semantic != "Primary" || primary.mime != "image/jpeg" {
        return Err(MotionError::Directory("first item is not a primary JPEG"));
    }
    if primary.length.is_some_and(|l| l != 0) {
        return Err(MotionError::Directory("primary item has a length"));
    }
    if video.semantic != "MotionPhoto" {
        return Err(MotionError::Directory(
            "second item is not the motion video",
        ));
    }
    let video_mime = match video.mime.as_str() {
        "video/mp4" => "video/mp4",
        "video/quicktime" => "video/quicktime",
        _ => return Err(MotionError::Directory("unsupported video type")),
    };
    if video.padding.is_some() {
        return Err(MotionError::Directory("padding on a secondary item"));
    }
    let length = video
        .length
        .filter(|&l| l > 0)
        .ok_or(MotionError::Directory("video item without a length"))?;
    let map_length = match gain_map {
        None => 0,
        Some(map) => {
            if map.semantic != "GainMap" || map.mime != "image/jpeg" {
                return Err(MotionError::Directory(
                    "second of three items is not a JPEG gain map",
                ));
            }
            if map.padding.is_some() {
                return Err(MotionError::Directory("padding on a secondary item"));
            }
            map.length
                .filter(|&l| l > 0)
                .ok_or(MotionError::Directory("gain-map item without a length"))?
        }
    };
    let padding = primary.padding.unwrap_or(0);

    let trailing = inv.trailing.clone();
    let actual = trailing.len() as u64;
    let declared = padding.saturating_add(map_length).saturating_add(length);
    if declared != actual {
        return Err(MotionError::LengthMismatch { declared, actual });
    }
    let too_large = |_| MotionError::Directory("item too large");
    let padding = usize::try_from(padding).map_err(|_| MotionError::Directory("padding"))?;
    let map_length = usize::try_from(map_length).map_err(too_large)?;
    let length = usize::try_from(length).map_err(too_large)?;
    let video = trailing.end - length..trailing.end;
    check_video(&data[video.clone()])?;
    let map_start = trailing.start + padding;
    Ok(MotionPhoto {
        trailing,
        padding,
        video,
        video_mime,
        gain_map: gain_map.map(|_| map_start..map_start + map_length),
        micro_video: false,
    })
}

/// The deprecated MicroVideo v1 layout: the video is the last
/// `MicroVideoOffset` bytes of the file and directly follows the image.
fn micro_video(
    data: &[u8],
    inv: &JpegInventory,
    xmp: &str,
    camera: &str,
) -> Result<MotionPhoto, MotionError> {
    if xmp::single_attr(xmp, camera, "MicroVideo")? != Some("1") {
        return Err(MotionError::NotMotionPhoto);
    }
    let Some(offset) = xmp::single_attr(xmp, camera, "MicroVideoOffset")? else {
        return Err(MotionError::NotMotionPhoto);
    };
    if xmp::single_attr(xmp, camera, "MicroVideoVersion")? != Some("1") {
        return Err(MotionError::Directory("unsupported MicroVideo version"));
    }
    // A directory alongside MicroVideo would be a second, possibly
    // conflicting description of the same bytes.
    if xmp::prefix(xmp, CONTAINER_NS)?.is_some() {
        return Err(MotionError::Directory(
            "MicroVideo combined with a Container directory",
        ));
    }
    let declared = (!offset.is_empty() && offset.bytes().all(|b| b.is_ascii_digit()))
        .then(|| offset.parse::<u64>().ok())
        .flatten()
        .filter(|&n| n > 0)
        .ok_or(MotionError::Directory("invalid MicroVideoOffset"))?;
    let trailing = inv.trailing.clone();
    let actual = trailing.len() as u64;
    if declared != actual {
        return Err(MotionError::LengthMismatch { declared, actual });
    }
    check_video(&data[trailing.clone()])?;
    Ok(MotionPhoto {
        video: trailing.clone(),
        trailing,
        padding: 0,
        video_mime: "video/mp4",
        gain_map: None,
        micro_video: true,
    })
}
/// The video is a sequence of complete top-level ISO-BMFF boxes, `ftyp`
/// first, with a `moov` box.
fn check_video(video: &[u8]) -> Result<(), MotionError> {
    let mut pos = 0usize;
    let mut boxes = 0usize;
    let mut moov = false;
    while pos < video.len() {
        boxes += 1;
        if boxes > MAX_BOXES {
            return Err(MotionError::Video("too many boxes"));
        }
        let head = video
            .get(pos..pos + 8)
            .ok_or(MotionError::Video("truncated box header"))?;
        let size32 = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
        let kind = &head[4..8];
        if !kind.iter().all(|b| (0x20..=0x7E).contains(b)) {
            return Err(MotionError::Video("invalid box type"));
        }
        if boxes == 1 && kind != b"ftyp" {
            return Err(MotionError::Video("does not start with ftyp"));
        }
        moov |= kind == b"moov";
        let size = match size32 {
            0 => video.len() - pos,
            1 => {
                let large = video
                    .get(pos + 8..pos + 16)
                    .ok_or(MotionError::Video("truncated box header"))?;
                let v =
                    u64::from_be_bytes(large.try_into().map_err(|_| MotionError::Video("box"))?);
                if v < 16 {
                    return Err(MotionError::Video("invalid box size"));
                }
                usize::try_from(v).map_err(|_| MotionError::Video("box too large"))?
            }
            s if s < 8 => return Err(MotionError::Video("invalid box size")),
            s => s as usize,
        };
        pos = pos
            .checked_add(size)
            .filter(|&end| end <= video.len())
            .ok_or(MotionError::Video("box runs past the end"))?;
    }
    if !moov {
        return Err(MotionError::Video("no moov box"));
    }
    Ok(())
}

/// Motion Photo fixtures shared by tests across the workspace.
#[doc(hidden)]
pub mod fixture {
    /// A minimal, structurally valid MP4: `ftyp`, `moov`, `mdat`.
    pub fn mp4() -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(b"\0\0\0\x18ftypmp42\0\0\0\0isommp42");
        v.extend_from_slice(b"\0\0\0\x10moov\0\0\0\x08free");
        v.extend_from_slice(b"\0\0\0\x0cmdat\x01\x02\x03\x04");
        v
    }

    /// Motion Photo XMP (attribute form) for a video of `len` bytes.
    pub fn xmp(len: usize, padding: Option<usize>) -> Vec<u8> {
        let pad = padding.map_or(String::new(), |p| format!(" Item:Padding=\"{p}\""));
        let body = format!(
            "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\
             <rdf:Description rdf:about=\"\" xmlns:GCamera=\"http://ns.google.com/photos/1.0/camera/\" \
             xmlns:Container=\"http://ns.google.com/photos/1.0/container/\" \
             xmlns:Item=\"http://ns.google.com/photos/1.0/container/item/\" \
             GCamera:MotionPhoto=\"1\" GCamera:MotionPhotoVersion=\"1\" \
             GCamera:MotionPhotoPresentationTimestampUs=\"500000\">\
             <Container:Directory><rdf:Seq>\
             <rdf:li rdf:parseType=\"Resource\"><Container:Item Item:Mime=\"image/jpeg\" Item:Semantic=\"Primary\" Item:Length=\"0\"{pad}/></rdf:li>\
             <rdf:li rdf:parseType=\"Resource\"><Container:Item Item:Mime=\"video/mp4\" Item:Semantic=\"MotionPhoto\" Item:Length=\"{len}\"/></rdf:li>\
             </rdf:Seq></Container:Directory></rdf:Description></rdf:RDF></x:xmpmeta>"
        );
        [crate::jpeg::XMP_ID, body.as_bytes()].concat()
    }
}

#[cfg(test)]
mod tests {
    use super::fixture::{mp4, xmp};
    use super::*;
    use crate::test_support::minimal_jpeg;

    fn motion_file(xmp: Vec<u8>, trailing: &[u8]) -> Vec<u8> {
        let mut d = minimal_jpeg(&[(0xE1, xmp)]);
        d.extend_from_slice(trailing);
        d
    }

    fn check(d: &[u8]) -> Result<MotionPhoto, MotionError> {
        parse(d, &JpegInventory::parse(d).expect("parse"))
    }

    #[test]
    fn accepts_the_v1_layout_with_and_without_padding() {
        let video = mp4();
        let d = motion_file(xmp(video.len(), None), &video);
        let m = check(&d).expect("motion");
        assert_eq!(&d[m.video.clone()], video.as_slice());
        assert_eq!((m.padding, m.video_mime), (0, "video/mp4"));

        let mut trailing = vec![0u8; 4];
        trailing.extend_from_slice(&video);
        let d = motion_file(xmp(video.len(), Some(4)), &trailing);
        let m = check(&d).expect("padded");
        assert_eq!(m.padding, 4);
        assert_eq!(&d[m.video], video.as_slice());
    }

    #[test]
    fn rejects_inconsistent_or_unsupported_layouts() {
        let video = mp4();
        let n = video.len();
        // Declared length differs from the bytes after EOI.
        let d = motion_file(xmp(n + 1, None), &video);
        assert!(matches!(check(&d), Err(MotionError::LengthMismatch { .. })));
        // Extra bytes after the video (vendor trailer).
        let mut extra = video.clone();
        extra.extend_from_slice(b"SEFT");
        assert!(matches!(
            check(&motion_file(xmp(n, None), &extra)),
            Err(MotionError::LengthMismatch { .. })
        ));
        // Not a complete MP4.
        let mut broken = video.clone();
        broken[3] = 0x40;
        assert!(matches!(
            check(&motion_file(xmp(n, None), &broken)),
            Err(MotionError::Video(_))
        ));
        let mut no_ftyp = video.clone();
        no_ftyp[4..8].copy_from_slice(b"free");
        assert!(matches!(
            check(&motion_file(xmp(n, None), &no_ftyp)),
            Err(MotionError::Video(_))
        ));
        // MotionPhoto="0", MicroVideo-only, extra gain-map item.
        let edit = |from: &str, to: &str| {
            let x = String::from_utf8(xmp(n, None))
                .expect("utf8")
                .replace(from, to);
            check(&motion_file(x.into_bytes(), &video))
        };
        assert_eq!(
            edit("GCamera:MotionPhoto=\"1\"", "GCamera:MotionPhoto=\"0\""),
            Err(MotionError::NotMotionPhoto)
        );
        assert_eq!(
            edit("GCamera:MotionPhoto=\"1\"", "GCamera:MicroVideo=\"1\""),
            Err(MotionError::NotMotionPhoto)
        );
        assert!(matches!(
            edit(
                "</rdf:Seq>",
                "<rdf:li><Container:Item Item:Mime=\"image/jpeg\" Item:Semantic=\"GainMap\" Item:Length=\"9\"/></rdf:li></rdf:Seq>"
            ),
            Err(MotionError::Directory(_))
        ));
        assert!(matches!(
            edit("Item:Length=\"0\"", "Item:Length=\"&#49;\""),
            Err(MotionError::Directory(_))
        ));
        // Plain JPEG without XMP.
        assert_eq!(check(&minimal_jpeg(&[])), Err(MotionError::NoXmp));
    }

    #[test]
    fn never_panics_on_truncated_or_garbled_xmp() {
        let video = mp4();
        let full = xmp(video.len(), Some(0));
        for cut in (crate::jpeg::XMP_ID.len()..full.len()).step_by(7) {
            let d = motion_file(full[..cut].to_vec(), &video);
            let _ = check(&d);
        }
        for i in (crate::jpeg::XMP_ID.len()..full.len()).step_by(11) {
            let mut x = full.clone();
            x[i] = b'"';
            let _ = check(&motion_file(x, &video));
        }
    }
    fn micro_video_xmp(offset: &str, extra: &str) -> Vec<u8> {
        let body = format!(
            "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\
             <rdf:Description rdf:about=\"\" xmlns:GCamera=\"http://ns.google.com/photos/1.0/camera/\"{extra} \
             GCamera:MicroVideo=\"1\" GCamera:MicroVideoVersion=\"1\" GCamera:MicroVideoOffset=\"{offset}\" \
             GCamera:MicroVideoPresentationTimestampUs=\"500000\"/></rdf:RDF></x:xmpmeta>"
        );
        [crate::jpeg::XMP_ID, body.as_bytes()].concat()
    }

    #[test]
    fn accepts_strict_micro_video_v1_only() {
        let video = mp4();
        let n = video.len().to_string();
        let d = motion_file(micro_video_xmp(&n, ""), &video);
        let m = check(&d).expect("micro video");
        assert!(m.micro_video);
        assert_eq!(&d[m.video], video.as_slice());
        // Offset that does not reach the end of the image.
        let wrong = (video.len() - 1).to_string();
        assert!(matches!(
            check(&motion_file(micro_video_xmp(&wrong, ""), &video)),
            Err(MotionError::LengthMismatch { .. })
        ));
        // Non-numeric, signed or empty offsets.
        for bad in ["", "-1", "+5", "1e3", "0"] {
            assert!(
                matches!(
                    check(&motion_file(micro_video_xmp(bad, ""), &video)),
                    Err(MotionError::Directory(_))
                ),
                "{bad:?}"
            );
        }
        // A Container directory next to MicroVideo is ambiguous.
        let both = micro_video_xmp(
            &n,
            " xmlns:Container=\"http://ns.google.com/photos/1.0/container/\"",
        );
        assert!(matches!(
            check(&motion_file(both, &video)),
            Err(MotionError::Directory(_))
        ));
        // Vendor bytes after the video.
        let mut extra = video.clone();
        extra.extend_from_slice(b"SEFT");
        assert!(check(&motion_file(micro_video_xmp(&n, ""), &extra)).is_err());
    }

    #[test]
    fn three_item_directory_requires_a_gain_map_in_the_middle() {
        let video = mp4();
        let n = video.len();
        let map = vec![0xAB; 9];
        let three = String::from_utf8(xmp(n, None)).expect("utf8").replace(
            "<rdf:li rdf:parseType=\"Resource\"><Container:Item Item:Mime=\"video/mp4\"",
            "<rdf:li rdf:parseType=\"Resource\"><Container:Item Item:Mime=\"image/jpeg\" Item:Semantic=\"GainMap\" Item:Length=\"9\"/></rdf:li>\
             <rdf:li rdf:parseType=\"Resource\"><Container:Item Item:Mime=\"video/mp4\"",
        );
        let trailing = [map.as_slice(), &video].concat();
        let d = motion_file(three.clone().into_bytes(), &trailing);
        let m = check(&d).expect("three items");
        assert_eq!(&d[m.gain_map.clone().expect("map")], map.as_slice());
        assert_eq!(&d[m.video], video.as_slice());
        // Wrong semantic for the middle item.
        let wrong = three.replace("Item:Semantic=\"GainMap\"", "Item:Semantic=\"Depth\"");
        assert!(matches!(
            check(&motion_file(wrong.into_bytes(), &trailing)),
            Err(MotionError::Directory(_))
        ));
        // Lengths that leave the video short.
        assert!(matches!(
            check(&motion_file(three.into_bytes(), &video)),
            Err(MotionError::LengthMismatch { .. })
        ));
    }
}
