//! Gain-map HDR reconstruction for validation (Ultra HDR v1 equations).
//!
//! Format: <https://developer.android.com/media/platform/hdr-image-format>,
//! section "Use the gain map to create the adapted HDR rendition":
//!
//! ```text
//! log_recovery = pow(encoded / 255, 1 / gamma)
//! log_boost    = min * (1 - log_recovery) + max * log_recovery
//! HDR          = (SDR + offset_sdr) * exp2(log_boost * weight) - offset_hdr
//! ```
//!
//! The rendition is built at full boost (`weight` = 1), where differences in
//! the SDR base are amplified the most. The gain map is sampled bilinearly
//! (pixel centres aligned) when its size differs from the image.
//!
//! For scoring, linear HDR (SDR white = 1.0) is placed at 203 cd/m² (ITU-R
//! BT.2408 reference white), encoded with the SMPTE ST 2084 (PQ) curve, and
//! the perceptually uniform PQ signal is handed to SSIMULACRA2 as if it were
//! an sRGB-encoded signal. This is an uncalibrated proxy for HDR fidelity
//! (docs/adr/0016-ultra-hdr-gain-maps.md), not a standard HDR metric.

use crate::{CodecError, DecodedImage, PixelLayout};

/// Reference white of the reconstructed HDR rendition, in cd/m².
const REFERENCE_WHITE_NITS: f32 = 203.0;

/// Full-boost curve for one channel of a gain map.
#[derive(Debug, Clone, Copy)]
pub struct GainCurve {
    pub min: f32,
    pub max: f32,
    pub gamma: f32,
    pub offset_sdr: f32,
    pub offset_hdr: f32,
}

impl GainCurve {
    fn boost(&self, sample: f32) -> f32 {
        let r = sample / 255.0;
        let r = if self.gamma == 1.0 {
            r
        } else {
            r.powf(1.0 / self.gamma)
        };
        (self.min * (1.0 - r) + self.max * r).exp2()
    }
}

/// A decoded gray or RGB gain map with validated channel parameters.
#[derive(Debug, Clone)]
pub struct GainMapApply {
    map: DecodedImage,
    curves: [GainCurve; 3],
}

impl GainMapApply {
    pub fn new(
        map: DecodedImage,
        min: f32,
        max: f32,
        gamma: f32,
        offset_sdr: f32,
        offset_hdr: f32,
    ) -> Result<Self, CodecError> {
        Self::build(
            map,
            PixelLayout::Gray,
            [GainCurve {
                min,
                max,
                gamma,
                offset_sdr,
                offset_hdr,
            }; 3],
        )
    }

    pub fn rgb(map: DecodedImage, curves: [GainCurve; 3]) -> Result<Self, CodecError> {
        Self::build(map, PixelLayout::Rgb, curves)
    }

    fn build(
        map: DecodedImage,
        layout: PixelLayout,
        curves: [GainCurve; 3],
    ) -> Result<Self, CodecError> {
        if map.layout != layout
            || map.width == 0
            || map.height == 0
            || map.pixels.len() as u64 != crate::decoded_size_bytes(map.width, map.height, layout)
        {
            return Err(CodecError::Metric("invalid gain-map geometry".into()));
        }
        for p in curves {
            let finite = [p.min, p.max, p.gamma, p.offset_sdr, p.offset_hdr]
                .iter()
                .all(|v| v.is_finite());
            if !finite || p.gamma <= 0.0 || p.min > p.max {
                return Err(CodecError::Metric("invalid gain-map parameters".into()));
            }
        }
        Ok(Self { map, curves })
    }

    /// Bilinearly sampled stored value in [0, 255] at image pixel (x, y).
    fn sample(&self, x: usize, y: usize, width: usize, height: usize, channel: usize) -> f32 {
        let (mw, mh) = (usize::from(self.map.width), usize::from(self.map.height));
        let coord = |p: usize, n: usize, m: usize| {
            let c = ((p as f32 + 0.5) * m as f32 / n as f32 - 0.5).clamp(0.0, (m - 1) as f32);
            let i = c.floor();
            // `c` is in [0, m - 1], so the casts cannot truncate.
            (i as usize, ((i as usize) + 1).min(m - 1), c - i)
        };
        let (x0, x1, fx) = coord(x, width, mw);
        let (y0, y1, fy) = coord(y, height, mh);
        let stride = self.map.layout.channels();
        let px =
            |xx: usize, yy: usize| f32::from(self.map.pixels[(yy * mw + xx) * stride + channel]);
        let top = px(x0, y0) * (1.0 - fx) + px(x1, y0) * fx;
        let bottom = px(x0, y1) * (1.0 - fx) + px(x1, y1) * fx;
        top * (1.0 - fy) + bottom * fy
    }

