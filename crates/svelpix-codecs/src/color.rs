//! Colour interpretation of decoded samples for the perceptual metric.
//!
//! SSIMULACRA2 expects linear-light RGB with sRGB (BT.709) primaries. Pixels
//! are never transformed for encoding (the source ICC profile stays attached
//! to samples with the same meaning); this module only tells the metric what
//! the samples mean.
//!
//! Supported: ICC v2/v4 matrix/TRC profiles (`RGB ` with `rXYZ`/`gXYZ`/`bXYZ`
//! and `rTRC`/`gTRC`/`bTRC`, or `GRAY` with `kTRC`), with `curv` or `para`
//! tone curves and an XYZ connection space. This covers sRGB, Display P3,
//! Adobe RGB (1998), ProPhoto and Rec. 2020 profiles as commonly embedded by
//! cameras and editors. LUT-only (`A2B0` without matrix/TRC), Lab-PCS, CMYK
//! and other profiles are reported as unsupported so the caller can skip.
//!
//! The conversion is relative colorimetric through the D50 profile
//! connection space: source TRC → linear → XYZ(D50) via the profile matrix →
//! linear sRGB via the inverse of the standard sRGB D50 matrix. Values outside
//! the sRGB gamut stay outside [0, 1] (the metric clamps after opsin mixing,
//! like the reference implementation).

use thiserror::Error;

use crate::{CodecError, DecodedImage, PixelLayout, Samples};

/// Why an ICC profile cannot be used for scoring.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum IccError {
    #[error("malformed ICC profile: {0}")]
    Malformed(&'static str),
    #[error("unsupported ICC profile: {0}")]
    Unsupported(String),
}

/// sRGB primaries in the D50 profile connection space (columns: R, G, B),
/// as in the IEC 61966-2.1 ICC profile.
const SRGB_D50: [[f64; 3]; 3] = [
    [0.436_074_7, 0.385_064_9, 0.143_080_4],
    [0.222_504_5, 0.716_878_6, 0.060_616_9],
    [0.013_932_2, 0.097_104_5, 0.714_173_3],
];

/// Largest deviation (linear light, matrix entries) for a profile to count as
/// sRGB. Real sRGB profiles differ from the formula by rounding only.
const SRGB_TOLERANCE: f64 = 2e-3;

/// Upper bound on tag count and curve entries (untrusted input).
const MAX_TAGS: u32 = 1024;
const MAX_CURVE_POINTS: usize = 65_536;

#[derive(Debug, Clone, PartialEq)]
enum Kind {
    Rgb {
        /// Linear value of each 8-bit code, per channel.
        luts: Box<[[f32; 256]; 3]>,
        /// Source linear RGB → linear sRGB (rows).
        matrix: [[f32; 3]; 3],
    },
    Gray {
        lut: Box<[f32; 256]>,
    },
}

/// Meaning of decoded samples, derived from an embedded ICC profile.
#[derive(Debug, Clone, PartialEq)]
pub struct ColorProfile {
    kind: Kind,
    srgb_equivalent: bool,
}

