//! Sample and size checks shared by the conversion-only source decoders.

use image::{DynamicImage, ImageDecoder};

use super::Error;
use crate::Samples;

#[derive(Debug, Clone, Copy)]
pub struct Header {
    pub width: u32,
    pub height: u32,
    pub channels: usize,
    pub depth: u32,
}

impl Header {
    pub(crate) fn check(self, max_pixels: u64) -> Result<(), Error> {
        if self.width == 0 || self.height == 0 {
            return Err(Error::Invalid("empty raster"));
        }
        if self.width > u32::from(u16::MAX)
            || self.height > u32::from(u16::MAX)
            || self.pixels() > max_pixels
            || self.pixels() > isize::MAX as u64 / (self.channels as u64 * 2)
        {
            return Err(Error::Resource("source dimensions exceed the raster limit"));
        }
        Ok(())
    }

    pub(crate) fn pixels(self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }

    pub(crate) fn samples(self, data: Vec<u16>) -> Samples {
        Samples {
            width: self.width,
            height: self.height,
            channels: self.channels,
            alpha: matches!(self.channels, 2 | 4),
            data,
        }
    }
}

pub(crate) fn decode_error(error: image::ImageError) -> Error {
    Error::Decode(error.to_string())
}

pub(crate) fn decode(
    mut decoder: impl ImageDecoder,
    header: Header,
    max_alloc: u64,
) -> Result<Samples, Error> {
    if decoder.dimensions() != (header.width, header.height)
        || usize::from(decoder.color_type().channel_count()) != header.channels
    {
        return Err(Error::Decode(
            "decoder disagrees with checked header".into(),
        ));
    }
    if decoder.total_bytes() > max_alloc {
        return Err(Error::Resource("decoded raster exceeds the memory budget"));
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(header.width);
    limits.max_image_height = Some(header.height);
    limits.max_alloc = Some(max_alloc);
    decoder.set_limits(limits).map_err(decode_error)?;
    let image = DynamicImage::from_decoder(decoder).map_err(decode_error)?;
    let data = match image {
        DynamicImage::ImageLuma8(p) => expand(p.into_raw()),
        DynamicImage::ImageLumaA8(p) => expand(p.into_raw()),
        DynamicImage::ImageRgb8(p) => expand(p.into_raw()),
        DynamicImage::ImageRgba8(p) => expand(p.into_raw()),
        DynamicImage::ImageLuma16(p) => p.into_raw(),
        DynamicImage::ImageLumaA16(p) => p.into_raw(),
        DynamicImage::ImageRgb16(p) => p.into_raw(),
        DynamicImage::ImageRgba16(p) => p.into_raw(),
        _ => return Err(Error::Decode("unexpected raster sample type".into())),
    };
    Ok(header.samples(data))
}

fn expand(bytes: Vec<u8>) -> Vec<u16> {
    bytes.into_iter().map(|v| u16::from(v) * 257).collect()
}
