//! Downscaling for explicit exports.
//!
//! Separable Lanczos-3 resampling in linear light: samples are decoded with
//! the sRGB transfer curve, filtered as `f32` and re-encoded. Filtering
//! gamma-coded values instead would darken fine high-contrast detail. Files
//! tagged with another matrix/TRC profile are filtered with the same curve;
//! that is an approximation the export validation reports, not a colour
//! conversion (pixel values keep the meaning given by the source profile).

use crate::{CodecError, DecodedImage};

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PixelLayout;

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
