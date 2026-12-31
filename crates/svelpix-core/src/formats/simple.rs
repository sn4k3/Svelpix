//! Checked conversion-only sources with no portable metadata to carry.

use std::sync::atomic::{AtomicBool, Ordering};

use svelpix_codecs::lossless::{Error, Metadata, pnm, qoi, simple::Header, tga};

use super::{Decoded, Failure, Preview, not_enabled};
use crate::details::{Found, Text};
use crate::export::raster::failure;
use crate::inspect::{ImageFormat, Inspection};
use crate::policy::{OptimizationPolicy, ResourceLimits};
use crate::reason::ReasonCode;

pub(crate) const SUPPORTS_INSPECTION: bool = true;

/// The standard estimate covers the decoder buffers and full-range samples.
pub(crate) fn raster_memory(_format: ImageFormat, base: u64, _pixels: u64, _bytes: u64) -> u64 {
    base
}

enum Source<'a> {
    Tga(tga::Source<'a>),
    Qoi(qoi::Source<'a>),
    Pnm(pnm::Source<'a>),
}

impl<'a> Source<'a> {
    fn parse(
        format: ImageFormat,
        data: &'a [u8],
        limits: &ResourceLimits,
    ) -> Result<Self, Failure> {
        if data.len() as u64 > limits.max_file_bytes {
            return Err(failure(Error::Resource(
                "source exceeds the file size limit",
            )));
        }
        let max_pixels = limits.max_pixels;
        let source = match format {
            ImageFormat::Tga => Self::Tga(tga::Source::parse(data, max_pixels).map_err(failure)?),
            ImageFormat::Qoi => Self::Qoi(qoi::Source::parse(data, max_pixels).map_err(failure)?),
            ImageFormat::Pnm => Self::Pnm(pnm::Source::parse(data, max_pixels).map_err(
                |error| match error {
                    pnm::ParseError::Codec(error) => failure(error),
                    pnm::ParseError::MultipleImages => (
                        ReasonCode::MultipleImagesUnsupported,
                        "Netpbm contains more than one image".into(),
                    ),
                },
            )?),
            _ => return Err(not_enabled(format)),
        };
        let header = source.header();
        if Inspection::raster_memory(format, header.width, header.height, data.len() as u64)
            > limits.memory_budget_bytes
        {
            return Err(failure(Error::Resource(
                "source exceeds the working memory budget",
            )));
        }
        Ok(source)
    }

    fn header(&self) -> Header {
        match self {
            Self::Tga(source) => source.header(),
            Self::Qoi(source) => source.header(),
            Self::Pnm(source) => source.header(),
        }
    }

    fn decode(&self, budget: u64, cancel: &AtomicBool) -> Result<Decoded, Failure> {
        if cancel.load(Ordering::Relaxed) {
            return Err(failure(Error::Cancelled));
        }
        let result = match self {
            Self::Tga(source) => source.decode(budget),
            Self::Qoi(source) => source.decode(budget),
            Self::Pnm(source) => source.decode(budget),
        };
        if cancel.load(Ordering::Relaxed) {
            return Err(failure(Error::Cancelled));
        }
        // The TGA decoder expands the 5-bit color components onto an 8-bit
        // grid, which is also the precision to use for resampling.
        let depth = match self {
            Self::Tga(_) => 8,
            _ => self.header().depth,
        };
        Ok((result.map_err(failure)?, depth, Metadata::default(), None))
    }
}

/// A checked conversion source has dimensions and remains ineligible for Optimize.
pub(crate) fn inspect(format: ImageFormat, data: &[u8], policy: &OptimizationPolicy) -> Inspection {
    match Source::parse(format, data, &policy.limits) {
        Ok(source) => {
            let header = source.header();
            let mut inspection = Inspection::unsupported(
                format,
                data.len(),
                ReasonCode::UnsupportedFormat,
                format!("{} is a conversion source", format.name()),
            );
            inspection.dimensions = Some((header.width, header.height));
            inspection
        }
        Err((reason, detail)) => Inspection::unsupported(format, data.len(), reason, detail),
    }
}

/// Size in display order. TGA origins are normalized by the decoder.
pub(crate) fn dimensions(
    format: ImageFormat,
    data: &[u8],
) -> Result<(u32, u32, Option<u16>), Failure> {
    let source = Source::parse(format, data, &ResourceLimits::default())?;
    let header = source.header();
    Ok((header.width, header.height, None))
}

pub(crate) fn decode_source(
    format: ImageFormat,
    data: &[u8],
    _strip: bool,
    budget: u64,
    cancel: &AtomicBool,
) -> Result<Decoded, Failure> {
    if cancel.load(Ordering::Relaxed) {
        return Err(failure(Error::Cancelled));
    }
    // Conversion already inspected the source against the job's limits.
    let limits = ResourceLimits {
        max_file_bytes: budget,
        max_pixels: u64::MAX,
        memory_budget_bytes: budget,
    };
    Source::parse(format, data, &limits)?.decode(budget, cancel)
}

pub(crate) fn preview(
    format: ImageFormat,
    data: &[u8],
    limits: &ResourceLimits,
    cancel: &AtomicBool,
) -> Result<Preview, Failure> {
    if cancel.load(Ordering::Relaxed) {
        return Err(failure(Error::Cancelled));
    }
    let source = Source::parse(format, data, limits)?;
    let (samples, _, _, orientation) = source.decode(limits.memory_budget_bytes, cancel)?;
    Ok(Preview {
        samples,
        icc: None,
        orientation,
    })
}

pub(crate) fn details(format: ImageFormat, data: &[u8], found: &mut Found) -> Option<()> {
    let header = Source::parse(format, data, &ResourceLimits::default())
        .ok()?
        .header();
    found.size = Some((header.width, header.height));
    found.channels = Some(header.channels as u32);
    found.depth = Some(header.depth);
    found.alpha = Some(matches!(header.channels, 2 | 4));
    found.color = Some(if header.channels >= 3 {
        Text::Raw("RGB".into())
    } else {
        Text::Key("inspect-gray")
    });
    found.lossless = Some(true);
    Some(())
}
