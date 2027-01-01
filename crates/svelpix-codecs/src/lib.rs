//! Pixel codecs and perceptual metrics for Svelpix.
//!
//! Gate A backends (see `docs/adr/0003-gate-a-jpeg-codecs.md`):
//! * decode: libjpeg-turbo 3.1.0 via `turbojpeg` (bundled, built from source)
//! * encode: `jpeg-encoder` (pure Rust, mozjpeg-derived quantization tables)
//! * metric: `ssimulacra2` (rust-av reference port)
//!
//! Callers must check image dimensions against their resource budget
//! *before* calling [`decode_jpeg`]; see [`decoded_size_bytes`].

use std::sync::OnceLock;

use serde::Serialize;
use thiserror::Error;

pub mod color;
mod hdr;
pub mod lossless;
mod metric;
pub mod resize;

pub use hdr::{GainCurve, GainMapApply};
pub use resize::{Samples, fit_within, resample_plane, resize, resize_interleaved, resize_samples};

/// Identifier of the secondary (informational) perceptual metric.
pub const SECONDARY_METRIC_ID: &str = "butteraugli";
/// Version of the secondary metric implementation.
pub const SECONDARY_METRIC_VERSION: &str = "butteraugli-rs 0.10.0";

/// Butteraugli distance (max norm) of `candidate` against `reference`, both
/// interpreted as sRGB at 80 nits; lower is better, below about 1.0 is
/// usually indistinguishable. Informational: no profile gates on it yet,
/// because its thresholds are not calibrated for this engine.
pub fn butteraugli_distance(
    reference: &DecodedImage,
    candidate: &DecodedImage,
) -> Result<f64, CodecError> {
    if (reference.width, reference.height, reference.layout)
        != (candidate.width, candidate.height, candidate.layout)
    {
        return Err(CodecError::Metric("dimension mismatch".into()));
    }
    let rgb = |img: &DecodedImage| -> Vec<u8> {
        match img.layout {
            PixelLayout::Rgb => img.pixels.clone(),
            PixelLayout::Gray => img.pixels.iter().flat_map(|&g| [g, g, g]).collect(),
        }
    };
    let err = |e: butteraugli::ButteraugliError| CodecError::Metric(format!("butteraugli: {e}"));
    let reference_ref = butteraugli::ButteraugliReference::new(
        &rgb(reference),
        usize::from(reference.width),
        usize::from(reference.height),
        butteraugli::ButteraugliParams::default(),
    )
    .map_err(err)?;
    let score = reference_ref.compare(&rgb(candidate)).map_err(err)?.score;
    if score.is_finite() {
        Ok(score)
    } else {
        Err(CodecError::Metric("non-finite butteraugli score".into()))
    }
}

pub use color::{ColorProfile, IccError};

pub use jpeg_encoder::QuantizationTableType;

/// Identifier of the encoder backend, recorded in job results.
pub const ENCODER_ID: &str = "jpeg-encoder 0.7.1";
/// Identifier of the decoder backend, recorded in job results.
pub const DECODER_ID: &str = "libjpeg-turbo 3.1.0 (turbojpeg 1.6.0)";
/// Identifier of the lossless transcoder, recorded in job results.
pub const TRANSCODER_ID: &str = "libjpeg-turbo 3.1.0 tjTransform";
/// Identifier of the perceptual metric, recorded in job results.
pub const METRIC_ID: &str = "ssimulacra2";
/// Version of the perceptual metric implementation.
pub const METRIC_VERSION: &str = "ssimulacra2-rs 0.5.1";
/// Third-party codecs behind the formats other than JPEG, as (format,
/// components). Formats read and written only by this crate's own code (ICO,
/// ICNS, BMP) have no entry. `tests/components.rs` checks the list against the
/// manifest and the lock file.
pub const FORMAT_CODECS: &[(&str, &str)] = &[
    ("AVIF", "av1oxide 0.6.2 · rav1e 0.8.1 · gamut-av1 0.6.0"),
    ("GIF", "gif 0.14.2"),
    #[cfg(windows)]
    ("HEIC", "Windows Imaging Component (HEIF, HEVC)"),
    #[cfg(target_vendor = "apple")]
    ("HEIC", "ImageIO (system)"),
    #[cfg(all(unix, not(target_vendor = "apple")))]
    ("HEIC", "libheif (system, loaded at run time)"),
    (
        "JPEG XL",
        "libjxl 0.13.0 (jxl-codec 0.2.1) · jxl-oxide 0.12.6",
    ),
    ("PNG", "oxipng 10.2.1 · png 0.18.1"),
    ("PNM", "image 0.25.10"),
    ("QOI", "qoi 0.4.1 (image 0.25.10)"),
    (
        "SVG",
        "resvg 0.51.0 · usvg 0.51.0 · roxmltree 0.21.3 · flate2 1.1.11",
    ),
    ("TGA", "image 0.25.10"),
    ("TIFF", "tiff 0.11.3 · flate2 1.1.11 · fax 0.2.7"),
    ("WebP", "libwebp 1.3.1 (webp 0.3.1) · image-webp 0.2.5"),
];

