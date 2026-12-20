//! Downscaling for explicit exports.
//!
//! Separable Lanczos-3 resampling in linear light: samples are decoded with
//! the sRGB transfer curve, filtered as `f32` and re-encoded. Filtering
//! gamma-coded values instead would darken fine high-contrast detail. Files
//! tagged with another matrix/TRC profile are filtered with the same curve;
//! that is an approximation the export validation reports, not a colour
//! conversion (pixel values keep the meaning given by the source profile).

use crate::{CodecError, DecodedImage, Rect};

const LOBES: f64 = 3.0;

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-8 {
        1.0
    } else {
        let px = std::f64::consts::PI * x;
        px.sin() / px
    }
}

fn lanczos(x: f64) -> f64 {
    if x.abs() < LOBES {
        sinc(x) * sinc(x / LOBES)
    } else {
        0.0
    }
}

/// Precomputed filter taps for one output coordinate.
struct Taps {
    start: usize,
    weights: Vec<f32>,
}

fn taps(src: usize, dst: usize) -> Vec<Taps> {
    let scale = src as f64 / dst as f64;
    // Widen the kernel when downscaling so it also low-passes.
    let support = LOBES * scale.max(1.0);
    let filter_scale = scale.max(1.0);
    (0..dst)
        .map(|i| {
            let center = (i as f64 + 0.5) * scale;
            let lo = (center - support).floor().max(0.0) as usize;
            let hi = ((center + support).ceil() as usize).min(src);
            let mut weights: Vec<f64> = (lo..hi)
                .map(|j| lanczos((j as f64 + 0.5 - center) / filter_scale))
                .collect();
            let sum: f64 = weights.iter().sum();
            if sum.abs() > 1e-12 {
                weights.iter_mut().for_each(|w| *w /= sum);
            }
            Taps {
                start: lo,
                weights: weights.into_iter().map(|w| w as f32).collect(),
            }
        })
        .collect()
}

fn srgb_to_linear_lut() -> [f32; 256] {
    let mut lut = [0.0f32; 256];
    for (i, v) in lut.iter_mut().enumerate() {
        let c = i as f32 / 255.0;
        *v = if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        };
    }
    lut
}

fn linear_to_srgb8(v: f32) -> u8 {
    let v = v.clamp(0.0, 1.0);
    let c = if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    (c * 255.0 + 0.5).clamp(0.0, 255.0) as u8
}

/// Largest size that fits inside `max_width` x `max_height` (0 = no limit)
/// with the same aspect ratio. Never upscales; each side is at least 1.
pub fn fit_within(width: u16, height: u16, max_width: u32, max_height: u32) -> (u16, u16) {
    let (w, h) = (f64::from(width), f64::from(height));
    let limit = |max: u32, side: f64| {
        if max == 0 {
            f64::INFINITY
        } else {
            f64::from(max) / side
        }
    };
    let scale = limit(max_width, w).min(limit(max_height, h)).min(1.0);
    if scale >= 1.0 {
        return (width, height);
    }
    let fit = |side: f64| (side * scale).round().clamp(1.0, f64::from(u16::MAX)) as u16;
    (fit(w), fit(h))
}

/// Resample `img` to `width` x `height` (Lanczos-3, linear light).
pub fn resize(img: &DecodedImage, width: u16, height: u16) -> Result<DecodedImage, CodecError> {
    if width == 0 || height == 0 || img.width == 0 || img.height == 0 {
        return Err(CodecError::Encode("empty resize".into()));
    }
    if (width, height) == (img.width, img.height) {
        return Ok(img.clone());
    }
    let ch = img.layout.channels();
    let (sw, sh) = (usize::from(img.width), usize::from(img.height));
    let (dw, dh) = (usize::from(width), usize::from(height));
    if img.pixels.len() != sw * sh * ch {
        return Err(CodecError::Encode("pixel buffer size mismatch".into()));
    }
    let lut = srgb_to_linear_lut();
    let htaps = taps(sw, dw);
    let vtaps = taps(sh, dh);

    // Horizontal pass: sh rows of dw linear samples.
    let mut mid = vec![0.0f32; sh * dw * ch];
    for y in 0..sh {
        let row = &img.pixels[y * sw * ch..(y + 1) * sw * ch];
        let out = &mut mid[y * dw * ch..(y + 1) * dw * ch];
        for (x, t) in htaps.iter().enumerate() {
            for c in 0..ch {
                let mut acc = 0.0f32;
                for (k, w) in t.weights.iter().enumerate() {
                    acc += w * lut[usize::from(row[(t.start + k) * ch + c])];
                }
                out[x * ch + c] = acc;
            }
        }
    }
    // Vertical pass.
    let mut pixels = vec![0u8; dw * dh * ch];
    for (y, t) in vtaps.iter().enumerate() {
        let out = &mut pixels[y * dw * ch..(y + 1) * dw * ch];
        for (i, o) in out.iter_mut().enumerate() {
            let mut acc = 0.0f32;
            for (k, w) in t.weights.iter().enumerate() {
                acc += w * mid[(t.start + k) * dw * ch + i];
            }
            *o = linear_to_srgb8(acc);
        }
    }
    Ok(DecodedImage {
        width,
        height,
        layout: img.layout,
        pixels,
    })
}

