//! Ultra HDR (JPEG_R) gain-map layout check and MPF retargeting.
//!
//! Format: <https://developer.android.com/media/platform/hdr-image-format>.
//! The primary JPEG carries an MPF index with two entries; the gain-map
//! JPEG follows the primary image (after optional padding) and ends the
//! file. The gain-map parameters come in one or both of two encodings:
//!
//! * Ultra HDR v1 XMP: `hdrgm:Version="1.0"` and a GContainer directory
//!   (`Primary`, then one `GainMap` item) in the primary image, the `hdrgm`
//!   parameters in the gain-map image's XMP;
//! * ISO 21496-1: a version-only APP2 segment in the primary image and the
//!   binary parameters in the gain-map image's APP2 segment. This is what
//!   libultrahdr writes by default. The binary layout follows libultrahdr's
//!   reader (`gainmapmetadata.cpp`); readings are cross-checked against
//!   `ultrahdr_app` (docs/adr/0016).
//!
//! When both are present they must agree. Re-encoding the primary image
//! keeps every byte of the gain map. The XMP directory locates the map from
//! the primary image length, so it stays valid unchanged. Only two MPF
//! fields depend on the primary length: the primary entry's size and the
//! gain-map entry's offset. [`retarget`] rewrites exactly those two fields.
//! An MPF segment placed after the image tables (libultrahdr puts it just
//! before the scan) can be relocated with other self-contained markers
//! before the first scan. Their original order is preserved.
//!
//! Only the strict layout is accepted: at most one standard XMP segment and
//! one ISO 21496-1 segment per image (no extended XMP), attribute-form XMP
//! properties, an 8-bit gray or RGB Huffman gain map, shared or per-channel
//! ISO parameters, an SDR base rendition, sizes and MPF offsets that match the
//! bytes exactly. An understated primary size is accepted for an independently
//! located, contiguous XMP gain map or the verified vivo layout. XMP is never
//! parsed as XML.

use std::ops::Range;

use thiserror::Error;

use crate::jpeg::{ISO_GAIN_MAP_ID, JpegInventory, SegmentKind};
use crate::motion::{CONTAINER_NS, ITEM_NS};
use crate::xmp::{self, XmpError};

const HDRGM_NS: &str = "http://ns.adobe.com/hdr-gain-map/1.0/";
/// Largest accepted magnitude of a log2 boost or capacity (2^16 = 65 536×).
const MAX_LOG2: f32 = 16.0;
/// Largest accepted SDR/HDR offset.
const MAX_OFFSET: f32 = 1.0;
/// Upper bound on MPF index IFD entries.
const MAX_IFD_ENTRIES: usize = 64;
/// ISO 21496-1 flag bits (libultrahdr `gainmapmetadata.h`).
const ISO_MULTI_CHANNEL: u8 = 0x80;
const ISO_BASE_COLOR_SPACE: u8 = 0x40;
const ISO_BACKWARD: u8 = 0x04;
const ISO_COMMON_DENOMINATOR: u8 = 0x08;
/// Largest difference tolerated between the XMP and ISO readings of one
/// value (both are rounded encodings of the same float).
const AGREEMENT: f32 = 1e-3;

/// Gain-map application parameters (single channel).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GainMapParams {
    /// log2 of the minimum content boost (`GainMapMin`).
    pub min: f32,
    /// log2 of the maximum content boost (`GainMapMax`).
    pub max: f32,
    /// `Gamma` applied to the stored map values.
    pub gamma: f32,
    pub offset_sdr: f32,
    pub offset_hdr: f32,
    /// log2 display boost where the map starts to apply (`HDRCapacityMin`).
    pub capacity_min: f32,
    /// log2 display boost where the map applies fully (`HDRCapacityMax`).
    pub capacity_max: f32,
    /// The map applies in the base image's colour space (always true for
    /// XMP-only files; ISO 21496-1 may select the alternate space).
    pub base_color_space: bool,
}

/// Which encodings carried the gain-map parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetadataSource {
    Xmp,
    Iso,
    /// Both, and they agree.
    XmpAndIso,
}

impl MetadataSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::Xmp => "hdrgm XMP",
            Self::Iso => "ISO 21496-1",
            Self::XmpAndIso => "hdrgm XMP and ISO 21496-1",
        }
    }
}

/// Location of the MPF index fields that depend on the primary length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MpfIndex {
    /// Start of the MPF TIFF header (origin of MPF offsets).
    pub base: usize,
    pub little_endian: bool,
    /// Start of the 2 × 16-byte MP entry table.
    pub entries: usize,
}

/// An Ultra HDR file whose layout was verified.
#[derive(Debug, Clone, PartialEq)]
pub struct UltraHdr {
    /// Otherwise unknown APP markers accounted for by a verified camera layout.
    pub camera_segments: usize,
    /// Validated camera C2PA APP11 envelope. Re-encoding invalidates it.
    pub credential: Option<Range<usize>>,
    /// Input-only primary size mismatch. Never allow this in a retargeted output.
    pub stale_primary_size: bool,
    /// Every byte after the primary image's EOI (padding, gain map and camera trailer).
    pub trailing: Range<usize>,
    /// Padding between EOI and the gain map.
    pub padding: usize,
    /// The gain-map JPEG.
    pub gain_map: Range<usize>,
    /// Shared parameters, or the first channel for RGB maps.
    pub params: GainMapParams,
    /// For an RGB JPEG, the validated parameters for each color channel.
    pub rgb_params: Option<[GainMapParams; 3]>,
    pub metadata: MetadataSource,
    /// Gain-map pixel size.
    pub map_width: u16,
    pub map_height: u16,
    pub mpf: MpfIndex,
    /// Metadata segments of the primary image that sit after the image
    /// tables. A splice moves them, unchanged, to
    /// the end of the leading metadata. Empty when all metadata leads.
    pub relocate: Vec<Range<usize>>,
}