#[derive(Debug, Error)]
pub enum CodecError {
    #[error("decode failed: {0}")]
    Decode(String),
    #[error("encode failed: {0}")]
    Encode(String),
    #[error("metric failed: {0}")]
    Metric(String),
    #[error("unsupported pixel layout: {0} components")]
    UnsupportedComponents(u8),
}

/// Interleaved 8-bit pixel layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PixelLayout {
    Gray,
    Rgb,
}

impl PixelLayout {
    pub fn channels(self) -> usize {
        match self {
            Self::Gray => 1,
            Self::Rgb => 3,
        }
    }
}

/// Decoded image in the source's stored orientation and colour space.
/// No colour transform is applied: pixel values keep the meaning given by the
/// source ICC profile (if any), so the original ICC remains valid for
/// re-encoded pixels.
#[derive(Clone, PartialEq, Eq)]
pub struct DecodedImage {
    pub width: u16,
    pub height: u16,
    pub layout: PixelLayout,
    pub pixels: Vec<u8>,
}

/// A rectangle in pixel coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Rect {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}

impl DecodedImage {
    /// Copy of the pixels inside `rect`, or `None` if it is empty or out of
    /// bounds.
    pub fn crop(&self, rect: Rect) -> Option<DecodedImage> {
        let (x, y, w, h) = (
            usize::from(rect.x),
            usize::from(rect.y),
            usize::from(rect.width),
            usize::from(rect.height),
        );
        if w == 0 || h == 0 || x + w > usize::from(self.width) || y + h > usize::from(self.height) {
            return None;
        }
        let ch = self.layout.channels();
        let stride = usize::from(self.width) * ch;
        let mut pixels = Vec::with_capacity(w * h * ch);
        for row in y..y + h {
            let start = row * stride + x * ch;
            pixels.extend_from_slice(self.pixels.get(start..start + w * ch)?);
        }
        Some(DecodedImage {
            width: rect.width,
            height: rect.height,
            layout: self.layout,
            pixels,
        })
    }
}

impl std::fmt::Debug for DecodedImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DecodedImage")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("layout", &self.layout)
            .field("bytes", &self.pixels.len())
            .finish()
    }
}

/// Bytes needed to hold a decoded image of this geometry.
pub fn decoded_size_bytes(width: u16, height: u16, layout: PixelLayout) -> u64 {
    u64::from(width) * u64::from(height) * layout.channels() as u64
}

/// Decode a baseline/progressive Huffman JPEG with 1 or 3 components using
/// libjpeg-turbo (default fancy upsampling, no colour management).
pub fn decode_jpeg(data: &[u8]) -> Result<DecodedImage, CodecError> {
    use turbojpeg::{Colorspace, Decompressor, Image, PixelFormat};

    let err = |e: turbojpeg::Error| CodecError::Decode(e.to_string());
    let mut decompressor = Decompressor::new().map_err(err)?;
    let header = decompressor.read_header(data).map_err(err)?;
    if header.is_lossless || header.is_arithmetic {
        return Err(CodecError::Decode(
            "lossless or arithmetic-coded JPEG".into(),
        ));
    }
    let (layout, format) = match header.colorspace {
        Colorspace::Gray => (PixelLayout::Gray, PixelFormat::GRAY),
        Colorspace::YCbCr | Colorspace::RGB => (PixelLayout::Rgb, PixelFormat::RGB),
        Colorspace::CMYK | Colorspace::YCCK => return Err(CodecError::UnsupportedComponents(4)),
    };
    let width = u16::try_from(header.width).map_err(|_| CodecError::Decode("width".into()))?;
    let height = u16::try_from(header.height).map_err(|_| CodecError::Decode("height".into()))?;
    let pitch = header.width * layout.channels();
    let mut pixels = vec![0u8; pitch * header.height];
    decompressor
        .decompress(
            data,
            Image {
                pixels: pixels.as_mut_slice(),
                width: header.width,
                pitch,
                height: header.height,
                format,
            },
        )
        .map_err(err)?;
    Ok(DecodedImage {
        width,
        height,
        layout,
        pixels,
    })
}

