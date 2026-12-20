use std::{
    sync::{
        Mutex, MutexGuard, TryLockError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use jxl_codec::{Channels, Color, ColorEncoding, EncodeOptions, Image, Quality, Samples};
use jxl_oxide::{AllocTracker, JxlImage, color::ColourEncoding, frame::Encoding};

use super::{Error, INVALID, Jxl};
use crate::{DecodedImage, PixelLayout, Rect, resize_interleaved};

// libjxl's safe wrapper uses a machine-sized pool. Serialize JPEG XL codec
// calls across batch, validation and preview. No guard is held between calls,
// so a worker can never wait on itself. Polling lets queued jobs cancel even
// while another thread is inside the native encoder.
static JPEG_XL: Mutex<()> = Mutex::new(());

fn enter(cancelled: &AtomicBool) -> Result<MutexGuard<'static, ()>, Error> {
    loop {
        if cancelled.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        match JPEG_XL.try_lock() {
            Ok(guard) => return Ok(guard),
            Err(TryLockError::Poisoned(poisoned)) => return Ok(poisoned.into_inner()),
            Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(10)),
        }
    }
}

#[derive(Debug)]
pub struct Raster {
    pub dimensions: (u32, u32),
    pub depth: u32,
    pub channels: Channels,
    pub samples: Vec<u16>,
    pub lossless: bool,
    pub original_icc: Option<Vec<u8>>,
    pub rendered_icc: Vec<u8>,
    encoding: Option<ColorEncoding>,
}