impl ColorProfile {
    /// Parse an ICC profile (bounded, never panics on malformed input).
    pub fn from_icc(bytes: &[u8]) -> Result<Self, IccError> {
        let p = Profile::new(bytes)?;
        match &p.color_space {
            b"RGB " => {
                let column = |sig: &[u8; 4]| -> Result<[f64; 3], IccError> {
                    p.xyz(sig)?.ok_or_else(|| {
                        IccError::Unsupported("RGB profile without matrix/TRC tags".into())
                    })
                };
                let (r, g, b) = (column(b"rXYZ")?, column(b"gXYZ")?, column(b"bXYZ")?);
                let src = [[r[0], g[0], b[0]], [r[1], g[1], b[1]], [r[2], g[2], b[2]]];
                let inv = invert(&SRGB_D50).ok_or(IccError::Malformed("singular matrix"))?;
                let m = mul(&inv, &src);
                let luts = [
                    p.curve_lut(b"rTRC")?,
                    p.curve_lut(b"gTRC")?,
                    p.curve_lut(b"bTRC")?,
                ];
                if m.iter().flatten().any(|v| !v.is_finite() || v.abs() > 64.0) {
                    return Err(IccError::Malformed("implausible primaries"));
                }
                let identity = (0..3).all(|i| {
                    (0..3).all(|j| {
                        let expected = if i == j { 1.0 } else { 0.0 };
                        (m[i][j] - expected).abs() < SRGB_TOLERANCE
                    })
                });
                let srgb_equivalent = identity && luts.iter().all(is_srgb_curve);
                Ok(Self {
                    kind: Kind::Rgb {
                        luts: Box::new(luts.map(to_f32_lut)),
                        matrix: m.map(|row| row.map(|v| v as f32)),
                    },
                    srgb_equivalent,
                })
            }
            b"GRAY" => {
                let lut = p.curve_lut(b"kTRC")?;
                Ok(Self {
                    srgb_equivalent: is_srgb_curve(&lut),
                    kind: Kind::Gray {
                        lut: Box::new(to_f32_lut(lut)),
                    },
                })
            }
            other => Err(IccError::Unsupported(format!(
                "colour space {:?}",
                String::from_utf8_lossy(other).trim_end()
            ))),
        }
    }

    /// True if the profile describes sRGB (within rounding): samples are
    /// scored exactly as untagged sRGB.
    pub fn is_srgb_equivalent(&self) -> bool {
        self.srgb_equivalent
    }

    /// True if both profiles give every 8-bit code the same linear-light
    /// sRGB-primaries value within rounding (the tolerance that makes a
    /// profile count as sRGB). Different encodings of one colour space, such
    /// as a camera's Display P3 profile and a codec's synthesised one, match.
    pub fn same_colour(&self, other: &Self) -> bool {
        let close = |a: &[f32], b: &[f32]| {
            a.iter()
                .zip(b)
                .all(|(x, y)| f64::from((x - y).abs()) < SRGB_TOLERANCE)
        };
        match (&self.kind, &other.kind) {
            (
                Kind::Rgb { luts, matrix },
                Kind::Rgb {
                    luts: other_luts,
                    matrix: other_matrix,
                },
            ) => {
                close(matrix.as_flattened(), other_matrix.as_flattened())
                    && close(luts.as_flattened(), other_luts.as_flattened())
            }
            (Kind::Gray { lut }, Kind::Gray { lut: other }) => close(&lut[..], &other[..]),
            _ => false,
        }
    }

    /// Linear sRGB → this RGB profile's linear values, through the D50
    /// connection space (the inverse of what the metric uses). `None` for
    /// gray profiles.
    pub(crate) fn linear_srgb_to_profile(&self) -> Option<[[f64; 3]; 3]> {
        match &self.kind {
            Kind::Rgb { matrix, .. } => invert(&matrix.map(|row| row.map(f64::from))),
            Kind::Gray { .. } => None,
        }
    }

    /// True for a `GRAY` profile.
    pub fn is_gray(&self) -> bool {
        matches!(self.kind, Kind::Gray { .. })
    }

    /// 8-bit sRGB rendering of `img` for display: converted through this
    /// profile like the metric does, clipped to the sRGB gamut and encoded
    /// with the sRGB transfer curve. Keeps the image's layout.
    pub fn to_srgb8(&self, img: &DecodedImage) -> Result<DecodedImage, CodecError> {
        fn encode(v: f32) -> u8 {
            let v = v.clamp(0.0, 1.0);
            let s = if v <= 0.003_130_8 {
                12.92 * v
            } else {
                1.055 * v.powf(1.0 / 2.4) - 0.055
            };
            // In [0, 255] after the clamp, so the cast cannot truncate.
            (s * 255.0).round().clamp(0.0, 255.0) as u8
        }
        let lin = self.linearize(img)?;
        let pixels = match img.layout {
            PixelLayout::Gray => lin.iter().map(|p| encode(p[0])).collect(),
            PixelLayout::Rgb => lin.iter().flat_map(|p| p.map(encode)).collect(),
        };
        Ok(DecodedImage {
            width: img.width,
            height: img.height,
            layout: img.layout,
            pixels,
        })
    }