/// Lossless JPEG transcode (the libjpeg-turbo equivalent of `jpegtran`).
///
/// Quantized DCT coefficients, quantization tables, sampling factors and
/// dimensions are copied unchanged; only the entropy coding is rebuilt, with
/// optimized Huffman tables and, if `progressive`, progressive scans. All
/// markers are dropped: callers splice the original metadata back and must
/// verify the result.
pub fn transcode_lossless(data: &[u8], progressive: bool) -> Result<Vec<u8>, CodecError> {
    use turbojpeg::{Transform, TransformOp, Transformer};

    let err = |e: turbojpeg::Error| CodecError::Encode(e.to_string());
    let mut transform = Transform::op(TransformOp::None);
    transform.optimize = true;
    transform.progressive = progressive;
    transform.copy_none = true;
    let mut transformer = Transformer::new().map_err(err)?;
    transformer.transform_to_vec(&transform, data).map_err(err)
}

/// Chroma sampling factors of the luma component (chroma is 1x1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ChromaSampling {
    pub h: u8,
    pub v: u8,
}

impl ChromaSampling {
    pub const FULL: Self = Self { h: 1, v: 1 };
}

/// Quantization table families exposed to the search.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuantTables {
    /// ITU-T T.81 Annex K.
    AnnexK,
    /// Robidoux table (ImageMagick); generally strong at high quality.
    Robidoux,
    /// Tuned for MS-SSIM.
    MsSsim,
}

impl QuantTables {
    fn to_encoder(self) -> QuantizationTableType {
        match self {
            Self::AnnexK => QuantizationTableType::Default,
            Self::Robidoux => QuantizationTableType::ImageMagick,
            Self::MsSsim => QuantizationTableType::CustomMsSsim,
        }
    }
}

/// Parameters for one JPEG encoding candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct JpegEncodeParams {
    pub quality: u8,
    pub sampling: ChromaSampling,
    pub tables: QuantTables,
    pub progressive: bool,
}

/// Encode pixels as a JFIF JPEG with optimized Huffman tables.
pub fn encode_jpeg(img: &DecodedImage, params: &JpegEncodeParams) -> Result<Vec<u8>, CodecError> {
    use jpeg_encoder::{ChromaSubsamplingMethod, ColorType, Encoder, SamplingFactor};

    let mut out = Vec::with_capacity(img.pixels.len() / 4);
    let mut enc = Encoder::new(&mut out, params.quality.clamp(1, 100));
    enc.set_optimized_huffman_tables(true);
    enc.set_progressive(params.progressive);
    enc.set_quantization_tables(params.tables.to_encoder(), params.tables.to_encoder());
    let color = match img.layout {
        PixelLayout::Gray => ColorType::Luma,
        PixelLayout::Rgb => {
            let sampling = SamplingFactor::from_factors(params.sampling.h, params.sampling.v)
                .ok_or_else(|| {
                    CodecError::Encode(format!(
                        "unsupported sampling {}x{}",
                        params.sampling.h, params.sampling.v
                    ))
                })?;
            enc.set_sampling_factor(sampling);
            enc.set_chroma_subsampling_method(ChromaSubsamplingMethod::Average);
            ColorType::Rgb
        }
    };
    enc.encode(&img.pixels, img.width, img.height, color)
        .map_err(|e| CodecError::Encode(e.to_string()))?;
    Ok(out)
}

/// Reference image converted once for repeated metric evaluation.
pub struct MetricReference {
    /// Per-scale planar XYB of the reference (see metric).
    reference: metric::Reference,
    width: u16,
    height: u16,
    /// Colour interpretation from the source ICC profile; `None` = sRGB.
    profile: Option<ColorProfile>,
    /// Gain map applied before scoring (HDR rendition), if any.
    gain: Option<GainMapApply>,
}

