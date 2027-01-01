//! Read-only source inspection and the per-file capability decision.

use serde::Serialize;
use svelpix_codecs::lossless::{icns, ico, pnm, qoi, svg, tga};
use svelpix_container::jpeg::{FrameCoding, JpegInventory};
use svelpix_container::quant::{QualityEstimate, estimate_quality};
use svelpix_container::{ContainerSignals, analyze, gainmap, motion};

use crate::formats;
use crate::policy::{OptimizationPolicy, ResourceLimits};
use crate::reason::ReasonCode;

/// Container format used in inspection and output results.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageFormat {
    Jpeg,
    Png,
    Webp,
    Avif,
    Heif,
    Jxl,
    Tiff,
    Gif,
    /// Conversion source and target.
    Bmp,
    /// SVG and SVGZ.
    Svg,
    Ico,
    Icns,
    /// Conversion source only, like the two below.
    Tga,
    Qoi,
    Pnm,
    Unknown,
}

impl ImageFormat {
    pub const OPTIONAL: [Self; 14] = [
        Self::Png,
        Self::Webp,
        Self::Avif,
        Self::Heif,
        Self::Jxl,
        Self::Tiff,
        Self::Gif,
        Self::Bmp,
        Self::Svg,
        Self::Ico,
        Self::Icns,
        Self::Tga,
        Self::Qoi,
        Self::Pnm,
    ];

    /// Recognized formats that the processing policy can disable.
    pub const SWITCHABLE: [Self; 15] = [
        Self::Jpeg,
        Self::Png,
        Self::Webp,
        Self::Avif,
        Self::Heif,
        Self::Jxl,
        Self::Tiff,
        Self::Gif,
        Self::Bmp,
        Self::Svg,
        Self::Ico,
        Self::Icns,
        Self::Tga,
        Self::Qoi,
        Self::Pnm,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Jpeg => "jpeg",
            Self::Png => "png",
            Self::Webp => "webp",
            Self::Avif => "avif",
            Self::Heif => "heif",
            Self::Jxl => "jxl",
            Self::Tiff => "tiff",
            Self::Gif => "gif",
            Self::Bmp => "bmp",
            Self::Svg => "svg",
            Self::Ico => "ico",
            Self::Icns => "icns",
            Self::Tga => "tga",
            Self::Qoi => "qoi",
            Self::Pnm => "pnm",
            Self::Unknown => "unknown",
        }
    }

    pub fn supports_optimization(self) -> bool {
        match self {
            Self::Heif => svelpix_codecs::lossless::heif::availability().is_ok(),
            Self::Svg => formats::svg::SUPPORTS_OPTIMIZATION,
            Self::Ico => formats::ico::SUPPORTS_OPTIMIZATION,
            Self::Icns => formats::icns::SUPPORTS_OPTIMIZATION,
            _ => matches!(
                self,
                Self::Jpeg
                    | Self::Png
                    | Self::Gif
                    | Self::Webp
                    | Self::Tiff
                    | Self::Avif
                    | Self::Jxl
            ),
        }
    }

    /// Whether files of this format are read at all.
    pub fn supports_inspection(self) -> bool {
        self.supports_optimization()
            || match self {
                Self::Heif | Self::Bmp => true,
                Self::Tga | Self::Qoi | Self::Pnm => formats::simple::SUPPORTS_INSPECTION,
                _ => false,
            }
    }

    /// Formats that can be converted but never optimized: their inspection
    /// keeps `UNSUPPORTED_FORMAT` and still gives the dimensions.
    pub(crate) fn is_conversion_only(self) -> bool {
        matches!(self, Self::Bmp | Self::Tga | Self::Qoi | Self::Pnm)
    }

    /// Conventional format name (identical in every language).
    pub fn name(self) -> &'static str {
        match self {
            Self::Jpeg => "JPEG",
            Self::Png => "PNG",
            Self::Webp => "WebP",
            Self::Avif => "AVIF",
            Self::Heif => "HEIF",
            Self::Jxl => "JPEG XL",
            Self::Tiff => "TIFF",
            Self::Gif => "GIF",
            Self::Bmp => "BMP",
            Self::Svg => "SVG",
            Self::Ico => "ICO",
            Self::Icns => "ICNS",
            Self::Tga => "TGA",
            Self::Qoi => "QOI",
            Self::Pnm => "PNM",
            Self::Unknown => "?",
        }
    }
}