/// Why a file is not a supported Ultra HDR JPEG.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum GainMapError {
    #[error("no gain-map metadata (XMP or ISO 21496-1)")]
    NoXmp,
    #[error("XMP split over several segments (extended XMP)")]
    SplitXmp,
    #[error("XMP is not valid UTF-8")]
    XmpEncoding,
    #[error("not an Ultra HDR v1 file (hdrgm:Version is not 1.0)")]
    NotUltraHdr,
    #[error("unsupported gain-map directory: {0}")]
    Directory(&'static str),
    #[error("directory declares {declared} bytes after the image, the file has {actual}")]
    LengthMismatch { declared: u64, actual: u64 },
    #[error("unsupported gain-map image: {0}")]
    Image(&'static str),
    #[error("unsupported gain-map metadata: {0}")]
    Metadata(&'static str),
    #[error("unsupported MPF index: {0}")]
    Mpf(&'static str),
    /// The metadata announces a gain map but nothing follows the primary
    /// image, as after a tool that kept the metadata and dropped the map.
    #[error(
        "the gain map is missing: nothing follows the primary image (probably removed by another tool)"
    )]
    Missing,
}

impl From<XmpError> for GainMapError {
    fn from(e: XmpError) -> Self {
        match e {
            XmpError::Missing => Self::NoXmp,
            XmpError::Split => Self::SplitXmp,
            XmpError::Encoding => Self::XmpEncoding,
            XmpError::Structure(s) => Self::Directory(s),
        }
    }
}

/// Verify the Ultra HDR layout of a parsed JPEG.
pub fn parse(data: &[u8], inv: &JpegInventory) -> Result<UltraHdr, GainMapError> {
    // Primary image: hdrgm XMP with a directory, an ISO version marker, or both.
    let primary_iso = iso_body(data, inv)?;
    if let Some(body) = primary_iso {
        // Version-only: u16 minimum version (0), u16 writer version.
        if body.len() != 4 || body[..2] != [0, 0] {
            return Err(GainMapError::Metadata(
                "ISO 21496-1 segment of the primary image is not a version marker",
            ));
        }
    }
    let primary_xmp = optional_xmp(data, inv)?;
    let hdrgm_xmp = match primary_xmp {
        Some(x) => match xmp::prefix(x, HDRGM_NS)? {
            Some(p) if xmp::single_attr(x, p, "Version")? == Some("1.0") => Some(x),
            Some(_) => return Err(GainMapError::NotUltraHdr),
            None => None,
        },
        None => None,
    };
    if hdrgm_xmp.is_none() && primary_iso.is_none() {
        return Err(if primary_xmp.is_none() {
            GainMapError::NoXmp
        } else {
            GainMapError::NotUltraHdr
        });
    }
    let trailing = inv.trailing.clone();
    let (mpf, mpf_segment) = mpf_index(data, inv)?;
    if trailing.is_empty() {
        return Err(GainMapError::Missing);
    }
    let read = |at: usize| read_u32(data, at, mpf.little_endian).ok_or(GainMapError::Mpf("entry"));
    let (e0_size, e0_offset) = (read(mpf.entries + 4)?, read(mpf.entries + 8)?);
    let (e1_size, e1_offset) = (read(mpf.entries + 20)?, read(mpf.entries + 24)?);
    let vivo = trailing
        .start
        .checked_add(e1_size as usize)
        .filter(|&end| end < trailing.end && hdrgm_xmp.is_some() && primary_iso == Some(&[0; 4]))
        .and_then(|end| crate::vivo::recognize(data, inv, end, e0_size as usize));
    let primary_size = e0_size as usize;
    let stale_primary_size = primary_size != inv.eoi_end;
    if e0_offset != 0 || primary_size == 0 || primary_size > inv.eoi_end {
        return Err(GainMapError::Mpf(
            "primary entry does not describe the primary image",
        ));
    }
    // An Ultra HDR motion photo ends with the video after the gain map.
    let video_len = match hdrgm_xmp {
        Some(x) => directory_video_len(x)?,
        None => 0,
    };
    if vivo.is_some() && video_len > 0 {
        return Err(GainMapError::Directory(
            "camera album layout with a motion video",
        ));
    }
    let map_end = if vivo.is_some() {
        trailing.start + e1_size as usize
    } else {
        trailing
            .end
            .checked_sub(video_len)
            .filter(|&end| end >= trailing.start)
            .ok_or(GainMapError::LengthMismatch {
                declared: video_len as u64,
                actual: trailing.len() as u64,
            })?
    };
    let padding = match hdrgm_xmp {
        Some(x) => directory_padding(x, map_end - trailing.start)?,
        // ISO only: the MPF index alone locates the map, which must end the file.
        None => mpf
            .base
            .checked_add(e1_offset as usize)
            .and_then(|start| start.checked_sub(trailing.start))
            .filter(|p| p.checked_add(e1_size as usize) == Some(trailing.len()))
            .ok_or(GainMapError::Mpf(
                "gain-map entry does not locate the data after the image",
            ))?,
    };
    // For ordinary JPEGs with a short primary size, require independent
    // agreement from XMP and account for the entire tail as one JPEG.
    if stale_primary_size
        && vivo.is_none()
        && (hdrgm_xmp.is_none() || video_len != 0 || padding != 0)
    {
        return Err(GainMapError::Mpf(
            "primary entry does not describe the primary image",
        ));
    }
    let gain_map = trailing.start + padding..map_end;
    let expected_offset = gain_map.start.checked_sub(mpf.base);
    if expected_offset != Some(e1_offset as usize) || e1_size as usize != gain_map.len() {
        return Err(GainMapError::Mpf(
            "gain-map entry does not locate the gain map",
        ));
    }
    let relocate = inv
        .relocatable_metadata(Some(&mpf_segment))
        .unwrap_or_default();

    // The gain map is a complete, separately decodable JPEG.
    let map_bytes = &data[gain_map.clone()];
    let map_inv =
        JpegInventory::parse(map_bytes).map_err(|_| GainMapError::Image("not a valid JPEG"))?;
    if !map_inv.trailing.is_empty() {
        return Err(GainMapError::Image("data after the gain map"));
    }
    let frame = &map_inv.frame;
    let rgb = frame.components.len() == 3;
    if !rgb && frame.components.len() != 1 {
        return Err(GainMapError::Image("expected a gray or RGB gain map"));
    }
    if frame.precision != 8 || !frame.coding.is_huffman_dct() {
        return Err(GainMapError::Image("not an 8-bit Huffman JPEG"));
    }
    if frame.width == 0 || frame.height == 0 {
        return Err(GainMapError::Image("empty gain map"));
    }
    let xmp_params = match optional_xmp(map_bytes, &map_inv)? {
        Some(x) if xmp::prefix(x, HDRGM_NS)?.is_some() => Some(params(x)?),
        _ => None,
    };
    let iso = iso_body(map_bytes, &map_inv)?;
    if vivo.is_some()
        && (!rgb
            || xmp_params.is_none()
            || !iso.is_some_and(|b| b.len() == 61 && b.starts_with(&[0, 0, 0, 0, 2]))
            || map_inv
                .segments
                .iter()
                .any(|s| matches!(s.kind, SegmentKind::UnknownApp | SegmentKind::VendorDebug)))
    {
        return Err(GainMapError::Metadata("unrecognized vivo gain map"));
    }
    let iso_params = iso
        .map(|body| iso_params(body, rgb, vivo.is_some()))
        .transpose()?;
    let (channels, metadata) = match (xmp_params, iso_params) {
        (Some(x), None) => ([x; 3], MetadataSource::Xmp),
        (None, Some(i)) => (i, MetadataSource::Iso),
        (Some(x), Some(i))
            if i.iter()
                .all(|p| agree(&x, p) && (p.base_color_space || vivo.is_some())) =>
        {
            (i, MetadataSource::XmpAndIso)
        }
        (Some(_), Some(_)) => {
            return Err(GainMapError::Metadata(
                "XMP and ISO 21496-1 parameters disagree",
            ));
        }
        (None, None) => {
            return Err(GainMapError::Metadata(
                "no gain-map parameters in the gain map",
            ));
        }
    };
    Ok(UltraHdr {
        camera_segments: vivo.as_ref().map_or(0, |layout| layout.camera_segments),
        credential: vivo.and_then(|layout| layout.credential),
        stale_primary_size,
        trailing,
        padding,
        gain_map,
        params: channels[0],
        rgb_params: rgb.then_some(channels),
        metadata,
        map_width: frame.width,
        map_height: frame.height,
        mpf,
        relocate,
    })
}

/// Rewrite the two MPF fields that depend on the primary image length in
/// `out`, a file whose metadata and trailing bytes equal those of the
/// source described by `src` (with [`UltraHdr::relocate`] applied) but whose
/// primary image changed length. Callers must re-run [`parse`] on the result.
pub fn retarget(
    out: &mut [u8],
    out_inv: &JpegInventory,
    src: &UltraHdr,
) -> Result<(), GainMapError> {
    let (mpf, _) = mpf_index(out, out_inv)?;
    let same_shape = mpf.little_endian == src.mpf.little_endian
        && mpf.entries - mpf.base == src.mpf.entries - src.mpf.base;
    if !same_shape || (src.relocate.is_empty() && mpf != src.mpf) {
        return Err(GainMapError::Mpf("index changed"));
    }
    let size =
        u32::try_from(out_inv.eoi_end).map_err(|_| GainMapError::Mpf("primary image too large"))?;
    let map_start = out_inv.eoi_end + src.padding;
    let offset = map_start
        .checked_sub(mpf.base)
        .and_then(|o| u32::try_from(o).ok())
        .ok_or(GainMapError::Mpf("gain-map offset out of range"))?;
    write_u32(out, mpf.entries + 4, size, mpf.little_endian)?;
    write_u32(out, mpf.entries + 24, offset, mpf.little_endian)
}

/// Point the MPF index of `out` at its own primary image and at the gain
/// map `padding` bytes after it, for a file whose metadata segments were
/// removed or replaced (so every offset moved). Callers must re-run
/// [`parse`] on the result.
pub fn reindex(
    out: &mut [u8],
    out_inv: &JpegInventory,
    padding: usize,
) -> Result<(), GainMapError> {
    let (mpf, _) = mpf_index(out, out_inv)?;
    let size =
        u32::try_from(out_inv.eoi_end).map_err(|_| GainMapError::Mpf("primary image too large"))?;
    let offset = (out_inv.eoi_end + padding)
        .checked_sub(mpf.base)
        .and_then(|o| u32::try_from(o).ok())
        .ok_or(GainMapError::Mpf("gain-map offset out of range"))?;
    write_u32(out, mpf.entries + 4, size, mpf.little_endian)?;
    write_u32(out, mpf.entries + 24, offset, mpf.little_endian)
}

/// Whether an XMP packet describes a gain map or a container directory
/// (Ultra HDR or Motion Photo structure).
pub fn is_structural_xmp(packet: &[u8]) -> bool {
    [HDRGM_NS, CONTAINER_NS]
        .iter()
        .any(|ns| packet.windows(ns.len()).any(|w| w == ns.as_bytes()))
}

/// Byte ranges [`retarget`] may change (the two 4-byte fields).
pub fn retarget_fields(mpf: &MpfIndex) -> [Range<usize>; 2] {
    [
        mpf.entries + 4..mpf.entries + 8,
        mpf.entries + 24..mpf.entries + 28,
    ]
}

/// The standard XMP packet, or `None` when the image has none.
fn optional_xmp<'a>(data: &'a [u8], inv: &JpegInventory) -> Result<Option<&'a str>, GainMapError> {
    match xmp::standard_packet(data, inv) {
        Ok(x) => Ok(Some(x)),
        Err(XmpError::Missing) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Check the GContainer directory of the primary XMP against the bytes after
/// the image; returns the declared padding.
fn directory_padding(primary_xmp: &str, trailing: usize) -> Result<usize, GainMapError> {
    let items = xmp::directory(primary_xmp, CONTAINER_NS, ITEM_NS)?;
    let (primary, map) = match items.as_slice() {
        [primary, map] | [primary, map, _] => (primary, map),
        _ => {
            return Err(GainMapError::Directory(
                "expected a primary image, a gain-map item and an optional video",
            ));
        }
    };
    if primary.semantic != "Primary" || primary.mime != "image/jpeg" {
        return Err(GainMapError::Directory("first item is not a primary JPEG"));
    }
    if primary.length.is_some_and(|l| l != 0) {
        return Err(GainMapError::Directory("primary item has a length"));
    }
    if map.semantic != "GainMap" || map.mime != "image/jpeg" {
        return Err(GainMapError::Directory(
            "second item is not a JPEG gain map",
        ));
    }
    if map.padding.is_some_and(|p| p != 0) {
        return Err(GainMapError::Directory("padding on the gain-map item"));
    }
    let length = map
        .length
        .filter(|&l| l > 0)
        .ok_or(GainMapError::Directory("gain-map item without a length"))?;
    let padding = primary.padding.unwrap_or(0);
    let actual = trailing as u64;
    let declared = padding.saturating_add(length);
    if declared != actual {
        return Err(GainMapError::LengthMismatch { declared, actual });
    }
    usize::try_from(padding).map_err(|_| GainMapError::Directory("padding"))
}

/// Length of the motion-photo video declared as a third directory item (0
/// when there is none). The video layout itself is verified by
/// [`crate::motion::parse`]; here only its size, so the gain map is located.
fn directory_video_len(primary_xmp: &str) -> Result<usize, GainMapError> {
    let items = xmp::directory(primary_xmp, CONTAINER_NS, ITEM_NS)?;
    let [_, _, video] = items.as_slice() else {
        return Ok(0);
    };
    if video.semantic != "MotionPhoto"
        || !matches!(video.mime.as_str(), "video/mp4" | "video/quicktime")
        || video.padding.is_some()
    {
        return Err(GainMapError::Directory(
            "third item is not a motion-photo video",
        ));
    }
    video
        .length
        .filter(|&l| l > 0)
        .and_then(|l| usize::try_from(l).ok())
        .ok_or(GainMapError::Directory("video item without a length"))
}

/// Body (after the URN) of the single ISO 21496-1 segment, if any.
fn iso_body<'a>(data: &'a [u8], inv: &JpegInventory) -> Result<Option<&'a [u8]>, GainMapError> {
    let mut segs = inv
        .segments
        .iter()
        .filter(|s| s.kind == SegmentKind::IsoGainMap);
    let Some(seg) = segs.next() else {
        return Ok(None);
    };
    if segs.next().is_some() {
        return Err(GainMapError::Metadata(
            "more than one ISO 21496-1 segment in one image",
        ));
    }
    let body = data
        .get(seg.payload.clone())
        .and_then(|p| p.get(ISO_GAIN_MAP_ID.len()..))
        .ok_or(GainMapError::Metadata("truncated ISO 21496-1 segment"))?;
    Ok(Some(body))
}