/// Interleaved samples scaled to the full 16-bit range, as the raster
/// formats decode them. `alpha` marks the last channel as unassociated alpha.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Samples {
    pub width: u32,
    pub height: u32,
    pub channels: usize,
    pub alpha: bool,
    pub data: Vec<u16>,
}

impl Samples {
    /// Gray or RGB 8-bit image for the perceptual metric. Alpha is ignored:
    /// callers compare it separately.
    pub fn metric_image(&self) -> Result<DecodedImage, CodecError> {
        let color = self.channels - usize::from(self.alpha);
        let layout = match color {
            1 => crate::PixelLayout::Gray,
            3 => crate::PixelLayout::Rgb,
            n => return Err(CodecError::UnsupportedComponents(n as u8)),
        };
        let size = |v: u32| u16::try_from(v).map_err(|_| CodecError::Encode("too large".into()));
        Ok(DecodedImage {
            width: size(self.width)?,
            height: size(self.height)?,
            layout,
            pixels: self
                .data
                .chunks_exact(self.channels)
                .flat_map(|p| p[..color].iter().map(|&v| to8(v)))
                .collect(),
        })
    }

    /// Alpha samples, if any.
    pub fn alpha(&self) -> impl Iterator<Item = u16> + '_ {
        let step = self.channels;
        self.data
            .iter()
            .copied()
            .skip(step - 1)
            .step_by(step)
            .filter(move |_| self.alpha)
    }

    /// Whether both images show the same pixels, whatever channel layout
    /// an encoder chose (gray as equal RGB, no alpha as opaque).
    pub fn same_pixels(&self, other: &Self) -> bool {
        fn rgba(s: &Samples) -> impl Iterator<Item = [u16; 4]> + '_ {
            s.data
                .chunks_exact(s.channels)
                .map(|p| match (p.len(), s.alpha) {
                    (1, _) => [p[0], p[0], p[0], 65535],
                    (2, _) => [p[0], p[0], p[0], p[1]],
                    (3, _) => [p[0], p[1], p[2], 65535],
                    _ => [p[0], p[1], p[2], p[3]],
                })
        }
        (self.width, self.height) == (other.width, other.height)
            && self.data.len() / self.channels.max(1) == other.data.len() / other.channels.max(1)
            && rgba(self).eq(rgba(other))
    }

    /// Round every sample to `bits` per sample and back to the 16-bit scale,
    /// as an encoder of that depth stores it.
    pub fn quantize(&mut self, bits: u32) {
        if !(1..16).contains(&bits) {
            return;
        }
        let max = f64::from((1u32 << bits) - 1);
        for v in &mut self.data {
            let level = (f64::from(*v) * max / 65535.0).round();
            *v = (level * 65535.0 / max).round() as u16;
        }
    }
}

/// 16-bit sample to 8 bits, rounding.
pub fn to8(v: u16) -> u8 {
    ((u32::from(v) * 255 + 32767) / 65535) as u8
}

/// 8-bit sample to the 16-bit scale.
pub fn from8(v: u8) -> u16 {
    u16::from(v) * 257
}

/// Crop `src` to `crop` and resample it to `width` x `height`: Lanczos-3
/// in linear light (sRGB curve, as [`resize`]). Colour is weighted by alpha
/// so transparent pixels never bleed into visible edges.
pub fn resize_samples(
    src: &Samples,
    crop: Rect,
    width: u32,
    height: u32,
) -> Result<Samples, CodecError> {
    let data = resize_interleaved(
        &src.data,
        (src.width, src.height),
        src.channels,
        src.alpha,
        crop,
        (width, height),
    )?;
    Ok(Samples {
        width,
        height,
        channels: src.channels,
        alpha: src.alpha,
        data,
    })
}