    /// Linear-light sRGB-primaries samples of `img` under this profile.
    pub(crate) fn linearize(&self, img: &DecodedImage) -> Result<Vec<[f32; 3]>, CodecError> {
        match (&self.kind, img.layout) {
            (Kind::Rgb { luts, matrix }, PixelLayout::Rgb) => Ok(img
                .pixels
                .as_chunks::<3>()
                .0
                .iter()
                .map(|p| {
                    let lin = [
                        luts[0][usize::from(p[0])],
                        luts[1][usize::from(p[1])],
                        luts[2][usize::from(p[2])],
                    ];
                    matrix.map(|row| row[0] * lin[0] + row[1] * lin[1] + row[2] * lin[2])
                })
                .collect()),
            (Kind::Gray { lut }, PixelLayout::Gray) => Ok(img
                .pixels
                .iter()
                .map(|&g| {
                    let v = lut[usize::from(g)];
                    [v, v, v]
                })
                .collect()),
            _ => Err(CodecError::Metric(
                "ICC profile colour space does not match the image components".into(),
            )),
        }
    }
}

fn to_f32_lut(lut: [f64; 256]) -> [f32; 256] {
    lut.map(|v| v as f32)
}

/// Composite unassociated alpha in linear-light sRGB, using the same sRGB
/// transfer curve as resizing. Embedded matrix/TRC profiles are rendered
/// into sRGB before the blend. The result keeps 16-bit sample precision.
pub fn composite_srgb(
    mut samples: Samples,
    background: [u8; 3],
    profile: Option<&ColorProfile>,
) -> Result<Samples, CodecError> {
    let gray = samples.channels == 2;
    if !samples.alpha
        || !matches!(samples.channels, 2 | 4)
        || profile.is_some_and(|p| p.is_gray() != gray)
    {
        return Err(CodecError::Metric(
            "colour profile does not match the image channels".into(),
        ));
    }

    let background = background.map(|code| srgb_eotf(f64::from(code) / 255.0));
    let profile = profile.filter(|p| !p.is_srgb_equivalent());
    let mut opaque = Vec::with_capacity(samples.data.len() / samples.channels * 3);
    for pixel in samples.data.chunks_exact(samples.channels) {
        let alpha = f64::from(pixel[samples.channels - 1]) / 65535.0;
        let rgb = if gray {
            [pixel[0]; 3]
        } else {
            [pixel[0], pixel[1], pixel[2]]
        };
        let foreground = linear_rgb16(rgb, profile);
        opaque.extend(foreground.into_iter().zip(background).map(|(fg, bg)| {
            let value = (alpha * fg + (1.0 - alpha) * bg).clamp(0.0, 1.0);
            let srgb = if value <= 0.003_130_8 {
                12.92 * value
            } else {
                1.055 * value.powf(1.0 / 2.4) - 0.055
            };
            (srgb * 65535.0).round() as u16
        }));
    }
    samples.data = opaque;
    samples.channels = 3;
    samples.alpha = false;
    Ok(samples)
}

// Interpolate the profile's linear-light LUT at the original sample
// position rather than quantizing the foreground to eight bits.
fn lookup(lut: &[f32; 256], code: u16) -> f64 {
    let low = usize::from(code / 257);
    let fraction = f64::from(code % 257) / 257.0;
    f64::from(lut[low]) * (1.0 - fraction) + f64::from(lut[(low + 1).min(255)]) * fraction
}