impl std::fmt::Debug for MetricReference {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MetricReference")
            .field("width", &self.width)
            .field("height", &self.height)
            .finish()
    }
}

/// Linear value of every 8-bit sRGB code, computed by the metric's own
/// conversion so that looking it up changes no score.
fn srgb_to_linear() -> Result<&'static [f32; 256], CodecError> {
    use ssimulacra2::{ColorPrimaries, LinearRgb, Rgb, TransferCharacteristic};
    static TABLE: OnceLock<[f32; 256]> = OnceLock::new();

    if let Some(table) = TABLE.get() {
        return Ok(table);
    }
    let codes = (0..=255u8)
        .map(|v| [f32::from(v) * (1.0 / 255.0); 3])
        .collect();
    // The sRGB transfer function and primaries.
    let rgb = Rgb::new(
        codes,
        256,
        1,
        TransferCharacteristic::SRGB,
        ColorPrimaries::BT709,
    )
    .map_err(|e| CodecError::Metric(format!("{e:?}")))?;
    let linear = LinearRgb::try_from(rgb).map_err(|e| CodecError::Metric(format!("{e:?}")))?;
    let mut table = [0.0; 256];
    for (value, rgb) in table.iter_mut().zip(linear.data()) {
        *value = rgb[0];
    }
    Ok(TABLE.get_or_init(|| table))
}

fn to_linear(
    img: &DecodedImage,
    profile: Option<&ColorProfile>,
) -> Result<Vec<[f32; 3]>, CodecError> {
    if let Some(p) = profile {
        return p.linearize(img);
    }
    // Untagged or sRGB-equivalent.
    let table = srgb_to_linear()?;
    Ok(match img.layout {
        PixelLayout::Gray => img
            .pixels
            .iter()
            .map(|&v| [table[usize::from(v)]; 3])
            .collect(),
        PixelLayout::Rgb => img
            .pixels
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| p.map(|v| table[usize::from(v)]))
            .collect(),
    })
}

/// Linear RGB of rows `[y, y + n)` of `img`, for the banded metric. The
/// conversion is per pixel, so bands equal the whole-image conversion.
fn linear_rows<'a>(
    img: &'a DecodedImage,
    profile: Option<&'a ColorProfile>,
    gain: Option<&'a GainMapApply>,
) -> impl Fn(usize, usize) -> Result<Vec<[f32; 3]>, CodecError> + Sync + 'a {
    move |y, n| {
        let rect = Rect {
            x: 0,
            y: u16::try_from(y).map_err(|_| CodecError::Metric("row out of range".into()))?,
            width: img.width,
            height: u16::try_from(n).map_err(|_| CodecError::Metric("row out of range".into()))?,
        };
        let band = img
            .crop(rect)
            .ok_or_else(|| CodecError::Metric("row out of range".into()))?;
        let mut rows = to_linear(&band, profile)?;
        if let Some(g) = gain {
            g.apply_rows(
                &mut rows,
                y,
                usize::from(img.width),
                usize::from(img.height),
            );
        }
        Ok(rows)
    }
}

impl MetricReference {
    /// Reference interpreted as sRGB (untagged images).
    pub fn new(reference: &DecodedImage) -> Result<Self, CodecError> {
        Self::with_profile(reference, None)
    }

    /// Reference interpreted through `profile` (from the source ICC profile).
    /// sRGB-equivalent profiles are scored exactly like untagged sRGB.
    pub fn with_profile(
        reference: &DecodedImage,
        profile: Option<&ColorProfile>,
    ) -> Result<Self, CodecError> {
        Self::build(reference, profile, None)
    }

    /// Reference for the HDR rendition of `reference` under `gain`, at full
    /// boost and PQ-coded for scoring (see the `hdr` module). Candidates are
    /// rendered with the same gain map before scoring.
    pub fn with_gain_map(
        reference: &DecodedImage,
        profile: Option<&ColorProfile>,
        gain: GainMapApply,
    ) -> Result<Self, CodecError> {
        Self::build(reference, profile, Some(gain))
    }