/// [`resize_samples`] on a borrowed interleaved buffer.
pub fn resize_interleaved(
    samples: &[u16],
    (src_width, src_height): (u32, u32),
    ch: usize,
    alpha: bool,
    crop: Rect,
    (width, height): (u32, u32),
) -> Result<Vec<u16>, CodecError> {
    let src = Borrowed {
        data: samples,
        alpha,
    };
    let (sw, sh) = (src_width as usize, src_height as usize);
    let (cx, cy, cw, chh) = (
        usize::from(crop.x),
        usize::from(crop.y),
        usize::from(crop.width),
        usize::from(crop.height),
    );
    let (dw, dh) = (width as usize, height as usize);
    if ch == 0
        || ch > 4
        || dw == 0
        || dh == 0
        || cw == 0
        || chh == 0
        || cx + cw > sw
        || cy + chh > sh
        || src.data.len() != sw * sh * ch
    {
        return Err(CodecError::Encode("invalid resize geometry".into()));
    }
    let color = ch - usize::from(src.alpha);
    let mut lut = vec![0.0f32; 65536];
    for (i, v) in lut.iter_mut().enumerate() {
        let c = i as f64 / 65535.0;
        *v = if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        } as f32;
    }
    let htaps = taps(cw, dw);
    let vtaps = taps(chh, dh);
    // Horizontal pass over the cropped rows, premultiplied linear values.
    let mut mid = vec![0.0f32; chh * dw * ch];
    let mut px = [0.0f32; 4];
    for y in 0..chh {
        let row = &src.data[((cy + y) * sw + cx) * ch..((cy + y) * sw + cx + cw) * ch];
        let out = &mut mid[y * dw * ch..(y + 1) * dw * ch];
        for (x, t) in htaps.iter().enumerate() {
            let mut acc = [0.0f32; 4];
            for (k, w) in t.weights.iter().enumerate() {
                let p = &row[(t.start + k) * ch..(t.start + k + 1) * ch];
                let a = if src.alpha {
                    f32::from(p[ch - 1]) / 65535.0
                } else {
                    1.0
                };
                for c in 0..color {
                    px[c] = lut[usize::from(p[c])] * a;
                }
                if src.alpha {
                    px[ch - 1] = a;
                }
                for c in 0..ch {
                    acc[c] += w * px[c];
                }
            }
            out[x * ch..(x + 1) * ch].copy_from_slice(&acc[..ch]);
        }
    }
    let encode = |v: f32| {
        let v = f64::from(v.clamp(0.0, 1.0));
        let c = if v <= 0.003_130_8 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        };
        (c * 65535.0 + 0.5).clamp(0.0, 65535.0) as u16
    };
    let mut data = vec![0u16; dw * dh * ch];
    for (y, t) in vtaps.iter().enumerate() {
        let out = &mut data[y * dw * ch..(y + 1) * dw * ch];
        for x in 0..dw {
            let mut acc = [0.0f32; 4];
            for (k, w) in t.weights.iter().enumerate() {
                let base = ((t.start + k) * dw + x) * ch;
                for c in 0..ch {
                    acc[c] += w * mid[base + c];
                }
            }
            let pixel = &mut out[x * ch..(x + 1) * ch];
            if src.alpha {
                let a = acc[ch - 1].clamp(0.0, 1.0);
                pixel[ch - 1] = (a * 65535.0 + 0.5) as u16;
                for c in 0..color {
                    pixel[c] = if a > 0.0 { encode(acc[c] / a) } else { 0 };
                }
            } else {
                for c in 0..ch {
                    pixel[c] = encode(acc[c]);
                }
            }
        }
    }
    Ok(data)
}

struct Borrowed<'a> {
    data: &'a [u16],
    alpha: bool,
}