    /// Turn linear SDR rows `[y, y + rows.len() / width)` of an image of
    /// `width` × `height` into the PQ-coded HDR rendition, in place.
    pub(crate) fn apply_rows(&self, rows: &mut [[f32; 3]], y: usize, width: usize, height: usize) {
        for (i, px) in rows.iter_mut().enumerate() {
            let (xx, yy) = (i % width, y + i / width);
            let first = self.curves[0].boost(self.sample(xx, yy, width, height, 0));
            for (channel, c) in px.iter_mut().enumerate() {
                let p = self.curves[channel];
                let boost = if channel == 0 || self.map.layout == PixelLayout::Gray {
                    first
                } else {
                    p.boost(self.sample(xx, yy, width, height, channel))
                };
                let hdr = ((*c + p.offset_sdr) * boost - p.offset_hdr).max(0.0);
                *c = srgb_eotf(pq_oetf(hdr * REFERENCE_WHITE_NITS / 10_000.0));
            }
        }
    }
}

/// SMPTE ST 2084 inverse EOTF: normalized luminance (1.0 = 10 000 cd/m²)
/// to a [0, 1] signal.
fn pq_oetf(y: f32) -> f32 {
    const M1: f32 = 2610.0 / 16384.0;
    const M2: f32 = 2523.0 / 4096.0 * 128.0;
    const C1: f32 = 3424.0 / 4096.0;
    const C2: f32 = 2413.0 / 4096.0 * 32.0;
    const C3: f32 = 2392.0 / 4096.0 * 32.0;
    let p = y.clamp(0.0, 1.0).powf(M1);
    ((C1 + C2 * p) / (1.0 + C3 * p)).powf(M2)
}

fn srgb_eotf(v: f32) -> f32 {
    if v <= 0.040_45 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gray(width: u16, height: u16, pixels: Vec<u8>) -> DecodedImage {
        DecodedImage {
            width,
            height,
            layout: PixelLayout::Gray,
            pixels,
        }
    }

    #[test]
    fn pq_reference_points() {
        // ST 2084: 0 -> 0, 10 000 cd/m² -> 1, 100 cd/m² ≈ 0.508.
        assert!(pq_oetf(0.0) < 1e-6);
        assert!((pq_oetf(1.0) - 1.0).abs() < 1e-5);
        assert!((pq_oetf(0.01) - 0.508).abs() < 0.002);
    }

    #[test]
    fn applies_the_specified_boost() {
        // Map value 255 = full boost 2^max, 0 = 2^min; no offsets.
        let g = GainMapApply::new(gray(2, 1, vec![0, 255]), 0.0, 2.0, 1.0, 0.0, 0.0).expect("ok");
        let mut rows = vec![[0.25; 3], [0.25; 3]];
        g.apply_rows(&mut rows, 0, 2, 1);
        let expect = |lin: f32| srgb_eotf(pq_oetf(lin * 203.0 / 10_000.0));
        assert!((rows[0][0] - expect(0.25)).abs() < 1e-6);
        assert!((rows[1][0] - expect(1.0)).abs() < 1e-6);
        // Brighter where the map says so, never negative or non-finite.
        assert!(rows[1][0] > rows[0][0]);
        assert!(rows.iter().flatten().all(|v| v.is_finite() && *v >= 0.0));
    }

    #[test]
    fn samples_smaller_maps_bilinearly() {
        let g = GainMapApply::new(gray(2, 1, vec![0, 255]), 0.0, 1.0, 1.0, 0.0, 0.0).expect("ok");
        // 4-pixel row over a 2-pixel map: centres at -0.25, 0.25, 0.75, 1.25.
        let s: Vec<f32> = (0..4).map(|x| g.sample(x, 0, 4, 1, 0)).collect();
        assert_eq!(s[0], 0.0);
        assert!((s[1] - 63.75).abs() < 1e-3 && (s[2] - 191.25).abs() < 1e-3);
        assert_eq!(s[3], 255.0);
    }

    #[test]
    fn rgb_boosts_are_independent() {
        let map = DecodedImage {
            width: 1,
            height: 1,
            layout: PixelLayout::Rgb,
            pixels: vec![0, 255, 255],
        };
        let p = GainCurve {
            min: 0.,
            max: 1.,
            gamma: 1.,
            offset_sdr: 0.,
            offset_hdr: 0.,
        };
        let g = GainMapApply::rgb(map, [p, p, GainCurve { max: 2., ..p }]).expect("RGB");
        let mut rows = [[0.25; 3]; 2];
        g.apply_rows(&mut rows, 0, 2, 1);
        for px in rows {
            for (c, lin) in px.iter().zip([0.25, 0.5, 1.0]) {
                assert!((*c - srgb_eotf(pq_oetf(lin * 203. / 10_000.))).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn rejects_invalid_maps() {
        let rgb = DecodedImage {
            width: 1,
            height: 1,
            layout: PixelLayout::Rgb,
            pixels: vec![0; 3],
        };
        assert!(GainMapApply::new(rgb, 0.0, 1.0, 1.0, 0.0, 0.0).is_err());
        assert!(GainMapApply::new(gray(1, 1, vec![0]), 1.0, 0.0, 1.0, 0.0, 0.0).is_err());
        assert!(GainMapApply::new(gray(1, 1, vec![0]), 0.0, 1.0, 0.0, 0.0, 0.0).is_err());
    }
}