    fn build(
        reference: &DecodedImage,
        profile: Option<&ColorProfile>,
        gain: Option<GainMapApply>,
    ) -> Result<Self, CodecError> {
        let profile = profile.filter(|p| !p.is_srgb_equivalent()).cloned();
        let metric = metric::Reference::new(
            &linear_rows(reference, profile.as_ref(), gain.as_ref()),
            usize::from(reference.width),
            usize::from(reference.height),
        )?;
        Ok(Self {
            reference: metric,
            width: reference.width,
            height: reference.height,
            profile,
            gain,
        })
    }

    /// The score of `candidate`, and whether a small picture kept its colours.
    pub fn score(&self, candidate: &DecodedImage) -> Result<Score, CodecError> {
        let ssimulacra2 = self.ssimulacra2(candidate)?;
        let difference = self.reference.colour_difference(&linear_rows(
            candidate,
            self.profile.as_ref(),
            self.gain.as_ref(),
        ))?;
        Ok(Score::new(ssimulacra2, difference))
    }

    /// SSIMULACRA2 score of `candidate` against this reference (100 = identical).
    pub fn ssimulacra2(&self, candidate: &DecodedImage) -> Result<f64, CodecError> {
        if (candidate.width, candidate.height) != (self.width, self.height) {
            return Err(CodecError::Metric("dimension mismatch".into()));
        }
        let score = self.reference.score(&linear_rows(
            candidate,
            self.profile.as_ref(),
            self.gain.as_ref(),
        ))?;
        if score.is_finite() {
            Ok(score)
        } else {
            Err(CodecError::Metric("non-finite score".into()))
        }
    }
}

/// How close a copy is to its reference.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Score {
    pub ssimulacra2: f64,
    /// For a picture with a side under 16 pixels whose colours moved too far:
    /// the largest difference of a channel, in sRGB levels of 255.
    pub wrong_colour: Option<u8>,
}

impl Score {
    /// The furthest a channel of a small picture may move.
    pub const COLOUR_LIMIT: u8 = metric::COLOUR_LIMIT;
    /// What [`Self::worst`] starts from.
    pub const UNMEASURED: Self = Self {
        ssimulacra2: f64::INFINITY,
        wrong_colour: None,
    };

    /// The lower score and the larger colour difference of the two.
    #[must_use]
    pub fn worst(self, other: Self) -> Self {
        Self {
            ssimulacra2: self.ssimulacra2.min(other.ssimulacra2),
            wrong_colour: self.wrong_colour.max(other.wrong_colour),
        }
    }

    /// What a copy that does not pass `target` scores, and why.
    pub fn miss(self, target: f64) -> String {
        let score = self.ssimulacra2;
        match self.colour_note() {
            Some(note) if score >= target => format!("scores {score:.2}, but {note}"),
            _ => format!("scores {score:.2}, below the target {target:.1}"),
        }
    }

    fn new(ssimulacra2: f64, difference: Option<u8>) -> Self {
        Self {
            ssimulacra2,
            wrong_colour: difference.filter(|&levels| levels > Self::COLOUR_LIMIT),
        }
    }

    /// Whether the copy reaches `target` with its colours kept.
    pub fn passes(self, target: f64) -> bool {
        self.ssimulacra2 >= target && self.wrong_colour.is_none()
    }

    /// Why a copy that reaches its target still does not pass.
    pub fn colour_note(self) -> Option<String> {
        self.wrong_colour.map(|levels| {
            format!(
                "a colour channel is off by {levels} of 255 levels, over the {} allowed in a picture this small",
                Self::COLOUR_LIMIT
            )
        })
    }
}