/// Detect the format from file signatures (never from the extension).
pub fn sniff_format(data: &[u8]) -> ImageFormat {
    let at = |o: usize, sig: &[u8]| data.get(o..o + sig.len()) == Some(sig);
    if at(0, &[0xFF, 0xD8, 0xFF]) {
        ImageFormat::Jpeg
    } else if at(0, b"\x89PNG\r\n\x1a\n") {
        ImageFormat::Png
    } else if at(0, b"RIFF") && at(8, b"WEBP") {
        ImageFormat::Webp
    } else if at(4, b"ftypavif") || at(4, b"ftypavis") || has_avif_brand(data) {
        ImageFormat::Avif
    } else if at(4, b"ftypheic")
        || at(4, b"ftypheix")
        || at(4, b"ftypmif1")
        || at(4, b"ftyphevc")
        || at(4, b"ftypmsf1")
        || at(4, b"ftyphevx")
    {
        ImageFormat::Heif
    } else if at(0, &[0xFF, 0x0A]) || at(0, b"\0\0\0\x0cJXL \r\n\x87\n") {
        ImageFormat::Jxl
    } else if at(0, b"II*\0") || at(0, b"MM\0*") || at(0, b"II+\0") || at(0, b"MM\0+") {
        ImageFormat::Tiff
    } else if at(0, b"BM") {
        ImageFormat::Bmp
    } else if at(0, b"GIF87a") || at(0, b"GIF89a") {
        ImageFormat::Gif
    } else if qoi::sniff(data) {
        ImageFormat::Qoi
    } else if pnm::sniff(data) {
        ImageFormat::Pnm
    } else if ico::sniff(data) {
        ImageFormat::Ico
    } else if icns::sniff(data) {
        ImageFormat::Icns
    } else if svg::sniff(data) {
        ImageFormat::Svg
    } else if tga::sniff(data) {
        // Last: it has no magic number.
        ImageFormat::Tga
    } else {
        ImageFormat::Unknown
    }
}

// ISO BMFF may advertise AVIF as a compatible brand after a generic major brand.
fn has_avif_brand(data: &[u8]) -> bool {
    let Some(header) = data.first_chunk::<8>() else {
        return false;
    };
    if &header[4..] != b"ftyp" {
        return false;
    }
    let Ok(size) = header[..4].try_into().map(u32::from_be_bytes) else {
        return false;
    };
    let body = if size == 1 {
        data.get(8..16)
            .and_then(|bytes| bytes.try_into().ok())
            .map(u64::from_be_bytes)
            .and_then(|size| usize::try_from(size).ok())
            .and_then(|size| data.get(16..size))
    } else {
        let size = if size == 0 { data.len() } else { size as usize };
        data.get(8..size)
    };
    body.is_some_and(|body| {
        let brands = body[..body.len().min(4096)].as_chunks::<4>().0;
        brands
            .iter()
            .enumerate()
            .any(|(i, brand)| i != 1 && matches!(brand, b"avif" | b"avis"))
    })
}

/// Immutable description of a JPEG source.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct JpegDescriptor {
    pub width: u16,
    pub height: u16,
    pub components: u8,
    pub precision: u8,
    pub coding: FrameCoding,
    /// Luma sampling factors (h, v) for 3-component images.
    pub luma_sampling: (u8, u8),
    pub segments: usize,
    pub scans: usize,
    /// Best-fit IJG quality of the source luma quantization table. A search
    /// hint only; it never replaces validation.
    pub estimated_quality: Option<QualityEstimate>,
    pub signals: ContainerSignals,
}