/// Big-endian reader over an ISO 21496-1 body.
struct IsoReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl IsoReader<'_> {
    fn bytes<const N: usize>(&mut self) -> Result<[u8; N], GainMapError> {
        let b = self
            .data
            .get(self.pos..self.pos + N)
            .and_then(|s| <[u8; N]>::try_from(s).ok())
            .ok_or(GainMapError::Metadata("truncated ISO 21496-1 metadata"))?;
        self.pos += N;
        Ok(b)
    }
    fn u16(&mut self) -> Result<u16, GainMapError> {
        self.bytes().map(u16::from_be_bytes)
    }
    fn u32(&mut self) -> Result<u32, GainMapError> {
        self.bytes().map(u32::from_be_bytes)
    }
    fn i32(&mut self) -> Result<i32, GainMapError> {
        self.bytes().map(i32::from_be_bytes)
    }
}

/// Expand shared parameters for an RGB map or read three channel records.
fn iso_params(body: &[u8], rgb: bool, vivo: bool) -> Result<[GainMapParams; 3], GainMapError> {
    let mut r = IsoReader { data: body, pos: 0 };
    if r.u16()? != 0 {
        return Err(GainMapError::Metadata(
            "unsupported ISO 21496-1 minimum version",
        ));
    }
    let _writer_version = r.u16()?;
    let [flags] = r.bytes::<1>()?;
    let per_channel = flags & ISO_MULTI_CHANNEL != 0;
    if per_channel && !rgb {
        return Err(GainMapError::Metadata("per-channel gain-map parameters"));
    }
    if flags & ISO_BACKWARD != 0 {
        return Err(GainMapError::Metadata("HDR base rendition"));
    }
    let known = ISO_MULTI_CHANNEL | ISO_BASE_COLOR_SPACE | ISO_BACKWARD | ISO_COMMON_DENOMINATOR;
    if flags & !known != 0 && !(vivo && flags == 2) {
        return Err(GainMapError::Metadata("reserved ISO 21496-1 flags set"));
    }
    let zero = GainMapError::Metadata("zero denominator");
    let ratio = |n: f64, d: u32| -> Result<f32, GainMapError> {
        if d == 0 {
            Err(zero.clone())
        } else {
            Ok((n / f64::from(d)) as f32)
        }
    };
    // Field order: base headroom, alternate headroom, then per channel
    // min, max, gamma, base offset, alternate offset.
    let common = if flags & ISO_COMMON_DENOMINATOR != 0 {
        Some(r.u32()?)
    } else {
        None
    };
    let mut read = |signed: bool| {
        let n = if signed {
            f64::from(r.i32()?)
        } else {
            f64::from(r.u32()?)
        };
        let d = match common {
            Some(d) => d,
            None => r.u32()?,
        };
        ratio(n, d)
    };
    let capacity_min = read(false)?;
    let capacity_max = read(false)?;
    let mut channel = || {
        validate(GainMapParams {
            min: read(true)?,
            max: read(true)?,
            gamma: read(false)?,
            offset_sdr: read(true)?,
            offset_hdr: read(true)?,
            capacity_min,
            capacity_max,
            base_color_space: flags & ISO_BASE_COLOR_SPACE != 0,
        })
    };
    let first = channel()?;
    if per_channel {
        Ok([first, channel()?, channel()?])
    } else {
        Ok([first; 3])
    }
}