impl Jxl<'_> {
    pub fn decode(
        &self,
        budget: u64,
        cancelled: &AtomicBool,
        require_lossless: bool,
        source: bool,
    ) -> Result<Raster, Error> {
        let _guard = enter(cancelled)?;
        let (w, h) = self.dimensions;
        let pixels = u64::from(w) * u64::from(h);
        if pixels.saturating_mul(64) > budget {
            return Err(Error::Unsupported("JPEG XL working memory exceeds limit"));
        }
        let depth = self.header.metadata.bit_depth.bits_per_sample();
        let image = JxlImage::builder()
            .alloc_tracker(AllocTracker::with_limit(
                usize::try_from(budget / 2).unwrap_or(usize::MAX),
            ))
            .force_wide_buffers(depth == 16)
            .read(self.codestream.as_ref())
            .map_err(|e| Error::Decode(e.to_string()))?;
        if image.hdr_type().is_some() {
            return Err(Error::Hdr("HDR JPEG XL ICC profile"));
        }
        if !image.is_loading_done() {
            return Err(Error::Decode("incomplete JPEG XL stream".into()));
        }
        if image.num_loaded_frames() != 1 || image.num_loaded_keyframes() != 1 {
            return Err(Error::Unsupported("layered JPEG XL"));
        }
        let frame = image.frame(0).ok_or(INVALID)?;
        let toc = frame.toc();
        let end = image
            .frame_offset(0)
            .and_then(|offset| offset.checked_add(toc.bookmark()))
            .and_then(|offset| offset.checked_add(toc.total_byte_size()))
            .ok_or(INVALID)?;
        if end != self.codestream.len() {
            return Err(Error::Auxiliary("trailing bytes in JPEG XL codestream"));
        }
        let frame_info = frame.header();
        if source && frame_info.flags.patches() {
            return Err(Error::Unsupported("JPEG XL patches"));
        }
        let lossless =
            frame_info.encoding == Encoding::Modular && !self.header.metadata.xyb_encoded;
        if require_lossless && !lossless {
            return Err(Error::Unsupported(
                "lossy JPEG XL requires a scored profile",
            ));
        }
        if cancelled.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let channels = match (
            self.header.metadata.grayscale(),
            self.header.metadata.ec_info.is_empty(),
        ) {
            (true, true) => Channels::Gray,
            (true, false) => Channels::GrayAlpha,
            (false, true) => Channels::Rgb,
            (false, false) => Channels::Rgba,
        };
        let original_icc = image.original_icc().map(<[u8]>::to_vec);
        let rendered_icc = image.rendered_icc();
        if original_icc
            .as_ref()
            .is_some_and(|icc| *icc != rendered_icc)
        {
            return Err(Error::Color(
                "JPEG XL decoder could not render in the embedded colour profile",
            ));
        }
        let encoding = match &self.header.metadata.colour_encoding {
            ColourEncoding::Enum(color) if color.is_srgb() => {
                let mut encoding = ColorEncoding::srgb(channels.is_gray());
                encoding.rendering_intent = match color.rendering_intent {
                    jxl_oxide::RenderingIntent::Perceptual => {
                        jxl_codec::RenderingIntent::Perceptual
                    }
                    jxl_oxide::RenderingIntent::Relative => jxl_codec::RenderingIntent::Relative,
                    jxl_oxide::RenderingIntent::Saturation => {
                        jxl_codec::RenderingIntent::Saturation
                    }
                    jxl_oxide::RenderingIntent::Absolute => jxl_codec::RenderingIntent::Absolute,
                };
                Some(encoding)
            }
            _ => None,
        };
        let render = image
            .render_frame(0)
            .map_err(|e| Error::Decode(e.to_string()))?;
        let mut stream = render.stream();
        if (stream.width(), stream.height(), stream.channels()) != (w, h, channels.count()) {
            return Err(INVALID);
        }
        let len = pixels
            .checked_mul(u64::from(channels.count()))
            .and_then(|n| usize::try_from(n).ok())
            .ok_or(INVALID)?;
        let mut samples = vec![0u16; len];
        if lossless {
            // Recover full-depth integer values, rejecting out-of-range or
            // noninteger samples instead of clipping them into a false match.
            let mut floats = vec![0.0f32; len];
            if stream.write_to_buffer(&mut floats) != len {
                return Err(INVALID);
            }
            let max = ((1u32 << depth) - 1) as f32;
            for (dst, sample) in samples.iter_mut().zip(floats) {
                let scaled = sample * max;
                if !(0.0..=1.0).contains(&sample) || (scaled - scaled.round()).abs() > 0.008 {
                    return Err(Error::Unsupported(
                        "JPEG XL sample is outside the integer depth",
                    ));
                }
                *dst = (scaled.round() * (65535.0 / max)).round() as u16;
            }
        } else if stream.write_to_buffer(&mut samples) != len {
            return Err(INVALID);
        }
        Ok(Raster {
            dimensions: (w, h),
            depth,
            channels,
            samples,
            lossless,
            original_icc,
            rendered_icc,
            encoding,
        })
    }
}

pub(super) fn encode(
    raster: &Raster,
    distance: Option<f32>,
    cancelled: &AtomicBool,
    effort: Option<u8>,
) -> Result<Vec<u8>, Error> {
    let _guard = enter(cancelled)?;
    let color = match raster.encoding {
        Some(encoding) => Color::Encoding(encoding),
        None => Color::Icc(&raster.rendered_icc),
    };
    let (width, height) = raster.dimensions;
    let image = Image {
        width,
        height,
        channels: raster.channels,
        samples: Samples::U16(&raster.samples),
        bit_depth: jxl_codec::BitDepth::integer(raster.depth),
        color,
    };
    let options = EncodeOptions {
        effort: effort.map_or(if distance.is_none() { 9 } else { 7 }, |value| {
            u32::from(value.clamp(1, 10))
        }),
        quality: distance.map_or(Quality::Lossless, Quality::Distance),
        ..Default::default()
    };
    jxl_codec::encode(&image, &options).map_err(|e| Error::Encode(e.to_string()))
}