/// Whether same-format optimization may proceed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Capability {
    pub inspect: bool,
    pub optimize_same_format: bool,
    pub reason: Option<ReasonCode>,
    pub detail: Option<String>,
}

/// Full inspection result.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Inspection {
    pub format: ImageFormat,
    pub file_bytes: u64,
    pub jpeg: Option<JpegDescriptor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dimensions: Option<(u32, u32)>,
    pub hdr_detected: bool,
    pub motion_detected: bool,
    pub capability: Capability,
}

impl Inspection {
    /// The memory estimate for a multi-page TIFF, which may have a larger later page.
    pub fn tiff_document_memory(&self, data: &[u8]) -> Option<u64> {
        use svelpix_codecs::lossless::tiff::TiffDocument;
        if self.format != ImageFormat::Tiff || !TiffDocument::has_pages(data) {
            return None;
        }
        Some(TiffDocument::parse(data).ok()?.working_memory())
    }

    /// Reserve the same working set in the batch scheduler and the codec gates.
    pub fn raster_memory(format: ImageFormat, width: u32, height: u32, bytes: u64) -> u64 {
        use crate::policy::{Profile, estimate_job_memory};
        let pixels = u64::from(width) * u64::from(height);
        let base = estimate_job_memory(width, height, bytes, Profile::Lossless, false);
        match format {
            ImageFormat::Webp => base
                .saturating_add(pixels.saturating_mul(72))
                .saturating_add(bytes.saturating_mul(2)),
            ImageFormat::Avif => {
                crate::optimize::lossless::avif::raster_memory(base, pixels, bytes)
            }
            ImageFormat::Heif => base
                .saturating_add(32 << 20)
                .saturating_add(pixels.saturating_mul(176))
                .saturating_add(bytes.saturating_mul(4)),
            ImageFormat::Jxl => base
                .saturating_add(32 << 20)
                .saturating_add(pixels.saturating_mul(176))
                .saturating_add(bytes.saturating_mul(4)),
            ImageFormat::Tiff => base
                .saturating_add(pixels.saturating_mul(16))
                .saturating_add(bytes.saturating_mul(2)),
            ImageFormat::Svg => formats::svg::raster_memory(base, pixels, bytes),
            // ICNS entries are compared in pairs like those of ICO.
            ImageFormat::Ico | ImageFormat::Icns => {
                formats::ico::raster_memory(base, pixels, bytes)
            }
            ImageFormat::Tga | ImageFormat::Qoi | ImageFormat::Pnm => {
                formats::simple::raster_memory(format, base, pixels, bytes)
            }
            _ => base,
        }
    }

    pub(crate) fn unsupported(
        format: ImageFormat,
        len: usize,
        reason: ReasonCode,
        detail: String,
    ) -> Self {
        Self {
            format,
            file_bytes: len as u64,
            jpeg: None,
            dimensions: None,
            hdr_detected: false,
            motion_detected: false,
            capability: Capability {
                inspect: format.supports_inspection(),
                optimize_same_format: false,
                reason: Some(reason),
                detail: Some(detail),
            },
        }
    }
}

/// Run the one-time check of the system HEIC codec where the wait for it can
/// still be cancelled; inspecting a file runs it with no way to stop.
///
/// Errs when this file should be given up on. A codec that is only missing is
/// not one of those: the inspection reports it.
pub fn wait_for_system_codec(cancelled: &dyn Fn() -> bool) -> Result<(), (ReasonCode, String)> {
    match svelpix_codecs::lossless::heif::availability_unless(cancelled) {
        Ok(()) => Ok(()),
        Err(error) => match crate::optimize::lossless::system_failure(error) {
            (ReasonCode::CodecUnavailable, _) => Ok(()),
            failure => Err(failure),
        },
    }
}