/// Score two unassociated RGBA canvases at full sample precision. Completely
/// transparent pixels have no visible colour. Callers verify alpha separately.
pub fn score_rgba16(
    (width, height): (u32, u32),
    source: &[u16],
    candidate: &[u8],
    profile: Option<&ColorProfile>,
) -> Result<Score, CodecError> {
    let (width, height) = (width as usize, height as usize);
    let len = width.checked_mul(height).and_then(|n| n.checked_mul(4));
    if len != Some(source.len()) || len != Some(candidate.len()) || width == 0 || height == 0 {
        return Err(CodecError::Metric("dimension mismatch".into()));
    }
    let profile = profile.filter(|p| !p.is_srgb_equivalent());
    let linear = |pixel: [u16; 4]| {
        let rgb = if pixel[3] == 0 {
            [0; 3]
        } else {
            [pixel[0], pixel[1], pixel[2]]
        };
        color::linear_rgb16(rgb, profile).map(|v| v as f32)
    };
    let rows = |y: usize, n: usize| {
        Ok(source[y * width * 4..(y + n) * width * 4]
            .as_chunks::<4>()
            .0
            .iter()
            .copied()
            .map(linear)
            .collect())
    };
    let reference = metric::Reference::new(&rows, width, height)?;
    let distorted = |y: usize, n: usize| {
        Ok(candidate[y * width * 4..(y + n) * width * 4]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| linear(p.map(resize::from8)))
            .collect())
    };
    let score = reference.score(&distorted)?;
    if score.is_finite() {
        Ok(Score::new(score, reference.colour_difference(&distorted)?))
    } else {
        Err(CodecError::Metric("non-finite score".into()))
    }
}

/// Deterministic synthetic test images (gradients, edges, texture).
/// Used by tests across the workspace; not part of the product surface.
pub mod synthetic {
    use super::{DecodedImage, PixelLayout};

