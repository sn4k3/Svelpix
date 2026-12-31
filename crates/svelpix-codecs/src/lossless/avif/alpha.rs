//! The alpha plane of an AVIF: a second, monochrome AV1 still (AVIF §4.1).
//!
//! rav1e has no lossless mode, so the plane is coded by `gamut-av1` and then
//! decoded again by `av1oxide`, which shares no code with it. A plane that
//! does not come back sample for sample is refused.
use gamut_av1::{Av1Color, Av1EncodeConfig, encode_still16};
use gamut_color::{BitDepth, ChromaSubsampling, Planar16};
use gamut_core::Dimensions;

use super::{Error, coding};

/// `auxC` type of an alpha plane, with its terminator.
pub(super) const URN: &[u8] = b"urn:mpeg:mpegB:cicp:systems:auxiliary:alpha\0";

/// Largest picture the lossless encoder writes: AV1 level 6.0.
pub const MAX_PIXELS: u64 = 35_651_584;

/// Decoded alpha samples at the depth they are coded in.
#[derive(Debug, PartialEq, Eq)]
pub struct Plane {
    pub depth: u8,
    pub samples: Vec<u16>,
}

impl Plane {
    pub(super) fn max(&self) -> u16 {
        (1 << self.depth) - 1
    }

    /// The samples on the 16-bit scale, rounding.
    pub fn to16(&self) -> impl Iterator<Item = u16> + '_ {
        let max = u32::from(self.max());
        self.samples
            .iter()
            .map(move |&v| ((u32::from(v) * 65535 + max / 2) / max) as u16)
    }
}

/// An alpha plane coded once and written into every quality trial of a copy.
#[derive(Debug)]
pub struct CodedAlpha {
    pub(super) dimensions: (u16, u16),
    pub(super) payload: Vec<u8>,
    pub(super) configuration: [u8; 4],
    pub(super) plane: Plane,
}

impl CodedAlpha {
    /// Code 8-bit alpha as the 10-bit full-range plane that matches the
    /// 10-bit colour image, losslessly.
    pub fn encode(alpha: &[u8], width: u16, height: u16) -> Result<Self, Error> {
        if !(1..=8192).contains(&width)
            || !(1..=8192).contains(&height)
            || u64::from(width) * u64::from(height) > MAX_PIXELS
        {
            return Err(Error::Resource(
                "AVIF transparency is limited to 35.6 megapixels and 8192 pixels a side",
            ));
        }
        if alpha.len() != usize::from(width) * usize::from(height) {
            return Err(super::INVALID);
        }
        // round(a * 1023 / 255), which rounds back to `a`.
        let samples: Vec<u16> = alpha
            .iter()
            .map(|&a| ((u32::from(a) * 1023 + 127) / 255) as u16)
            .collect();
        let error = |e: gamut_core::Error| Error::Encode(e.to_string());
        let planes = Planar16::from_planes_subsampled(
            Dimensions::new(width.into(), height.into()).map_err(error)?,
            ChromaSubsampling::Cs400,
            BitDepth::Ten,
            [samples, Vec::new(), Vec::new()],
        )
        .map_err(error)?;
        let still = encode_still16(
            &planes,
            &Av1EncodeConfig::lossless().with_color(Av1Color::monochrome()),
        )
        .map_err(error)?;
        let samples = planes.planes()[0].to_vec();
        let c = still.config;
        let configuration = [
            0x81,
            c.seq_profile << 5 | c.seq_level_idx_0,
            c.seq_tier_0 << 7
                | u8::from(c.high_bitdepth) << 6
                | u8::from(c.twelve_bit) << 5
                | u8::from(c.monochrome) << 4
                | c.chroma_subsampling_x << 3
                | c.chroma_subsampling_y << 2
                | c.chroma_sample_position,
            0,
        ];
        let coded = Self {
            dimensions: (width, height),
            payload: still.obus,
            configuration,
            plane: Plane { depth: 10, samples },
        };
        let header = coding::check_obus(&coded.payload)?;
        coding::check_alpha_header(&header, &coded.configuration, (width.into(), height.into()))?;
        if coding::decode_alpha_plane(&coded.payload, width.into(), height.into(), 10)?
            != coded.plane
        {
            return Err(Error::Encode(
                "the coded alpha plane does not decode to the source".into(),
            ));
        }
        Ok(coded)
    }

    /// What a decoded copy's alpha has to be, sample for sample, on the
    /// 16-bit scale.
    pub fn expected(&self) -> impl Iterator<Item = u16> + '_ {
        self.plane.to16()
    }
}

#[cfg(test)]
mod tests;