/// Inspect bytes and decide whether same-format optimization is supported
/// under the strict preservation policy. Pure function; performs no I/O.
pub fn inspect(data: &[u8], limits: &ResourceLimits) -> Inspection {
    inspect_for_optimization(
        data,
        &OptimizationPolicy {
            limits: *limits,
            ..Default::default()
        },
    )
}

/// Check the same eligibility gates using this batch's copy policy.
pub fn inspect_for_optimization(data: &[u8], policy: &OptimizationPolicy) -> Inspection {
    inspect_with_stamp_check(data, policy, true)
}

pub(crate) fn inspect_with_stamp_check(
    data: &[u8],
    policy: &OptimizationPolicy,
    check_stamp: bool,
) -> Inspection {
    let format = sniff_format(data);
    let policy = &policy.for_format(format);
    if !policy.formats.enabled(format) {
        return Inspection::unsupported(
            format,
            data.len(),
            ReasonCode::FormatDisabled,
            format.name().into(),
        );
    }
    match format {
        ImageFormat::Jpeg => inspect_jpeg(data, policy, check_stamp),
        ImageFormat::Bmp => inspect_bmp(data, &policy.limits),
        ImageFormat::Png
        | ImageFormat::Gif
        | ImageFormat::Webp
        | ImageFormat::Tiff
        | ImageFormat::Avif
        | ImageFormat::Heif
        | ImageFormat::Jxl => crate::optimize::lossless::inspect(format, data, policy, check_stamp),
        ImageFormat::Svg => formats::svg::inspect(data, policy),
        ImageFormat::Ico => formats::ico::inspect(data, policy),
        ImageFormat::Icns => formats::icns::inspect(data, policy),
        ImageFormat::Tga | ImageFormat::Qoi | ImageFormat::Pnm => {
            formats::simple::inspect(format, data, policy)
        }
        ImageFormat::Unknown => Inspection::unsupported(
            format,
            data.len(),
            ReasonCode::UnsupportedFormat,
            format!("{format:?} is not supported in this release"),
        ),
    }
}

fn inspect_bmp(data: &[u8], limits: &ResourceLimits) -> Inspection {
    let format = ImageFormat::Bmp;
    let reject = |reason, detail| Inspection::unsupported(format, data.len(), reason, detail);
    let limited = || reject(ReasonCode::ResourceLimit, format.name().into());
    if data.len() as u64 > limits.max_file_bytes {
        return limited();
    }
    let bmp = match svelpix_codecs::lossless::bmp::Bmp::parse(data) {
        Ok(bmp) => bmp,
        Err(error) => return reject(crate::optimize::lossless::reason(&error), error.to_string()),
    };
    let (width, height) = bmp.dimensions;
    if u64::from(width) * u64::from(height) > limits.max_pixels
        || Inspection::raster_memory(format, width, height, data.len() as u64)
            > limits.memory_budget_bytes
    {
        return limited();
    }
    let mut inspection = reject(ReasonCode::UnsupportedFormat, format.name().into());
    inspection.dimensions = Some(bmp.dimensions);
    inspection
}

fn inspect_jpeg(data: &[u8], policy: &OptimizationPolicy, check_stamp: bool) -> Inspection {
    let format = ImageFormat::Jpeg;
    let inv = match JpegInventory::parse(data) {
        Ok(inv) => inv,
        Err(e) => {
            return Inspection::unsupported(
                format,
                data.len(),
                ReasonCode::InvalidContainer,
                e.to_string(),
            );
        }
    };
    let signals = analyze(data, &inv);
    let frame = &inv.frame;
    let luma = frame
        .components
        .first()
        .map_or((1, 1), |c| (c.h_sampling, c.v_sampling));
    let descriptor = JpegDescriptor {
        width: frame.width,
        height: frame.height,
        components: u8::try_from(frame.components.len()).unwrap_or(u8::MAX),
        precision: frame.precision,
        coding: frame.coding,
        luma_sampling: luma,
        segments: inv.segments.len(),
        scans: inv.scan_count,
        estimated_quality: estimate_quality(data, &inv),
        signals: signals.clone(),
    };
    let hdr = signals.hdr_detected();
    let motion = signals.motion_detected();
    let block = decide(data, &inv, &signals, &descriptor, policy, check_stamp);
    Inspection {
        format,
        file_bytes: data.len() as u64,
        jpeg: Some(descriptor),
        dimensions: None,
        hdr_detected: hdr,
        motion_detected: motion,
        capability: Capability {
            inspect: true,
            optimize_same_format: block.is_none(),
            reason: block.as_ref().map(|b| b.0),
            detail: block.map(|b| b.1),
        },
    }
}