fn agree(x: &GainMapParams, i: &GainMapParams) -> bool {
    let close = |a: f32, b: f32| (a - b).abs() <= AGREEMENT * a.abs().max(1.0);
    close(x.min, i.min)
        && close(x.max, i.max)
        && close(x.gamma, i.gamma)
        && close(x.offset_sdr, i.offset_sdr)
        && close(x.offset_hdr, i.offset_hdr)
        && close(x.capacity_min, i.capacity_min)
        && close(x.capacity_max, i.capacity_max)
}

fn params(xmp_text: &str) -> Result<GainMapParams, GainMapError> {
    let p = xmp::prefix(xmp_text, HDRGM_NS)?
        .ok_or(GainMapError::Metadata("no hdrgm namespace in the gain map"))?;
    if xmp_text.contains(&format!("<{p}:")) {
        return Err(GainMapError::Metadata(
            "per-channel or element-form gain-map properties",
        ));
    }
    if xmp::single_attr(xmp_text, p, "Version")? != Some("1.0") {
        return Err(GainMapError::Metadata("gain-map version is not 1.0"));
    }
    match xmp::single_attr(xmp_text, p, "BaseRenditionIsHDR")? {
        None | Some("False") => {}
        Some(_) => return Err(GainMapError::Metadata("HDR base rendition")),
    }
    let real = |name: &'static str, default: Option<f32>| -> Result<f32, GainMapError> {
        match xmp::single_attr(xmp_text, p, name)? {
            None => default.ok_or(GainMapError::Metadata("required property missing")),
            Some(v) => parse_real(v).ok_or(GainMapError::Metadata("property is not a number")),
        }
    };
    validate(GainMapParams {
        min: real("GainMapMin", Some(0.0))?,
        max: real("GainMapMax", None)?,
        gamma: real("Gamma", Some(1.0))?,
        offset_sdr: real("OffsetSDR", Some(1.0 / 64.0))?,
        offset_hdr: real("OffsetHDR", Some(1.0 / 64.0))?,
        capacity_min: real("HDRCapacityMin", Some(0.0))?,
        capacity_max: real("HDRCapacityMax", None)?,
        base_color_space: true,
    })
}

fn validate(p: GainMapParams) -> Result<GainMapParams, GainMapError> {
    let log2_ok = |v: f32| v.is_finite() && v.abs() <= MAX_LOG2;
    let valid = log2_ok(p.min)
        && log2_ok(p.max)
        && p.min <= p.max
        && p.gamma > 0.0
        && p.gamma <= 64.0
        && (0.0..=MAX_OFFSET).contains(&p.offset_sdr)
        && (0.0..=MAX_OFFSET).contains(&p.offset_hdr)
        && p.capacity_min >= 0.0
        && p.capacity_max > p.capacity_min
        && p.capacity_max <= MAX_LOG2;
    if valid {
        Ok(p)
    } else {
        Err(GainMapError::Metadata("value out of range"))
    }
}

/// A plain decimal real (`-0.5`, `4.7090998`, `1e-3`); no `inf`/`nan`.
fn parse_real(v: &str) -> Option<f32> {
    let ok = !v.is_empty()
        && v.len() <= 32
        && v.bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'-' | b'+' | b'.' | b'e' | b'E'));
    let x: f32 = if ok { v.parse().ok()? } else { return None };
    x.is_finite().then_some(x)
}