    /// A photo-like RGB image: smooth gradient, hard edges and pseudo-random
    /// texture so that encoders produce realistic size/quality trade-offs.
    pub fn photo_like(width: u16, height: u16) -> DecodedImage {
        let mut pixels = Vec::with_capacity(usize::from(width) * usize::from(height) * 3);
        let mut state: u32 = 0x1234_5678;
        for y in 0..u32::from(height) {
            for x in 0..u32::from(width) {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                // Luminance-correlated grain, like sensor noise after demosaicing.
                let noise = (state % 13) as i32 - 6;
                let gx = (x * 255 / u32::from(width).max(1)) as i32;
                let gy = (y * 255 / u32::from(height).max(1)) as i32;
                let edge = if (x / 37 + y / 29) % 2 == 0 { 40 } else { -40 };
                let clamp = |v: i32| v.clamp(0, 255) as u8;
                pixels.push(clamp(gx + edge + noise));
                pixels.push(clamp(gy + noise));
                pixels.push(clamp(255 - gx / 2 - gy / 2 + edge / 2 + noise));
            }
        }
        DecodedImage {
            width,
            height,
            layout: PixelLayout::Rgb,
            pixels,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The HDR reference is rendered through the gain map on both sides:
    /// an identical candidate scores 100, a degraded one scores lower, and a
    /// size mismatch is rejected.
    #[test]
    fn gain_map_reference_scores_the_hdr_rendition() {
        let img = synthetic::photo_like(96, 64);
        let map = DecodedImage {
            width: 24,
            height: 16,
            layout: PixelLayout::Gray,
            pixels: (0..24 * 16)
                .map(|i| u8::try_from(i % 24 * 10).expect("< 256"))
                .collect(),
        };
        let gain = GainMapApply::new(map, 0.0, 3.0, 1.0, 1.0 / 64.0, 1.0 / 64.0).expect("gain");
        let hdr = MetricReference::with_gain_map(&img, None, gain).expect("reference");
        assert!((hdr.ssimulacra2(&img).expect("score") - 100.0).abs() < 1e-6);
        let params = |quality| JpegEncodeParams {
            quality,
            sampling: ChromaSampling { h: 2, v: 2 },
            tables: QuantTables::AnnexK,
            progressive: false,
        };
        let worse = decode_jpeg(&encode_jpeg(&img, &params(30)).expect("enc")).expect("dec");
        let better = decode_jpeg(&encode_jpeg(&img, &params(90)).expect("enc")).expect("dec");
        let (w, b) = (
            hdr.ssimulacra2(&worse).expect("score"),
            hdr.ssimulacra2(&better).expect("score"),
        );
        assert!(w < b && b < 100.0, "q30 {w} q90 {b}");
        assert!(hdr.ssimulacra2(&synthetic::photo_like(64, 64)).is_err());
    }
    fn params(quality: u8) -> JpegEncodeParams {
        JpegEncodeParams {
            quality,
            sampling: ChromaSampling::FULL,
            tables: QuantTables::Robidoux,
            progressive: false,
        }
    }

    #[test]
    fn lossless_transcode_keeps_pixels_exactly() {
        let img = synthetic::photo_like(97, 61); // partial MCUs on both edges
        let src = encode_jpeg(
            &img,
            &JpegEncodeParams {
                quality: 90,
                sampling: ChromaSampling { h: 2, v: 2 },
                tables: QuantTables::AnnexK,
                progressive: false,
            },
        )
        .expect("encode");
        let before = decode_jpeg(&src).expect("decode src");
        for progressive in [false, true] {
            let out = transcode_lossless(&src, progressive).expect("transcode");
            let after = decode_jpeg(&out).expect("decode out");
            assert_eq!((after.width, after.height), (before.width, before.height));
            assert!(
                after.pixels == before.pixels,
                "pixels changed (progressive={progressive})"
            );
        }
        assert!(transcode_lossless(b"not a jpeg", false).is_err());
    }

    #[test]
    fn crop_copies_the_right_pixels_and_rejects_bad_rects() {
        let img = DecodedImage {
            width: 3,
            height: 2,
            layout: PixelLayout::Gray,
            pixels: vec![1, 2, 3, 4, 5, 6],
        };
        let rect = |x, y, width, height| Rect {
            x,
            y,
            width,
            height,
        };
        assert_eq!(
            img.crop(rect(1, 0, 2, 2)).expect("crop").pixels,
            vec![2, 3, 5, 6]
        );
        assert!(img.crop(rect(2, 0, 2, 1)).is_none());
        assert!(img.crop(rect(0, 0, 0, 1)).is_none());
    }

    /// Black letters on white, `side` pixels a side.
    fn letters(side: u16) -> DecodedImage {
        const FONT: [[u8; 5]; 4] = [
            [0b010, 0b101, 0b111, 0b101, 0b101],
            [0b110, 0b101, 0b110, 0b101, 0b110],
            [0b011, 0b100, 0b100, 0b100, 0b011],
            [0b111, 0b100, 0b110, 0b100, 0b111],
        ];
        let side_usize = usize::from(side);
        let pixels = (0..side_usize * side_usize)
            .flat_map(|i| {
                let (x, y) = (i % side_usize, i / side_usize);
                let letter = FONT[(x / 4 + y / 6) % 4];
                let lit = x % 4 < 3 && y % 6 < 5 && letter[y % 6] >> (2 - x % 4) & 1 == 1;
                [if lit { 0 } else { 255 }; 3]
            })
            .collect();
        DecodedImage {
            width: side,
            height: side,
            layout: PixelLayout::Rgb,
            pixels,
        }
    }

    /// A single pixel turned from white to black hardly moves the score of a
    /// small picture, so its colours are compared too.
    #[test]
    fn a_small_picture_with_a_wrong_pixel_does_not_pass() {
        for side in [8, 12, 15] {
            let picture = letters(side);
            let reference = MetricReference::new(&picture).expect("reference");
            let mut copy = picture.clone();
            // The hole of the first letter.
            let hole = (usize::from(side) + 1) * 3;
            assert_eq!(copy.pixels[hole], 255);
            copy.pixels[hole..hole + 3].fill(0);
            let score = reference.score(&copy).expect("score");
            assert!(score.ssimulacra2 >= 90.0, "{side}: {score:?}");
            assert_eq!(score.wrong_colour, Some(255), "{side}");
            assert!(!score.passes(90.0), "{side}");

            let limit = Score::COLOUR_LIMIT;
            for (moved, wrong) in [(limit, None), (limit + 1, Some(limit + 1))] {
                let mut copy = picture.clone();
                copy.pixels[hole] = 255 - moved;
                let score = reference.score(&copy).expect("score");
                assert_eq!(score.wrong_colour, wrong, "{side} {moved}");
            }
        }
    }

    /// From 16 pixels a side on, and for any size under 8, the score stays the
    /// metric's; only a side under 16 is compared pixel by pixel.
    #[test]
    fn colours_are_compared_below_sixteen_pixels_a_side() {
        for (side, compared) in [(5, true), (15, true), (16, false), (64, false)] {
            let picture = letters(side);
            let reference = MetricReference::new(&picture).expect("reference");
            let mut copy = picture.clone();
            copy.pixels[..3].iter_mut().for_each(|v| *v = 255 - *v);
            let score = reference.score(&copy).expect("score");
            assert_eq!(score.wrong_colour.is_some(), compared, "{side}");
            assert_eq!(
                score.ssimulacra2.to_bits(),
                reference.ssimulacra2(&copy).expect("metric").to_bits()
            );
        }
    }

    #[test]
    fn roundtrip_and_metric_ordering() {
        let img = synthetic::photo_like(96, 64);
        let reference = MetricReference::new(&img).expect("reference");
        assert!(reference.ssimulacra2(&img).expect("self") > 99.0);

        let hi = decode_jpeg(&encode_jpeg(&img, &params(95)).expect("enc")).expect("dec");
        let lo = decode_jpeg(&encode_jpeg(&img, &params(30)).expect("enc")).expect("dec");
        assert_eq!((hi.width, hi.height, hi.layout), (96, 64, PixelLayout::Rgb));
        let s_hi = reference.ssimulacra2(&hi).expect("hi");
        let s_lo = reference.ssimulacra2(&lo).expect("lo");
        assert!(s_hi > s_lo, "{s_hi} <= {s_lo}");
    }

    /// The banded metric over decoded pixels equals the reference crate run on
    /// the whole-image conversion (sRGB, an ICC profile, and grayscale),
    /// including heights that end mid-band.
    #[test]
    fn metric_matches_the_reference_crate_on_decoded_images() {
        let p3 = ColorProfile::from_icc(&color::test_profiles::display_p3()).expect("p3");
        for (w, h) in [(96u16, 64u16), (61, 37), (200, 133)] {
            let img = synthetic::photo_like(w, h);
            let dec = decode_jpeg(&encode_jpeg(&img, &params(40)).expect("enc")).expect("dec");
            let gray = |d: &DecodedImage| DecodedImage {
                width: d.width,
                height: d.height,
                layout: PixelLayout::Gray,
                pixels: d.pixels.as_chunks::<3>().0.iter().map(|p| p[1]).collect(),
            };
            let cases = [
                (img.clone(), dec.clone(), None),
                (img.clone(), dec.clone(), Some(&p3)),
                (gray(&img), gray(&dec), None),
            ];
            for (a, b, profile) in cases {
                let ours = MetricReference::with_profile(&a, profile)
                    .expect("ref")
                    .ssimulacra2(&b)
                    .expect("ours");
                let theirs = ssimulacra2::compute_frame_ssimulacra2(
                    crate_linear(&a, profile),
                    crate_linear(&b, profile),
                )
                .expect("crate");
                assert_eq!(
                    ours.to_bits(),
                    theirs.to_bits(),
                    "{w}x{h}: {ours} vs {theirs}"
                );
            }
        }
    }

    /// Linear RGB of a whole image, converted by the reference crate unless
    /// a profile applies.
    fn crate_linear(img: &DecodedImage, profile: Option<&ColorProfile>) -> ssimulacra2::LinearRgb {
        use ssimulacra2::{ColorPrimaries, LinearRgb, Rgb, TransferCharacteristic};
        let (w, h) = (usize::from(img.width), usize::from(img.height));
        if let Some(p) = profile {
            return LinearRgb::new(p.linearize(img).expect("linear"), w, h).expect("size");
        }
        let ch = img.layout.channels();
        let data = img
            .pixels
            .chunks_exact(ch)
            .map(|p| [0, 1, 2].map(|c| f32::from(p[c % ch]) * (1.0 / 255.0)))
            .collect();
        let rgb = Rgb::new(
            data,
            w,
            h,
            TransferCharacteristic::SRGB,
            ColorPrimaries::BT709,
        )
        .expect("rgb");
        LinearRgb::try_from(rgb).expect("linear")
    }

    #[test]
    fn grayscale_roundtrip() {
        let rgb = synthetic::photo_like(32, 32);
        let gray = DecodedImage {
            width: 32,
            height: 32,
            layout: PixelLayout::Gray,
            pixels: rgb.pixels.as_chunks::<3>().0.iter().map(|p| p[1]).collect(),
        };
        let out = decode_jpeg(&encode_jpeg(&gray, &params(90)).expect("enc")).expect("dec");
        assert_eq!(out.layout, PixelLayout::Gray);
    }

    #[test]
    fn rejects_garbage() {
        assert!(decode_jpeg(b"\xFF\xD8\xFF\xD9").is_err());
        assert!(decode_jpeg(b"not a jpeg").is_err());
    }
}