pub(crate) fn linear_rgb16(pixel: [u16; 3], profile: Option<&ColorProfile>) -> [f64; 3] {
    match profile.map(|p| &p.kind) {
        Some(Kind::Rgb { luts, matrix }) => {
            let values = std::array::from_fn::<_, 3, _>(|c| lookup(&luts[c], pixel[c]));
            matrix.map(|row| {
                row.into_iter()
                    .zip(values)
                    .map(|(m, v)| f64::from(m) * v)
                    .sum()
            })
        }
        Some(Kind::Gray { lut }) => [lookup(lut, pixel[0]); 3],
        None => pixel.map(|code| srgb_eotf(f64::from(code) / 65535.0)),
    }
}

fn srgb_eotf(x: f64) -> f64 {
    if x <= 0.040_45 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

fn is_srgb_curve(lut: &[f64; 256]) -> bool {
    lut.iter()
        .enumerate()
        .all(|(i, v)| (v - srgb_eotf(i as f64 / 255.0)).abs() < SRGB_TOLERANCE)
}

fn mul(a: &[[f64; 3]; 3], b: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut out = [[0.0; 3]; 3];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, cell) in row.iter_mut().enumerate() {
            *cell = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    out
}

fn invert(m: &[[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let c =
        |r1: usize, c1: usize, r2: usize, c2: usize| m[r1][c1] * m[r2][c2] - m[r1][c2] * m[r2][c1];
    let cof = [
        [c(1, 1, 2, 2), -c(0, 1, 2, 2), c(0, 1, 1, 2)],
        [-c(1, 0, 2, 2), c(0, 0, 2, 2), -c(0, 0, 1, 2)],
        [c(1, 0, 2, 1), -c(0, 0, 2, 1), c(0, 0, 1, 1)],
    ];
    let det = m[0][0] * cof[0][0] + m[0][1] * cof[1][0] + m[0][2] * cof[2][0];
    (det.abs() > 1e-12).then(|| cof.map(|row| row.map(|v| v / det)))
}

/// Bounds-checked view of a profile.
struct Profile<'a> {
    color_space: [u8; 4],
    tags: Vec<([u8; 4], &'a [u8])>,
}

fn be_u32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(
        b.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

fn be_u16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(
        b.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn s15f16(b: &[u8], at: usize) -> Option<f64> {
    be_u32(b, at).map(|v| f64::from(v.cast_signed()) / 65_536.0)
}

fn sig(b: &[u8], at: usize) -> Option<[u8; 4]> {
    b.get(at..at.checked_add(4)?)?.try_into().ok()
}

impl<'a> Profile<'a> {
    fn new(bytes: &'a [u8]) -> Result<Self, IccError> {
        const TRUNCATED: IccError = IccError::Malformed("truncated");
        let declared = be_u32(bytes, 0).ok_or(TRUNCATED)?;
        let size = usize::try_from(declared).map_err(|_| TRUNCATED)?;
        if size < 132 || size > bytes.len() {
            return Err(IccError::Malformed("declared size does not match"));
        }
        let data = &bytes[..size];
        if sig(data, 36) != Some(*b"acsp") {
            return Err(IccError::Malformed("missing 'acsp' signature"));
        }
        let class = sig(data, 12).ok_or(TRUNCATED)?;
        if matches!(&class, b"link" | b"abst" | b"nmcl") {
            return Err(IccError::Unsupported(format!(
                "device class {:?}",
                String::from_utf8_lossy(&class)
            )));
        }
        let color_space = sig(data, 16).ok_or(TRUNCATED)?;
        if !matches!(&color_space, b"RGB " | b"GRAY") {
            return Err(IccError::Unsupported(format!(
                "colour space {:?}",
                String::from_utf8_lossy(&color_space).trim_end()
            )));
        }
        if sig(data, 20) != Some(*b"XYZ ") {
            return Err(IccError::Unsupported("connection space is not XYZ".into()));
        }
        let count = be_u32(data, 128).ok_or(TRUNCATED)?;
        if count > MAX_TAGS {
            return Err(IccError::Malformed("too many tags"));
        }
        let mut tags = Vec::new();
        for i in 0..count as usize {
            let at = 132 + 12 * i;
            let (Some(s), Some(off), Some(len)) =
                (sig(data, at), be_u32(data, at + 4), be_u32(data, at + 8))
            else {
                return Err(TRUNCATED);
            };
            let (off, len) = (off as usize, len as usize);
            let body = off
                .checked_add(len)
                .and_then(|end| data.get(off..end))
                .ok_or(IccError::Malformed("tag outside the profile"))?;
            tags.push((s, body));
        }
        Ok(Self { color_space, tags })
    }

    fn tag(&self, s: &[u8; 4]) -> Option<&'a [u8]> {
        self.tags.iter().find(|(t, _)| t == s).map(|(_, b)| *b)
    }

    /// An `XYZ ` tag, or `None` if the tag is absent.
    fn xyz(&self, s: &[u8; 4]) -> Result<Option<[f64; 3]>, IccError> {
        let Some(b) = self.tag(s) else {
            return Ok(None);
        };
        if sig(b, 0) != Some(*b"XYZ ") {
            return Err(IccError::Malformed("colorant tag is not XYZ"));
        }
        let v = [s15f16(b, 8), s15f16(b, 12), s15f16(b, 16)];
        match v {
            [Some(x), Some(y), Some(z)] => Ok(Some([x, y, z])),
            _ => Err(IccError::Malformed("truncated XYZ tag")),
        }
    }

    /// Linear value of each 8-bit code through a tone curve tag.
    fn curve_lut(&self, s: &[u8; 4]) -> Result<[f64; 256], IccError> {
        let b = self.tag(s).ok_or_else(|| {
            IccError::Unsupported(format!(
                "missing {:?} tone curve",
                String::from_utf8_lossy(s)
            ))
        })?;
        let curve = Curve::parse(b)?;
        let mut lut = [0.0; 256];
        for (i, out) in lut.iter_mut().enumerate() {
            let v = curve.eval(i as f64 / 255.0);
            if !v.is_finite() {
                return Err(IccError::Malformed("tone curve is not finite"));
            }
            *out = v;
        }
        Ok(lut)
    }
}

enum Curve {
    Gamma(f64),
    Table(Vec<f64>),
    /// ICC parametric function: type and up to 7 parameters (g, a, b, c, d, e, f).
    Param(u16, [f64; 7]),
}

impl Curve {
    fn parse(b: &[u8]) -> Result<Self, IccError> {
        const TRUNCATED: IccError = IccError::Malformed("truncated tone curve");
        match sig(b, 0) {
            Some(t) if &t == b"curv" => {
                let n = be_u32(b, 8).ok_or(TRUNCATED)? as usize;
                match n {
                    0 => Ok(Self::Gamma(1.0)),
                    1 => Ok(Self::Gamma(
                        f64::from(be_u16(b, 12).ok_or(TRUNCATED)?) / 256.0,
                    )),
                    n if n > MAX_CURVE_POINTS => Err(IccError::Malformed("tone curve too long")),
                    n => (0..n)
                        .map(|i| be_u16(b, 12 + 2 * i).map(|v| f64::from(v) / 65_535.0))
                        .collect::<Option<Vec<_>>>()
                        .map(Self::Table)
                        .ok_or(TRUNCATED),
                }
            }
            Some(t) if &t == b"para" => {
                let kind = be_u16(b, 8).ok_or(TRUNCATED)?;
                let n = match kind {
                    0 => 1,
                    1 => 3,
                    2 => 4,
                    3 => 5,
                    4 => 7,
                    _ => {
                        return Err(IccError::Unsupported(format!(
                            "parametric curve type {kind}"
                        )));
                    }
                };
                let mut p = [0.0; 7];
                for (i, slot) in p.iter_mut().enumerate().take(n) {
                    *slot = s15f16(b, 12 + 4 * i).ok_or(TRUNCATED)?;
                }
                Ok(Self::Param(kind, p))
            }
            _ => Err(IccError::Unsupported("tone curve type".into())),
        }
    }

    fn eval(&self, x: f64) -> f64 {
        let pow = |base: f64, g: f64| base.max(0.0).powf(g);
        match self {
            Self::Gamma(g) => pow(x, *g),
            Self::Table(t) => {
                let pos = x.clamp(0.0, 1.0) * (t.len() - 1) as f64;
                let i = (pos.floor() as usize).min(t.len() - 1);
                let j = (i + 1).min(t.len() - 1);
                let f = pos - i as f64;
                t[i] + (t[j] - t[i]) * f
            }
            Self::Param(kind, [g, a, b, c, d, e, f]) => match kind {
                0 => pow(x, *g),
                1 => {
                    if *a != 0.0 && x >= -b / a {
                        pow(a * x + b, *g)
                    } else {
                        0.0
                    }
                }
                2 => {
                    if *a != 0.0 && x >= -b / a {
                        pow(a * x + b, *g) + c
                    } else {
                        *c
                    }
                }
                3 => {
                    if x >= *d {
                        pow(a * x + b, *g)
                    } else {
                        c * x
                    }
                }
                _ => {
                    if x >= *d {
                        pow(a * x + b, *g) + e
                    } else {
                        c * x + f
                    }
                }
            },
        }
    }
}

/// Synthetic ICC profiles for tests across the workspace (not part of the
/// product surface).
pub mod test_profiles {
    use super::SRGB_D50;

    /// Build a matrix/TRC profile. `columns` are the rXYZ/gXYZ/bXYZ values;
    /// `curve` is a complete tone curve tag shared by all channels.
    pub fn rgb_profile(columns: [[f64; 3]; 3], curve: &[u8]) -> Vec<u8> {
        let mut tags: Vec<([u8; 4], Vec<u8>)> = Vec::new();
        for (s, col) in [b"rXYZ", b"gXYZ", b"bXYZ"].into_iter().zip(columns) {
            let mut t = b"XYZ \0\0\0\0".to_vec();
            for v in col {
                t.extend_from_slice(&((v * 65_536.0).round() as i32).to_be_bytes());
            }
            tags.push((*s, t));
        }
        for s in [b"rTRC", b"gTRC", b"bTRC"] {
            tags.push((*s, curve.to_vec()));
        }
        build(*b"RGB ", tags)
    }

    pub fn gray_profile(curve: &[u8]) -> Vec<u8> {
        build(*b"GRAY", vec![(*b"kTRC", curve.to_vec())])
    }

    pub fn build(space: [u8; 4], tags: Vec<([u8; 4], Vec<u8>)>) -> Vec<u8> {
        let mut header = vec![0u8; 128];
        header[8] = 4;
        header[12..16].copy_from_slice(b"mntr");
        header[16..20].copy_from_slice(&space);
        header[20..24].copy_from_slice(b"XYZ ");
        header[36..40].copy_from_slice(b"acsp");
        let mut table = (tags.len() as u32).to_be_bytes().to_vec();
        let mut body = Vec::new();
        let mut off = 128 + 4 + 12 * tags.len();
        for (s, t) in &tags {
            table.extend_from_slice(s);
            table.extend_from_slice(&(off as u32).to_be_bytes());
            table.extend_from_slice(&(t.len() as u32).to_be_bytes());
            body.extend_from_slice(t);
            off += t.len();
        }
        let mut out = header;
        out.extend(table);
        out.extend(body);
        let len = (out.len() as u32).to_be_bytes();
        out[..4].copy_from_slice(&len);
        out
    }

    pub fn para(kind: u16, params: &[f64]) -> Vec<u8> {
        let mut t = b"para\0\0\0\0".to_vec();
        t.extend_from_slice(&kind.to_be_bytes());
        t.extend_from_slice(&[0, 0]);
        for p in params {
            t.extend_from_slice(&((p * 65_536.0).round() as i32).to_be_bytes());
        }
        t
    }

    pub fn srgb_curve() -> Vec<u8> {
        para(3, &[2.4, 1.0 / 1.055, 0.055 / 1.055, 1.0 / 12.92, 0.040_45])
    }

    pub fn gamma_curve(g: f64) -> Vec<u8> {
        let mut t = b"curv\0\0\0\0\0\0\0\x01".to_vec();
        t.extend_from_slice(&((g * 256.0).round() as u16).to_be_bytes());
        t
    }

    pub const DISPLAY_P3_D50: [[f64; 3]; 3] = [
        [0.515_1, 0.241_2, -0.001_1],
        [0.292_0, 0.692_2, 0.041_9],
        [0.157_1, 0.066_6, 0.784_1],
    ];

    pub fn srgb_columns() -> [[f64; 3]; 3] {
        [0, 1, 2].map(|c| [SRGB_D50[0][c], SRGB_D50[1][c], SRGB_D50[2][c]])
    }

    /// Display P3 (sRGB tone curve).
    pub fn display_p3() -> Vec<u8> {
        rgb_profile(DISPLAY_P3_D50, &srgb_curve())
    }

    /// sRGB as a matrix/TRC profile.
    pub fn srgb() -> Vec<u8> {
        rgb_profile(srgb_columns(), &srgb_curve())
    }

    /// An RGB profile with only a LUT (`A2B0`) and no colorants.
    pub fn lut_only() -> Vec<u8> {
        build(*b"RGB ", vec![(*b"A2B0", b"mft2\0\0\0\0".to_vec())])
    }
}

#[cfg(test)]
mod tests {
    use super::test_profiles::*;
    use super::*;

    fn rgb(pixels: &[[u8; 3]]) -> DecodedImage {
        DecodedImage {
            width: pixels.len() as u16,
            height: 1,
            layout: PixelLayout::Rgb,
            pixels: pixels.iter().flatten().copied().collect(),
        }
    }

    #[test]
    fn same_colour_tolerates_rounding_only() {
        let p3 = ColorProfile::from_icc(&display_p3()).expect("p3");
        // A phone's Display P3: sRGB curve constants rounded differently.
        let phone_curve = {
            let mut t = b"para\0\0\0\0\0\x03\0\0".to_vec();
            for v in [0x0002_6666_u32, 0xf2b0, 0x0d50, 0x13b6, 0x09fc] {
                t.extend_from_slice(&v.to_be_bytes());
            }
            t
        };
        let phone =
            ColorProfile::from_icc(&rgb_profile(DISPLAY_P3_D50, &phone_curve)).expect("phone p3");
        assert!(p3.same_colour(&phone) && phone.same_colour(&p3));

        let srgb = ColorProfile::from_icc(&srgb()).expect("srgb");
        let p3_gamma =
            ColorProfile::from_icc(&rgb_profile(DISPLAY_P3_D50, &gamma_curve(2.2))).expect("g2.2");
        let gray = ColorProfile::from_icc(&gray_profile(&srgb_curve())).expect("gray");
        assert!(!p3.same_colour(&srgb), "primaries differ");
        assert!(!p3.same_colour(&p3_gamma), "tone curves differ");
        assert!(!p3.same_colour(&gray), "channels differ");
    }

    #[test]
    fn srgb_profile_is_recognized() {
        let p = ColorProfile::from_icc(&rgb_profile(srgb_columns(), &srgb_curve())).expect("srgb");
        assert!(p.is_srgb_equivalent());
        // A gamma 2.2 curve is close to sRGB but not equivalent.
        let g =
            ColorProfile::from_icc(&rgb_profile(srgb_columns(), &gamma_curve(2.2))).expect("gamma");
        assert!(!g.is_srgb_equivalent());
    }

    #[test]
    fn display_p3_red_is_outside_srgb() {
        let p = ColorProfile::from_icc(&rgb_profile(DISPLAY_P3_D50, &srgb_curve())).expect("p3");
        assert!(!p.is_srgb_equivalent());
        let lin = p
            .linearize(&rgb(&[[255, 0, 0], [255, 255, 255]]))
            .expect("lin");
        // Display P3 → sRGB matrix, first column: 1.2249, -0.0421, -0.0197.
        for (got, want) in lin[0].iter().zip([1.2249, -0.0421, -0.0197]) {
            assert!((f64::from(*got) - want).abs() < 3e-3, "{lin:?}");
        }
        // White stays white.
        assert!(lin[1].iter().all(|v| (v - 1.0).abs() < 3e-3), "{lin:?}");
    }

    /// Display rendering: an sRGB profile leaves every value within 1, P3
    /// neutrals stay neutral, and saturated P3 red is clipped to sRGB red.
    #[test]
    fn to_srgb8_renders_for_display() {
        let srgb = ColorProfile::from_icc(&srgb()).expect("srgb");
        let ramp: Vec<[u8; 3]> = (0..=255u8).map(|v| [v, 255 - v, v / 2]).collect();
        let out = srgb.to_srgb8(&rgb(&ramp)).expect("srgb");
        let input: Vec<u8> = ramp.iter().flatten().copied().collect();
        assert!(
            out.pixels
                .iter()
                .zip(&input)
                .all(|(a, b)| a.abs_diff(*b) <= 1)
        );

        let p3 = ColorProfile::from_icc(&display_p3()).expect("p3");
        let out = p3
            .to_srgb8(&rgb(&[[128, 128, 128], [255, 0, 0], [200, 100, 50]]))
            .expect("p3");
        assert!(out.pixels[..3].iter().all(|&v| v.abs_diff(128) <= 1));
        assert_eq!(&out.pixels[3..6], &[255, 0, 0]);
        assert_ne!(&out.pixels[6..9], &[200, 100, 50], "colours are converted");

        let gray = ColorProfile::from_icc(&gray_profile(&gamma_curve(1.8))).expect("gray");
        let img = DecodedImage {
            width: 1,
            height: 1,
            layout: PixelLayout::Gray,
            pixels: vec![128],
        };
        let out = gray.to_srgb8(&img).expect("gray");
        assert_eq!(out.layout, PixelLayout::Gray);
        // Gamma 1.8 mid-gray is lighter than sRGB mid-gray.
        assert!(out.pixels[0] > 128);
        assert!(p3.to_srgb8(&img).is_err(), "layout mismatch");
    }

    #[test]
    fn gray_gamma_profile() {
        let p = ColorProfile::from_icc(&gray_profile(&gamma_curve(1.8))).expect("gray");
        assert!(p.is_gray() && !p.is_srgb_equivalent());
        let img = DecodedImage {
            width: 1,
            height: 1,
            layout: PixelLayout::Gray,
            pixels: vec![128],
        };
        let v = p.linearize(&img).expect("lin")[0][0];
        assert!((f64::from(v) - (128.0f64 / 255.0).powf(1.8)).abs() < 1e-3);
        // A gray profile cannot describe RGB samples.
        assert!(p.linearize(&rgb(&[[1, 2, 3]])).is_err());
    }

    #[test]
    fn unsupported_and_malformed_profiles_are_errors_not_panics() {
        let good = rgb_profile(DISPLAY_P3_D50, &srgb_curve());
        for cut in 0..good.len() {
            let mut t = good[..cut].to_vec();
            if t.len() >= 4 {
                t[..4].copy_from_slice(&(cut as u32).to_be_bytes());
            }
            assert!(ColorProfile::from_icc(&t).is_err(), "cut {cut}");
        }
        // LUT-only RGB profile (no colorants).
        let lut_only = build(*b"RGB ", vec![(*b"A2B0", b"mft2\0\0\0\0".to_vec())]);
        assert!(matches!(
            ColorProfile::from_icc(&lut_only),
            Err(IccError::Unsupported(_))
        ));
        let cmyk = build(*b"CMYK", Vec::new());
        assert!(matches!(
            ColorProfile::from_icc(&cmyk),
            Err(IccError::Unsupported(_))
        ));
        let mut bad_magic = good.clone();
        bad_magic[36] = b'x';
        assert!(ColorProfile::from_icc(&bad_magic).is_err());
        // Tag pointing past the end.
        let mut bad_tag = good;
        bad_tag[136..140].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(ColorProfile::from_icc(&bad_tag).is_err());
    }
}