fn decide(
    data: &[u8],
    inv: &JpegInventory,
    s: &ContainerSignals,
    d: &JpegDescriptor,
    policy: &OptimizationPolicy,
    check_stamp: bool,
) -> Option<(ReasonCode, String)> {
    let limits = &policy.limits;
    let file_bytes = data.len() as u64;
    use ReasonCode as R;
    // Checked first: such a file is already compressed, whatever else it
    // carries (another tool may also have left stale structures behind).
    if !policy.include_externally_optimized
        && let Some(tool) = svelpix_container::optimizers::signature(data, inv)
    {
        return Some((
            R::OptimizedByOtherTool,
            format!("already optimized by {tool}"),
        ));
    }

    // An Ultra HDR v1 file with a verified layout keeps its gain map
    // byte-exact after the re-encoded image (docs/adr/0016); any other
    // gain-map or multi-picture signal blocks optimization.
    let ultra_hdr = if s.hdr_detected() {
        match gainmap::parse(data, inv) {
            Ok(u) => Some(u),
            // Only stale metadata is left of a gain map another tool already
            // removed; discarding HDR drops it (see `prepare`).
            Err(gainmap::GainMapError::Missing) if policy.discard_hdr => None,
            Err(e) => return Some((R::UnsupportedHdrVariant, format!("gain map: {e}"))),
        }
    } else {
        None
    };
    let gain_map_ok = ultra_hdr.is_some();
    if let Some(u) = &ultra_hdr
        && (u.map_width > d.width || u.map_height > d.height)
    {
        return Some((
            R::ResourceLimit,
            "gain map exceeds base image dimensions".into(),
        ));
    }
    // A Motion Photo 1.0 with a verified layout keeps its video byte-exact
    // after the re-encoded image (docs/adr/0015); any other motion signal or
    // trailing data blocks optimization.
    let motion = if s.motion_detected() {
        match motion::parse(data, inv) {
            Ok(m) => Some(m),
            Err(e) => return Some((R::UnsupportedMotionPhoto, format!("motion photo: {e}"))),
        }
    } else {
        None
    };
    // An Ultra HDR motion photo: both independent parsers must describe the
    // same bytes after the image (gain map, then video).
    if let Some(m) = &motion {
        let agree = match &ultra_hdr {
            Some(u) => m.gain_map.as_ref() == Some(&u.gain_map) && m.trailing == u.trailing,
            None => m.gain_map.is_none(),
        };
        if !agree {
            return Some((
                R::UnsupportedHdrVariant,
                "gain map and motion video layouts disagree".into(),
            ));
        }
    }
    let motion_ok = motion.is_some();
    // The verified vivo camera layout of a photo without a gain map keeps
    // its records and album byte-exact, like the Ultra HDR one.
    let camera = if s.hdr_detected() || motion_ok {
        None
    } else {
        svelpix_container::vivo::standalone(data, inv)
    };
    if s.trailing_bytes > 0 && !motion_ok && !gain_map_ok && camera.is_none() {
        return Some((
            R::UnknownAuxiliaryData,
            format!("{} bytes after end of image", s.trailing_bytes),
        ));
    }
    // Only the complete vivo layout accounts for every private marker
    // and a verified camera album following the image or gain map.
    let accounted = ultra_hdr
        .as_ref()
        .map_or(camera.unwrap_or(0), |u| u.camera_segments);
    // The verified vivo layout counts its QTI chunks among its own records.
    let vendor = inv
        .segments
        .iter()
        .filter(|seg| seg.kind == svelpix_container::jpeg::SegmentKind::VendorDebug)
        .count();
    let private = s.unknown_app_segments + if accounted > 0 { vendor } else { 0 };
    if private != accounted {
        return Some((
            R::UnknownAuxiliaryData,
            format!(
                "{} unrecognized application segment(s)",
                s.unknown_app_segments
            ),
        ));
    }
    if !s.metadata_leading
        && match &ultra_hdr {
            Some(u) => u.relocate.is_empty(),
            None => inv.relocatable_metadata(None).is_none(),
        }
    {
        return Some((
            R::UnsupportedMetadataLayout,
            "metadata cannot be safely moved before the image tables".into(),
        ));
    }
    if s.icc_segments > 0 && !s.icc_complete {
        return Some((
            R::UnsupportedMetadataLayout,
            "incomplete or inconsistent ICC profile".into(),
        ));
    }
    if !d.coding.is_huffman_dct() {
        return Some((R::UnsupportedJpegVariant, format!("{:?} coding", d.coding)));
    }
    if d.precision != 8 {
        return Some((
            R::UnsupportedJpegVariant,
            format!("{}-bit precision", d.precision),
        ));
    }
    match d.components {
        1 => {}
        3 => {
            if s.adobe_transform == Some(0) {
                return Some((
                    R::UnsupportedJpegVariant,
                    "RGB-coded JPEG (Adobe transform 0)".into(),
                ));
            }
            let chroma_full = inv.frame.components[1..]
                .iter()
                .all(|c| c.h_sampling == 1 && c.v_sampling == 1);
            if !chroma_full || !matches!(d.luma_sampling, (1 | 2, 1 | 2)) {
                return Some((
                    R::UnsupportedJpegVariant,
                    "unusual chroma sampling layout".into(),
                ));
            }
        }
        n => {
            return Some((
                R::UnsupportedJpegVariant,
                format!("{n}-component JPEG (CMYK/YCCK or unknown)"),
            ));
        }
    }
    if file_bytes > limits.max_file_bytes {
        return Some((
            R::ResourceLimit,
            format!("file larger than {} bytes", limits.max_file_bytes),
        ));
    }
    let pixels = u64::from(d.width) * u64::from(d.height);
    if d.height == 0 || pixels > limits.max_pixels {
        return Some((
            R::ResourceLimit,
            format!("{pixels} pixels exceeds limit or height unknown"),
        ));
    }
    if !policy.unsigned_copies && ultra_hdr.is_some_and(|u| u.credential.is_some()) {
        return Some((
            R::ContentCredentials,
            "recompression invalidates the C2PA Content Credential".into(),
        ));
    }
    // Last, so that only a file that passes every other rule reports it.
    if !check_stamp {
        return None;
    }
    crate::optimize::already_optimized(crate::optimize::jpeg_comments(data, inv), policy.profile)
        .map(|detail| (R::AlreadyOptimized, detail))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sniffs_formats() {
        assert_eq!(sniff_format(b"\xFF\xD8\xFF\xE0"), ImageFormat::Jpeg);
        assert_eq!(sniff_format(b"\x89PNG\r\n\x1a\n...."), ImageFormat::Png);
        assert_eq!(sniff_format(b"RIFF\0\0\0\0WEBPVP8 "), ImageFormat::Webp);
        assert_eq!(sniff_format(b"hello"), ImageFormat::Unknown);
    }

    #[test]
    fn sniffs_the_added_formats() {
        use ImageFormat as F;
        let tga = [
            0u8, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 24, 0, 1, 2, 3,
        ];
        let tga_rle = [
            0u8, 0, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 1, 0, 24, 0, 0x81, 1, 2, 3,
        ];
        let tga_footer = [&[0u8; 26][..], b"TRUEVISION-XFILE.\0"].concat();
        let mut ico = vec![0u8, 0, 1, 0, 1, 0];
        ico.extend([0; 16]);
        let svgz = [
            // gzip of `<svg/>`
            0x1fu8, 0x8b, 8, 0, 0, 0, 0, 0, 2, 0xff, 0xb3, 0x29, 0x2e, 0x4b, 0xd7, 0xb7, 0x03, 0x00,
            0x49, 0xfb, 0xb9, 0xac, 0x06, 0x00, 0x00, 0x00,
        ];
        for (data, format) in [
            (&b"qoif\0\0\0\x01\0\0\0\x01\x03\0"[..], F::Qoi),
            (b"P1\n1 1\n0\n", F::Pnm),
            (b"P6 1 1 255 abc", F::Pnm),
            (b"P7\nWIDTH 1\n", F::Pnm),
            (&ico, F::Ico),
            (b"<svg/>", F::Svg),
            (b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>", F::Svg),
            (
                b"\xef\xbb\xbf  <?xml version=\"1.0\"?>\n<!-- <html> -->\n<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \"a>b.dtd\">\n<svg:svg >",
                F::Svg,
            ),
            (b"<!DOCTYPE svg [<!-- it's ] > --><!ENTITY a \">\">]><svg>", F::Svg),
            (&svgz, F::Svg),
            (&tga, F::Tga),
            (&tga_rle, F::Tga),
            (&tga_footer, F::Tga),
        ] {
            assert_eq!(sniff_format(data), format, "{data:?}");
        }
    }

    #[test]
    fn near_misses_stay_unknown() {
        // A cursor, whose header is close to both an icon and a TGA.
        let mut cur = vec![0u8, 0, 2, 0, 1, 0, 16, 16];
        cur.extend([0; 14]);
        // A TGA one byte short, one byte long and with an overrunning packet.
        let tga = [
            0u8, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 24, 0, 1, 2,
        ];
        let long = [&tga[..], &[3, 4]].concat();
        let overrun = [
            0u8, 0, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 24, 0, 0x81, 1, 2, 3,
        ];
        // Gzip of `<a/>`.
        let gzip = [
            0x1fu8, 0x8b, 8, 0, 0, 0, 0, 0, 2, 0xff, 0xb3, 0x49, 0xd4, 0xb7, 0x03, 0x00, 0xd4,
            0x1c, 0xd1, 0x01, 0x04, 0x00, 0x00, 0x00,
        ];
        for data in [
            &cur[..],
            &tga,
            &long,
            &overrun,
            &gzip,
            b"<?xml version=\"1.0\"?><plist><svg/></plist>",
            b"<!doctype html><html><svg></svg></html>",
            b"<svgx/>",
            b"<!-- unclosed <svg>",
            b"\x1f\x8b\x08",
            b"\0\0\x01\0\x00\0",
            b"P8\n1 1\n",
            b"PF\n1 1\n",
            b"P1abc",
            // JPEG 2000 is not supported.
            b"\0\0\0\x0cjP  \r\n\x87\n\0\0\0\x14ftypjp2 ",
            b"\xff\x4f\xff\x51\0\x29",
        ] {
            assert_eq!(sniff_format(data), ImageFormat::Unknown, "{data:?}");
        }
    }

    #[test]
    fn truncated_heif_is_rejected() {
        let i = inspect(b"\0\0\0\x20ftypheic", &ResourceLimits::default());
        assert_eq!(i.format, ImageFormat::Heif);
        // The container is checked before the system codec, on every platform.
        assert_eq!(i.capability.reason, Some(ReasonCode::InvalidContainer));
        assert!(!i.capability.optimize_same_format);
    }

    #[test]
    fn truncated_jpeg_is_invalid_container() {
        let i = inspect(b"\xFF\xD8\xFF\xE0\x00\x10JFIF", &ResourceLimits::default());
        assert_eq!(i.capability.reason, Some(ReasonCode::InvalidContainer));
    }
}