/// Resample one plane of code values (no transfer curve) for formats coded
/// in YCbCr. `region` is the source area in this plane's own coordinates,
/// fractional for subsampled chroma.
pub fn resample_plane(
    src: &[u16],
    width: usize,
    height: usize,
    region: (f64, f64, f64, f64),
    out_width: usize,
    out_height: usize,
    max: u16,
) -> Result<Vec<u16>, CodecError> {
    let (rx, ry, rw, rh) = region;
    if src.len() != width * height
        || out_width == 0
        || out_height == 0
        || rw <= 0.0
        || rh <= 0.0
        || width == 0
        || height == 0
    {
        return Err(CodecError::Encode("invalid plane geometry".into()));
    }
    let axis = |len: usize, origin: f64, span: f64, out: usize| -> Vec<Taps> {
        let scale = span / out as f64;
        let filter_scale = scale.max(1.0);
        let support = LOBES * filter_scale;
        (0..out)
            .map(|i| {
                let center = origin + (i as f64 + 0.5) * scale;
                // Stay inside the crop, as [`resize_interleaved`] does.
                let first = origin.floor().max(0.0);
                let last = ((origin + span).ceil().max(first + 1.0) as usize).min(len);
                let lo = (center - support).floor().max(first) as usize;
                let hi = ((center + support).ceil().max(0.0) as usize).min(last);
                let lo = lo.min(hi.saturating_sub(1));
                let mut weights: Vec<f64> = (lo..hi)
                    .map(|j| lanczos((j as f64 + 0.5 - center) / filter_scale))
                    .collect();
                let sum: f64 = weights.iter().sum();
                if sum.abs() > 1e-12 {
                    weights.iter_mut().for_each(|w| *w /= sum);
                }
                Taps {
                    start: lo,
                    weights: weights.into_iter().map(|w| w as f32).collect(),
                }
            })
            .collect()
    };
    let htaps = axis(width, rx, rw, out_width);
    let vtaps = axis(height, ry, rh, out_height);
    let mut mid = vec![0.0f32; height * out_width];
    for y in 0..height {
        let row = &src[y * width..(y + 1) * width];
        for (x, t) in htaps.iter().enumerate() {
            mid[y * out_width + x] = t
                .weights
                .iter()
                .enumerate()
                .map(|(k, w)| w * f32::from(row[t.start + k]))
                .sum();
        }
    }
    let mut out = vec![0u16; out_width * out_height];
    for (y, t) in vtaps.iter().enumerate() {
        for x in 0..out_width {
            let v: f32 = t
                .weights
                .iter()
                .enumerate()
                .map(|(k, w)| w * mid[(t.start + k) * out_width + x])
                .sum();
            out[y * out_width + x] = v.round().clamp(0.0, f32::from(max)) as u16;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PixelLayout;

    #[test]
    fn transparent_pixels_do_not_bleed_into_edges() {
        // Left half opaque red, right half transparent green.
        let mut data = Vec::new();
        for _ in 0..16 {
            for x in 0..16 {
                data.extend(if x < 8 {
                    [65535, 0, 0, 65535]
                } else {
                    [0, 65535, 0, 0]
                });
            }
        }
        let src = Samples {
            width: 16,
            height: 16,
            channels: 4,
            alpha: true,
            data,
        };
        let full = Rect {
            x: 0,
            y: 0,
            width: 16,
            height: 16,
        };
        let out = resize_samples(&src, full, 4, 4).expect("resize");
        for p in out.data.chunks(4) {
            if p[3] > 0 {
                assert!(p[1] < 2000, "green bled into {p:?}");
            }
        }
    }

    #[test]
    fn planes_keep_flat_values_and_crop() {
        let plane: Vec<u16> = (0..64).map(|i| if i % 8 < 4 { 100 } else { 900 }).collect();
        let out = resample_plane(&plane, 8, 8, (0.0, 0.0, 4.0, 8.0), 2, 4, 1023).expect("plane");
        assert!(out.iter().all(|&v| v == 100), "{out:?}");
    }

    #[test]
    fn fits_without_upscaling() {
        assert_eq!(fit_within(4000, 3000, 2000, 0), (2000, 1500));
        assert_eq!(fit_within(3000, 4000, 2000, 2000), (1500, 2000));
        assert_eq!(fit_within(800, 600, 2000, 2000), (800, 600));
        assert_eq!(fit_within(800, 600, 0, 0), (800, 600));
        assert_eq!(fit_within(10_000, 1, 100, 0), (100, 1));
    }

    #[test]
    fn flat_colour_survives_and_size_matches() {
        let img = DecodedImage {
            width: 64,
            height: 48,
            layout: PixelLayout::Rgb,
            pixels: [200u8, 100, 30].repeat(64 * 48),
        };
        let out = resize(&img, 17, 13).expect("resize");
        assert_eq!(
            (out.width, out.height, out.pixels.len()),
            (17, 13, 17 * 13 * 3)
        );
        for px in out.pixels.chunks(3) {
            for (a, b) in px.iter().zip([200u8, 100, 30]) {
                assert!(a.abs_diff(b) <= 1, "{px:?}");
            }
        }
    }

    #[test]
    fn linear_light_keeps_checkerboard_brightness() {
        // A 0/255 checkerboard averages to linear 0.5, i.e. sRGB ~188,
        // not the gamma-space 128.
        let mut pixels = Vec::new();
        for y in 0..32u32 {
            for x in 0..32u32 {
                pixels.push(if (x + y) % 2 == 0 { 0 } else { 255 });
            }
        }
        let img = DecodedImage {
            width: 32,
            height: 32,
            layout: PixelLayout::Gray,
            pixels,
        };
        let out = resize(&img, 8, 8).expect("resize");
        let center = out.pixels[4 * 8 + 4];
        assert!((180..=196).contains(&center), "{center}");
    }
}