/// The single MPF APP2 segment (a two-image index) and its segment range.
fn mpf_index(data: &[u8], inv: &JpegInventory) -> Result<(MpfIndex, Range<usize>), GainMapError> {
    let mut segs = inv.segments.iter().filter(|s| s.kind == SegmentKind::Mpf);
    let seg = segs.next().ok_or(GainMapError::Mpf("missing"))?;
    if segs.next().is_some() {
        return Err(GainMapError::Mpf("more than one MPF segment"));
    }
    // Body: "MPF\0", then a TIFF header; offsets are relative to it.
    let base = seg.payload.start + 4;
    let end = seg.payload.end;
    let tiff = data.get(base..end).ok_or(GainMapError::Mpf("truncated"))?;
    let little_endian = match tiff.get(..4) {
        Some(b"II\x2A\0") => true,
        Some(b"MM\0\x2A") => false,
        _ => return Err(GainMapError::Mpf("bad TIFF header")),
    };
    let u16_at = |o: usize| read_u16(tiff, o, little_endian).ok_or(GainMapError::Mpf("truncated"));
    let u32_at = |o: usize| read_u32(tiff, o, little_endian).ok_or(GainMapError::Mpf("truncated"));
    let ifd = u32_at(4)? as usize;
    let count = usize::from(u16_at(ifd)?);
    if count == 0 || count > MAX_IFD_ENTRIES {
        return Err(GainMapError::Mpf("bad entry count"));
    }
    let (mut version, mut images, mut entries) = (false, None, None);
    for i in 0..count {
        let at = ifd + 2 + i * 12;
        let (tag, kind, n) = (u16_at(at)?, u16_at(at + 2)?, u32_at(at + 4)?);
        match tag {
            0xB000 => {
                version = kind == 7 && n == 4 && tiff.get(at + 8..at + 12) == Some(b"0100");
            }
            0xB001 if kind == 4 && n == 1 => images = Some(u32_at(at + 8)?),
            0xB002 if kind == 7 => entries = Some((n, u32_at(at + 8)? as usize)),
            0xB001 | 0xB002 => return Err(GainMapError::Mpf("bad index field type")),
            _ => {}
        }
    }
    if !version {
        return Err(GainMapError::Mpf("missing or unknown MPF version"));
    }
    if images != Some(2) {
        return Err(GainMapError::Mpf("not exactly two images"));
    }
    let (n, offset) = entries.ok_or(GainMapError::Mpf("no MP entries"))?;
    if n != 32 || offset.checked_add(32).is_none_or(|e| e > tiff.len()) {
        return Err(GainMapError::Mpf("MP entries out of bounds"));
    }
    let index = MpfIndex {
        base,
        little_endian,
        entries: base + offset,
    };
    Ok((index, seg.range.clone()))
}

fn read_u16(d: &[u8], at: usize, le: bool) -> Option<u16> {
    let b: [u8; 2] = d.get(at..at.checked_add(2)?)?.try_into().ok()?;
    Some(if le {
        u16::from_le_bytes(b)
    } else {
        u16::from_be_bytes(b)
    })
}

fn read_u32(d: &[u8], at: usize, le: bool) -> Option<u32> {
    let b: [u8; 4] = d.get(at..at.checked_add(4)?)?.try_into().ok()?;
    Some(if le {
        u32::from_le_bytes(b)
    } else {
        u32::from_be_bytes(b)
    })
}

fn write_u32(d: &mut [u8], at: usize, v: u32, le: bool) -> Result<(), GainMapError> {
    let slot = d
        .get_mut(at..at + 4)
        .ok_or(GainMapError::Mpf("entry out of bounds"))?;
    slot.copy_from_slice(&if le { v.to_le_bytes() } else { v.to_be_bytes() });
    Ok(())
}

/// Build Ultra HDR files from existing JPEGs, for tests and benchmark
/// tooling. Not part of the product surface.
#[doc(hidden)]
pub mod fixture {
    use crate::jpeg::{ISO_GAIN_MAP_ID, JpegInventory, SegmentKind, XMP_ID};

    /// Default gain-map parameters as XMP attributes.
    pub const PARAMS: &str = "hdrgm:GainMapMin=\"0\" hdrgm:GainMapMax=\"2\" hdrgm:Gamma=\"1\" \
         hdrgm:OffsetSDR=\"0.015625\" hdrgm:OffsetHDR=\"0.015625\" \
         hdrgm:HDRCapacityMin=\"0\" hdrgm:HDRCapacityMax=\"2\"";

    fn app(marker: u8, body: &[u8]) -> Vec<u8> {
        let len = u16::try_from(body.len() + 2).expect("small segment");
        [&[0xFF, marker][..], &len.to_be_bytes(), body].concat()
    }

    fn packet(description_attrs: &str, inner: &str) -> Vec<u8> {
        let xml = format!(
            "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\
             <rdf:Description rdf:about=\"\" {description_attrs}>{inner}</rdf:Description></rdf:RDF></x:xmpmeta>"
        );
        [XMP_ID, xml.as_bytes()].concat()
    }

    /// Gain-map image: `map` (a grayscale JPEG) with `params` in its XMP.
    pub fn gain_map(map: &[u8], params: &str) -> Vec<u8> {
        let xmp = packet(
            &format!(
                "xmlns:hdrgm=\"http://ns.adobe.com/hdr-gain-map/1.0/\" hdrgm:Version=\"1.0\" {params}"
            ),
            "",
        );
        [&map[..2], &app(0xE1, &xmp), &map[2..]].concat()
    }

    /// ISO 21496-1 body (after the URN) equal to [`PARAMS`]: common
    /// denominator 64 when `common`, explicit fractions otherwise.
    pub fn iso_body(common: bool) -> Vec<u8> {
        let mut b = vec![0, 0, 0, 0];
        if common {
            b.push(0x08 | 0x40);
            for v in [64u32, 0, 128] {
                b.extend_from_slice(&v.to_be_bytes());
            }
            for v in [0i32, 128] {
                b.extend_from_slice(&v.to_be_bytes());
            }
            b.extend_from_slice(&64u32.to_be_bytes());
            for v in [1i32, 1] {
                b.extend_from_slice(&v.to_be_bytes());
            }
        } else {
            b.push(0x40);
            // Headrooms 0/1 and 2/1; min 0/1, max 4/2, gamma 3/3, offsets 1/64.
            for (n, d) in [(0u32, 1u32), (2, 1)] {
                b.extend_from_slice(&n.to_be_bytes());
                b.extend_from_slice(&d.to_be_bytes());
            }
            for (n, d) in [(0i32, 1u32), (4, 2)] {
                b.extend_from_slice(&n.to_be_bytes());
                b.extend_from_slice(&d.to_be_bytes());
            }
            b.extend_from_slice(&3u32.to_be_bytes());
            b.extend_from_slice(&3u32.to_be_bytes());
            for (n, d) in [(1i32, 64u32), (1, 64)] {
                b.extend_from_slice(&n.to_be_bytes());
                b.extend_from_slice(&d.to_be_bytes());
            }
        }
        b
    }

    /// `image` with an ISO 21496-1 APP2 segment carrying `body` after SOI.
    pub fn with_iso(image: &[u8], body: &[u8]) -> Vec<u8> {
        let seg = app(0xE2, &[ISO_GAIN_MAP_ID, body].concat());
        [&image[..2], &seg, &image[2..]].concat()
    }