impl Raster {
    pub(super) fn from_samples(
        image: &crate::Samples,
        depth: u32,
        icc: Option<&[u8]>,
    ) -> Result<Self, Error> {
        let channels = match (image.channels, image.alpha) {
            (1, false) => Channels::Gray,
            (2, true) => Channels::GrayAlpha,
            (3, false) => Channels::Rgb,
            (4, true) => Channels::Rgba,
            _ => return Err(INVALID),
        };
        Ok(Self {
            dimensions: (image.width, image.height),
            depth,
            channels,
            samples: image.data.clone(),
            lossless: true,
            original_icc: None,
            rendered_icc: icc.unwrap_or_default().to_vec(),
            encoding: icc
                .is_none()
                .then(|| ColorEncoding::srgb(channels.is_gray())),
        })
    }

    pub fn into_samples(self) -> crate::Samples {
        crate::Samples {
            width: self.dimensions.0,
            height: self.dimensions.1,
            channels: self.channels.count() as usize,
            alpha: self.channels.has_alpha(),
            data: self.samples,
        }
    }

    /// Crop and resample (linear light, alpha-weighted), then round to the
    /// stored depth so a lossless encode keeps every sample.
    pub fn resized(&self, crop: Rect, width: u32, height: u32) -> Result<Raster, Error> {
        let channels = self.channels.count() as usize;
        let data = resize_interleaved(
            &self.samples,
            self.dimensions,
            channels,
            self.channels.has_alpha(),
            crop,
            (width, height),
        )
        .map_err(|e| Error::Encode(e.to_string()))?;
        let mut samples = crate::Samples {
            width,
            height,
            channels,
            alpha: self.channels.has_alpha(),
            data,
        };
        samples.quantize(self.depth);
        Ok(Raster {
            dimensions: (width, height),
            depth: self.depth,
            channels: self.channels,
            samples: samples.data,
            lossless: self.lossless,
            original_icc: self.original_icc.clone(),
            rendered_icc: self.rendered_icc.clone(),
            encoding: self.encoding,
        })
    }

    pub fn metric_image(&self) -> Result<DecodedImage, Error> {
        let width = u16::try_from(self.dimensions.0).map_err(|_| INVALID)?;
        let height = u16::try_from(self.dimensions.1).map_err(|_| INVALID)?;
        let channels = self.channels.count() as usize;
        let color = channels - usize::from(self.channels.has_alpha());
        Ok(DecodedImage {
            width,
            height,
            layout: if color == 1 {
                PixelLayout::Gray
            } else {
                PixelLayout::Rgb
            },
            pixels: self
                .samples
                .chunks_exact(channels)
                .flat_map(|pixel| {
                    pixel[..color]
                        .iter()
                        .map(|&x| ((u32::from(x) + 128) / 257) as u8)
                })
                .collect(),
        })
    }

    pub fn alpha_equal(&self, other: &Self) -> bool {
        self.channels == other.channels
            && (!self.channels.has_alpha() || {
                let channels = self.channels.count() as usize;
                self.samples
                    .iter()
                    .skip(channels - 1)
                    .step_by(channels)
                    .eq(other.samples.iter().skip(channels - 1).step_by(channels))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn waiting_for_jpeg_xl_can_be_cancelled() {
        let cancelled = AtomicBool::new(false);
        let held = enter(&cancelled).expect("guard");
        thread::scope(|scope| {
            let (send, receive) = std::sync::mpsc::channel();
            let flag = &cancelled;
            let waiter = scope.spawn(move || {
                send.send(matches!(enter(flag), Err(Error::Cancelled)))
                    .expect("result");
            });
            let while_busy = receive.recv_timeout(Duration::from_millis(30));
            cancelled.store(true, Ordering::Relaxed);
            let result = receive.recv_timeout(Duration::from_secs(2));
            drop(held);
            assert!(matches!(
                while_busy,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            ));
            assert_eq!(result, Ok(true));
            waiter.join().expect("cancelled waiter");
        });
        assert!(enter(&AtomicBool::new(false)).is_ok());
    }
}