    /// MPF APP2 segment for a two-image file.
    fn mpf_segment(size: u32, map_size: u32, map_offset: u32, little_endian: bool) -> Vec<u8> {
        let u16b = |v: u16| {
            if little_endian {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        let u32b = |v: u32| {
            if little_endian {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        let mut mpf = b"MPF\0".to_vec();
        mpf.extend_from_slice(if little_endian {
            b"II\x2A\0"
        } else {
            b"MM\0\x2A"
        });
        mpf.extend_from_slice(&u32b(8));
        mpf.extend_from_slice(&u16b(3));
        mpf.extend_from_slice(&[u16b(0xB000), u16b(7)].concat());
        mpf.extend_from_slice(&u32b(4));
        mpf.extend_from_slice(b"0100");
        mpf.extend_from_slice(&[u16b(0xB001), u16b(4)].concat());
        mpf.extend_from_slice(&u32b(1));
        mpf.extend_from_slice(&u32b(2));
        mpf.extend_from_slice(&[u16b(0xB002), u16b(7)].concat());
        mpf.extend_from_slice(&u32b(32));
        mpf.extend_from_slice(&u32b(50));
        mpf.extend_from_slice(&u32b(0));
        for (attr, size, offset) in [(0x0003_0000u32, size, 0u32), (0, map_size, map_offset)] {
            for v in [attr, size, offset, 0] {
                mpf.extend_from_slice(&u32b(v));
            }
        }
        debug_assert_eq!(mpf.len(), MPF_LEN);
        app(0xE2, &mpf)
    }
    const MPF_LEN: usize = 4 + 50 + 32;

    /// Insert an MPF index at `at` of `head` (the primary image without
    /// it), sized for `padding` bytes and `map_image`, and append both.
    fn assemble(head: &[u8], at: usize, map_image: &[u8], padding: usize, le: bool) -> Vec<u8> {
        let primary_len = head.len() + 4 + MPF_LEN;
        let base = at + 4 + 4;
        let map_offset = u32::try_from(primary_len + padding - base).expect("small");
        let size = u32::try_from(primary_len).expect("small");
        let map_size = u32::try_from(map_image.len()).expect("small");
        let mpf = mpf_segment(size, map_size, map_offset, le);
        let mut out = [&head[..at], &mpf, &head[at..]].concat();
        debug_assert_eq!(out.len(), primary_len);
        out.resize(out.len() + padding, 0);
        out.extend_from_slice(map_image);
        out
    }

    /// Ultra HDR file: `primary` (any JPEG) with the GContainer XMP and an
    /// MPF index inserted after SOI, followed by `padding` zero bytes and
    /// the gain-map image `map_image` (from [`gain_map`]).
    pub fn ultra_hdr(primary: &[u8], map_image: &[u8], padding: usize) -> Vec<u8> {
        ultra_hdr_with_directory(primary, map_image, padding, "", None)
    }

    /// Ultra HDR with an explicit zero padding attribute on the gain-map item.
    pub fn ultra_hdr_with_zero_map_padding(primary: &[u8], map_image: &[u8]) -> Vec<u8> {
        ultra_hdr_with_directory(primary, map_image, 0, " Item:Padding=\"0\"", None)
    }

    /// Ultra HDR motion photo: [`ultra_hdr`] with Motion Photo XMP, a third
    /// directory item and `video` appended after the gain map.
    pub fn ultra_hdr_motion(
        primary: &[u8],
        map_image: &[u8],
        padding: usize,
        video: &[u8],
    ) -> Vec<u8> {
        ultra_hdr_with_directory(primary, map_image, padding, "", Some(video))
    }

    fn ultra_hdr_with_directory(
        primary: &[u8],
        map_image: &[u8],
        padding: usize,
        map_padding: &str,
        video: Option<&[u8]>,
    ) -> Vec<u8> {
        let pad = if padding > 0 {
            format!(" Item:Padding=\"{padding}\"")
        } else {
            String::new()
        };
        let (camera, video_item) = match video {
            Some(v) => (
                " xmlns:GCamera=\"http://ns.google.com/photos/1.0/camera/\" \
                 GCamera:MotionPhoto=\"1\" GCamera:MotionPhotoVersion=\"1\"",
                format!(
                    "<rdf:li rdf:parseType=\"Resource\"><Container:Item Item:Semantic=\"MotionPhoto\" Item:Mime=\"video/mp4\" Item:Length=\"{}\"/></rdf:li>",
                    v.len()
                ),
            ),
            None => ("", String::new()),
        };
        let xmp = packet(
            &format!(
                "xmlns:Container=\"http://ns.google.com/photos/1.0/container/\" \
                 xmlns:Item=\"http://ns.google.com/photos/1.0/container/item/\" \
                 xmlns:hdrgm=\"http://ns.adobe.com/hdr-gain-map/1.0/\" hdrgm:Version=\"1.0\"{camera}"
            ),
            &format!(
                "<Container:Directory><rdf:Seq>\
                 <rdf:li rdf:parseType=\"Resource\"><Container:Item Item:Semantic=\"Primary\" Item:Mime=\"image/jpeg\"{pad}/></rdf:li>\
                 <rdf:li rdf:parseType=\"Resource\"><Container:Item Item:Semantic=\"GainMap\" Item:Mime=\"image/jpeg\" Item:Length=\"{}\"{map_padding}/></rdf:li>\
                 {video_item}</rdf:Seq></Container:Directory>",
                map_image.len()
            ),
        );
        let xmp_seg = app(0xE1, &xmp);
        let head = [&primary[..2], &xmp_seg, &primary[2..]].concat();
        let mut out = assemble(&head, 2 + xmp_seg.len(), map_image, padding, true);
        if let Some(v) = video {
            out.extend_from_slice(v);
        }
        out
    }

    /// The libultrahdr default layout: an ISO 21496-1 version marker (no
    /// XMP) in the primary image, a big-endian MPF index just before the
    /// scan (after the image tables) when `late_mpf`, else after the marker,
    /// and `map_image` (from [`with_iso`]) directly after the primary image.
    pub fn ultra_hdr_iso(primary: &[u8], map_image: &[u8], late_mpf: bool) -> Vec<u8> {
        let marker = app(0xE2, &[ISO_GAIN_MAP_ID, &[0, 0, 0, 0]].concat());
        let head = [&primary[..2], &marker, &primary[2..]].concat();
        let at = if late_mpf {
            let inv = JpegInventory::parse(&head).expect("valid primary");
            inv.segments
                .iter()
                .find(|s| s.kind == SegmentKind::StartOfScan)
                .expect("scan")
                .range
                .start
        } else {
            2 + marker.len()
        };
        assemble(&head, at, map_image, 0, false)
    }
}

#[cfg(test)]
mod tests {
    use super::fixture::{PARAMS, gain_map, iso_body, ultra_hdr, ultra_hdr_iso, with_iso};
    use super::*;
    use crate::test_support::minimal_jpeg;

    fn check(d: &[u8]) -> Result<UltraHdr, GainMapError> {
        parse(d, &JpegInventory::parse(d).expect("parse"))
    }

    fn file(params: &str, padding: usize) -> Vec<u8> {
        ultra_hdr(
            &minimal_jpeg(&[]),
            &gain_map(&minimal_jpeg(&[]), params),
            padding,
        )
    }

    const EXPECTED: GainMapParams = GainMapParams {
        min: 0.0,
        max: 2.0,
        gamma: 1.0,
        offset_sdr: 0.015_625,
        offset_hdr: 0.015_625,
        capacity_min: 0.0,
        capacity_max: 2.0,
        base_color_space: true,
    };

    #[test]
    fn accepts_the_v1_layout_and_reads_the_parameters() {
        for padding in [0, 6] {
            let d = file(PARAMS, padding);
            let u = check(&d).expect("ultra hdr");
            assert_eq!(u.padding, padding);
            assert_eq!(u.gain_map.end, d.len());
            assert_eq!((u.map_width, u.map_height), (8, 8));
            assert_eq!(u.params, EXPECTED);
            assert_eq!(u.metadata, MetadataSource::Xmp);
            assert!(u.relocate.is_empty());
        }
        // Defaults for the optional properties.
        let u = check(&file(
            "hdrgm:GainMapMax=\"3\" hdrgm:HDRCapacityMax=\"3\"",
            0,
        ))
        .expect("ok");
        assert_eq!((u.params.min, u.params.gamma), (0.0, 1.0));
        assert_eq!(u.params.offset_sdr, 1.0 / 64.0);
    }

    #[test]
    fn reads_iso_21496_1_metadata_in_the_libultrahdr_layout() {
        for common in [true, false] {
            for late in [false, true] {
                let map = with_iso(&minimal_jpeg(&[]), &iso_body(common));
                let d = ultra_hdr_iso(&minimal_jpeg(&[]), &map, late);
                let inv = JpegInventory::parse(&d).expect("parse");
                assert_eq!(inv.metadata_is_leading(), !late);
                let u = parse(&d, &inv).expect("iso ultra hdr");
                assert_eq!(u.params, EXPECTED, "common={common}");
                assert_eq!(u.metadata, MetadataSource::Iso);
                assert_eq!(u.padding, 0);
                assert_eq!(u.relocate.len(), usize::from(late));
                assert!(!u.mpf.little_endian);
            }
        }
        // XMP and ISO together must agree.
        let both = with_iso(&gain_map(&minimal_jpeg(&[]), PARAMS), &iso_body(true));
        let u = check(&ultra_hdr(&minimal_jpeg(&[]), &both, 0)).expect("both");
        assert_eq!(u.metadata, MetadataSource::XmpAndIso);
        let other = PARAMS.replace("GainMapMax=\"2\"", "GainMapMax=\"3\"");
        let clash = with_iso(&gain_map(&minimal_jpeg(&[]), &other), &iso_body(true));
        assert!(matches!(
            check(&ultra_hdr(&minimal_jpeg(&[]), &clash, 0)),
            Err(GainMapError::Metadata(_))
        ));
    }

    #[test]
    fn rejects_unsupported_iso_metadata() {
        let iso_file = |body: &[u8]| {
            let map = with_iso(&minimal_jpeg(&[]), body);
            check(&ultra_hdr_iso(&minimal_jpeg(&[]), &map, true))
        };
        let flags = |f: u8| {
            let mut b = iso_body(true);
            b[4] = f;
            iso_file(&b)
        };
        // Per-channel metadata on a gray map, backward direction, reserved bits.
        for f in [0x08 | 0x80, 0x08 | 0x04, 0x08 | 0x01] {
            assert!(matches!(flags(f), Err(GainMapError::Metadata(_))), "{f:#x}");
        }
        // Unknown minimum version, zero denominator, truncation, max < min.
        let mut v = iso_body(true);
        v[1] = 1;
        assert!(iso_file(&v).is_err());
        let mut z = iso_body(true);
        z[5..9].copy_from_slice(&0u32.to_be_bytes());
        assert!(iso_file(&z).is_err());
        let full = iso_body(false);
        assert!(iso_file(&full[..full.len() - 1]).is_err());
        let mut inverted = iso_body(true);
        inverted[17..21].copy_from_slice(&200i32.to_be_bytes());
        assert!(iso_file(&inverted).is_err());
        // Trailing fields of a later writer version are tolerated.
        let mut longer = iso_body(true);
        longer.extend_from_slice(&[0; 8]);
        assert_eq!(iso_file(&longer).expect("extension").params, EXPECTED);
        // A second ISO segment (full metadata) in the primary image.
        let map = with_iso(&minimal_jpeg(&[]), &iso_body(true));
        let d = ultra_hdr_iso(&with_iso(&minimal_jpeg(&[]), &iso_body(true)), &map, false);
        assert!(matches!(check(&d), Err(GainMapError::Metadata(_))));
        // A gain map without parameters in any encoding.
        let d = ultra_hdr_iso(&minimal_jpeg(&[]), &minimal_jpeg(&[]), false);
        assert!(matches!(check(&d), Err(GainMapError::Metadata(_))));
        // A self-contained comment can move alongside the MPF index.
        let map = with_iso(&minimal_jpeg(&[]), &iso_body(true));
        let mut d = ultra_hdr_iso(&minimal_jpeg(&[]), &map, true);
        let inv = JpegInventory::parse(&d).expect("parse");
        let sos = inv
            .segments
            .iter()
            .find(|s| s.kind == SegmentKind::StartOfScan)
            .expect("scan")
            .range
            .start;
        d.splice(sos..sos, [0xFF, 0xFE, 0, 3, b'x']);
        // The insertion shifts the map, so retarget-free parsing fails on the
        // MPF; the relocation rule is exercised directly instead.
        let inv = JpegInventory::parse(&d).expect("parse");
        let (_, seg) = mpf_index(&d, &inv).expect("mpf");
        let moved = inv
            .relocatable_metadata(Some(&seg))
            .expect("pre-scan metadata");
        assert_eq!(moved, vec![seg, sos..sos + 5]);
    }

    #[test]
    fn retarget_follows_a_longer_primary_image() {
        let src = file(PARAMS, 4);
        let src_inv = JpegInventory::parse(&src).expect("parse");
        let u = check(&src).expect("ultra hdr");
        // Insert two entropy bytes before the primary EOI: everything after
        // moves by two, so the MPF gain-map offset and primary size are stale.
        let eoi = src_inv.eoi_end - 2;
        let mut out = src.clone();
        out.splice(eoi..eoi, [0x77, 0x78]);
        let out_inv = JpegInventory::parse(&out).expect("parse");
        assert!(matches!(check(&out), Err(GainMapError::Mpf(_))));
        retarget(&mut out, &out_inv, &u).expect("retarget");
        let v = check(&out).expect("valid after retarget");
        assert_eq!(&out[v.gain_map.clone()], &src[u.gain_map.clone()]);
        assert_eq!(v.params, u.params);
        // Only the two fields differ in the metadata prefix.
        let changed: Vec<usize> = (0..eoi).filter(|&i| out[i] != src[i]).collect();
        let fields = retarget_fields(&u.mpf);
        assert!(!changed.is_empty());
        assert!(changed.iter().all(|i| fields.iter().any(|f| f.contains(i))));
    }

    #[test]
    fn rejects_unsupported_or_inconsistent_files() {
        let good = file(PARAMS, 0);
        let edit = |from: &str, to: &str| {
            let text = String::from_utf8_lossy(&good).into_owned();
            assert!(text.contains(from), "{from}");
            // Same length keeps every offset valid; the edit is the only change.
            assert_eq!(from.len(), to.len());
            let pos = good
                .windows(from.len())
                .position(|w| w == from.as_bytes())
                .expect("present");
            let mut d = good.clone();
            d[pos..pos + to.len()].copy_from_slice(to.as_bytes());
            check(&d)
        };
        assert_eq!(
            edit("Version=\"1.0\"", "Version=\"2.0\""),
            Err(GainMapError::NotUltraHdr)
        );
        assert!(matches!(
            edit("Semantic=\"GainMap\"", "Semantic=\"Depthxx\""),
            Err(GainMapError::Directory(_))
        ));
        assert!(matches!(
            edit("GainMapMax=\"2\"", "GainMapMax=\"x\""),
            Err(GainMapError::Metadata(_))
        ));
        assert!(matches!(
            edit("GainMapMin=\"0\"", "GainMapMin=\"3\""),
            Err(GainMapError::Metadata(_))
        ));
        assert!(matches!(
            edit("HDRCapacityMax=\"2\"", "HDRCapacityMax=\"0\""),
            Err(GainMapError::Metadata(_))
        ));
        assert!(matches!(edit("0100", "0200"), Err(GainMapError::Mpf(_))));
        // Base rendition HDR, per-channel arrays.
        let hdr_base = format!("{PARAMS} hdrgm:BaseRenditionIsHDR=\"True\"");
        assert!(matches!(
            check(&file(&hdr_base, 0)),
            Err(GainMapError::Metadata(_))
        ));
        let d = ultra_hdr(
            &minimal_jpeg(&[]),
            &gain_map(
                &minimal_jpeg(&[]),
                "hdrgm:HDRCapacityMax=\"2\"><hdrgm:GainMapMax><rdf:Seq/></hdrgm:GainMapMax",
            ),
            0,
        );
        assert!(check(&d).is_err());
        // Metadata kept but the gain map cut off after the primary image.
        let primary_end = JpegInventory::parse(&good).expect("parse").eoi_end;
        assert_eq!(check(&good[..primary_end]), Err(GainMapError::Missing));
        // Declared length differs from the bytes after EOI.
        let mut extra = good.clone();
        extra.push(0);
        assert!(matches!(
            check(&extra),
            Err(GainMapError::LengthMismatch { .. })
        ));
        // Motion photo or plain files are not Ultra HDR.
        assert_eq!(check(&minimal_jpeg(&[])), Err(GainMapError::NoXmp));
        let video = crate::motion::fixture::mp4();
        let mut m = minimal_jpeg(&[(0xE1, crate::motion::fixture::xmp(video.len(), None))]);
        m.extend_from_slice(&video);
        assert_eq!(check(&m), Err(GainMapError::NotUltraHdr));
    }

    #[test]
    fn short_primary_size_requires_a_complete_contiguous_xmp_gain_map() {
        let primary = minimal_jpeg(&[]);
        let map = gain_map(&minimal_jpeg(&[]), PARAMS);
        let iso_map = with_iso(&minimal_jpeg(&[]), &iso_body(false));
        let mut map_with_tail = map.clone();
        map_with_tail.push(0);

        for (mut data, expected) in [
            (
                ultra_hdr_iso(&primary, &iso_map, false),
                GainMapError::Mpf("primary entry does not describe the primary image"),
            ),
            (
                ultra_hdr(&primary, &map, 1),
                GainMapError::Mpf("primary entry does not describe the primary image"),
            ),
            (
                fixture::ultra_hdr_motion(&primary, &map, 0, &crate::motion::fixture::mp4()),
                GainMapError::Mpf("primary entry does not describe the primary image"),
            ),
            (
                ultra_hdr(&primary, &map_with_tail, 0),
                GainMapError::Image("data after the gain map"),
            ),
        ] {
            let inv = JpegInventory::parse(&data).expect("primary JPEG");
            let (mpf, _) = mpf_index(&data, &inv).expect("MPF index");
            let short = u32::try_from(inv.eoi_end - 1).expect("small fixture");
            write_u32(&mut data, mpf.entries + 4, short, mpf.little_endian).expect("entry");
            assert_eq!(parse(&data, &inv), Err(expected));
        }
    }

    #[test]
    fn never_panics_on_corrupted_files() {
        let map = with_iso(&minimal_jpeg(&[]), &iso_body(false));
        for good in [
            file(PARAMS, 3),
            ultra_hdr_iso(&minimal_jpeg(&[]), &map, true),
        ] {
            for i in (0..good.len()).step_by(3) {
                for v in [0x00, 0xFF, 0x7F] {
                    let mut d = good.clone();
                    d[i] = v;
                    if let Ok(inv) = JpegInventory::parse(&d) {
                        let _ = parse(&d, &inv);
                    }
                }
            }
            for cut in (0..good.len()).step_by(5) {
                if let Ok(inv) = JpegInventory::parse(&good[..cut]) {
                    let _ = parse(&good[..cut], &inv);
                }
            }
        }
    }
    #[test]
    fn ultra_hdr_motion_photo_locates_the_gain_map_before_the_video() {
        let video = crate::motion::fixture::mp4();
        let map = gain_map(&minimal_jpeg(&[]), PARAMS);
        for padding in [0, 6] {
            let d = super::fixture::ultra_hdr_motion(&minimal_jpeg(&[]), &map, padding, &video);
            let u = check(&d).expect("ultra hdr motion photo");
            assert_eq!(&d[u.gain_map.clone()], map.as_slice());
            assert_eq!(u.trailing.end, d.len());
            let inv = JpegInventory::parse(&d).expect("parse");
            let m = crate::motion::parse(&d, &inv).expect("motion");
            assert_eq!(m.gain_map, Some(u.gain_map.clone()));
            assert_eq!(&d[m.video], video.as_slice());
        }
        // A video item whose length does not match the appended bytes.
        let mut short = super::fixture::ultra_hdr_motion(&minimal_jpeg(&[]), &map, 0, &video);
        short.pop();
        assert!(check(&short).is_err());
        // A third item that is not a video.
        let mut d = super::fixture::ultra_hdr_motion(&minimal_jpeg(&[]), &map, 0, &video);
        let at = d
            .windows(9)
            .position(|w| w == b"video/mp4")
            .expect("video item");
        d[at..at + 9].copy_from_slice(b"image/png");
        assert!(check(&d).is_err());
    }
}
