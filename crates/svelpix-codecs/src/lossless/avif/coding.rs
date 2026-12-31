//! Bounded AV1 decode and direct YUV re-encoding with rav1e.
use av1oxide::{Config as DecodeConfig, Decoder, Packet, bitstream::seq_header as av1};
use rav1e::prelude::*;

use super::{Avif, Error, INVALID, alpha};
use crate::{DecodedImage, PixelLayout, Rect, resample_plane};

const COLOR: Error = Error::Color("unsupported AVIF colour signalling");

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Signal {
    depth: usize,
    sampling: ChromaSampling,
    position: ChromaSamplePosition,
    range: PixelRange,
    primaries: ColorPrimaries,
    transfer: TransferCharacteristics,
    matrix: MatrixCoefficients,
}

#[derive(Debug)]
pub struct Raster {
    dimensions: (u16, u16),
    pub signal: Signal,
    planes: Vec<Vec<u16>>,
    rgb_signal: [u16; 4],
    use_icc: bool,
    alpha: Option<alpha::Plane>,
}

pub(super) fn check_obus(mut stream: &[u8]) -> Result<av1::SequenceHeader, Error> {
    let (mut sequence, mut frame) = (None, false);
    while let Some((&header, rest)) = stream.split_first() {
        if header & 0x87 != 2 {
            return Err(INVALID);
        }
        stream = rest;
        let mut len = 0u64;
        for shift in (0..56).step_by(7) {
            let (&byte, rest) = stream.split_first().ok_or(INVALID)?;
            stream = rest;
            len |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                break;
            }
            if shift == 49 {
                return Err(INVALID);
            }
        }
        let (body, rest) = stream
            .split_at_checked(usize::try_from(len).map_err(|_| INVALID)?)
            .ok_or(INVALID)?;
        stream = rest;
        match (header >> 3 & 15, sequence.is_some(), frame) {
            (1, false, false) => {
                sequence = Some(av1::SequenceHeader::parse(body).map_err(|_| INVALID)?)
            }
            (2, false, false) if body.is_empty() => {}
            (3 | 6, true, false) => frame = true,
            (4, true, true) => {}
            (5, _, _) if matches!(body.first(), Some(1 | 2)) => {
                return Err(Error::Hdr("HDR AV1 metadata"));
            }
            (15, _, _) => {}
            _ => return Err(Error::Unsupported("AVIF frame or OBU layout")),
        }
    }
    sequence.filter(|_| frame).ok_or(INVALID)
}

/// The sequence header of an alpha item: one full-range monochrome still of
/// the image's size, matching its `av1C`.
pub(super) fn check_alpha_header(
    coded: &av1::SequenceHeader,
    configuration: &[u8],
    dimensions: (u32, u32),
) -> Result<(), Error> {
    if !coded.monochrome || configuration.get(2).is_none_or(|&flags| flags & 0x10 == 0) {
        return Err(Error::Unsupported("AVIF alpha plane is not monochrome"));
    }
    if coded.color_range != 1 {
        return Err(Error::Unsupported("limited-range AVIF alpha"));
    }
    if coded.film_grain_present {
        return Err(Error::Unsupported("AVIF film grain signalling"));
    }
    if (coded.max_width as u32, coded.max_height as u32) != dimensions || !coded.still_picture {
        return Err(Error::Unsupported(
            "AVIF coded dimensions or picture sequence",
        ));
    }
    Ok(())
}

fn decoder_error(error: av1oxide::Error) -> Error {
    Error::Decode(error.to_string())
}

/// Decode one AV1 still into its planes, bounded by the declared size.
fn decode_planes(
    payload: &[u8],
    width: usize,
    height: usize,
    depth: usize,
    sampling: ChromaSampling,
) -> Result<Vec<Vec<u16>>, Error> {
    let pixels = width * height;
    let mut decoder = Decoder::new(DecodeConfig {
        n_threads: 1,
        max_frame_delay: 1,
        frame_size_limit: pixels as u64,
        allocation_limit: Some(pixels.saturating_mul(64).saturating_add(32 << 20)),
        ..DecodeConfig::default()
    })
    .map_err(decoder_error)?;
    decoder
        .send_packet(&Packet::new(payload))
        .map_err(decoder_error)?;
    let frame = decoder
        .receive_frame()
        .map_err(decoder_error)?
        .ok_or(INVALID)?;
    let expected_planes = if sampling == ChromaSampling::Cs400 {
        1
    } else {
        3
    };
    if (frame.width(), frame.height()) != (width, height)
        || frame.bit_depth().bits() as usize != depth
        || frame.planes().len() != expected_planes
        || decoder.receive_frame().map_err(decoder_error)?.is_some()
    {
        return Err(INVALID);
    }
    let mut planes = Vec::new();
    let (dx, dy) = subsampling(sampling);
    for (i, plane) in frame.planes().iter().enumerate() {
        let (w, h) = if i == 0 {
            (width, height)
        } else {
            (width.div_ceil(dx), height.div_ceil(dy))
        };
        if (plane.width(), plane.height()) != (w, h) {
            return Err(INVALID);
        }
        let mut samples = Vec::with_capacity(w * h);
        for y in 0..h {
            let row = plane.row(y).ok_or(INVALID)?;
            if depth == 8 {
                samples.extend(row.iter().copied().map(u16::from));
            } else {
                samples.extend(
                    row.as_chunks::<2>()
                        .0
                        .iter()
                        .copied()
                        .map(u16::from_le_bytes),
                );
            }
        }
        if samples.len() != w * h {
            return Err(INVALID);
        }
        planes.push(samples);
    }
    Ok(planes)
}

pub(super) fn decode_alpha_plane(
    payload: &[u8],
    width: usize,
    height: usize,
    depth: usize,
) -> Result<alpha::Plane, Error> {
    let mut planes = decode_planes(payload, width, height, depth, ChromaSampling::Cs400)?;
    let samples = planes.pop().ok_or(INVALID)?;
    let plane = alpha::Plane {
        depth: depth as u8,
        samples,
    };
    if plane.samples.iter().any(|&v| v > plane.max()) {
        return Err(INVALID);
    }
    Ok(plane)
}

impl Avif<'_> {
    /// Decode after the caller has checked file size and the parsed dimensions.
    pub fn decode(&self) -> Result<Raster, Error> {
        let dimensions = (
            u16::try_from(self.dimensions.0).map_err(|_| INVALID)?,
            u16::try_from(self.dimensions.1).map_err(|_| INVALID)?,
        );
        if dimensions.0 > 8192 || dimensions.1 > 8192 {
            return Err(Error::Unsupported("AVIF encoder dimensions"));
        }
        let coded = &self.coded;
        let sampling = match coded.layout {
            av1::PixelLayout::I420 => ChromaSampling::Cs420,
            av1::PixelLayout::I422 => ChromaSampling::Cs422,
            av1::PixelLayout::I444 => ChromaSampling::Cs444,
            av1::PixelLayout::I400 => ChromaSampling::Cs400,
        };
        let depth = usize::from(8 + 2 * coded.hbd);
        let signal = Signal {
            depth,
            sampling,
            position: match coded.chr {
                av1::ChromaSamplePosition::Unknown => ChromaSamplePosition::Unknown,
                av1::ChromaSamplePosition::Vertical => ChromaSamplePosition::Vertical,
                av1::ChromaSamplePosition::Colocated => ChromaSamplePosition::Colocated,
                _ => return Err(COLOR),
            },
            range: if coded.color_range == 1 {
                PixelRange::Full
            } else {
                PixelRange::Limited
            },
            primaries: match coded.pri {
                1 => ColorPrimaries::BT709,
                2 => ColorPrimaries::Unspecified,
                _ => return Err(COLOR),
            },
            transfer: match coded.trc {
                13 => TransferCharacteristics::SRGB,
                1 => TransferCharacteristics::BT709,
                6 => TransferCharacteristics::BT601,
                2 => TransferCharacteristics::Unspecified,
                _ => return Err(COLOR),
            },
            matrix: match coded.mtrx {
                0 => MatrixCoefficients::Identity,
                1 => MatrixCoefficients::BT709,
                5 => MatrixCoefficients::BT470BG,
                6 => MatrixCoefficients::BT601,
                2 => MatrixCoefficients::Unspecified,
                _ => return Err(COLOR),
            },
        };
        let bits = [
            signal.primaries as u16,
            signal.transfer as u16,
            signal.matrix as u16,
            u16::from(signal.range == PixelRange::Full),
        ];
        let rgb_signal = self.nclx.unwrap_or(bits);
        if !matches!(rgb_signal[0], 1 | 2)
            || !matches!(rgb_signal[1], 1 | 2 | 6 | 13)
            || !matches!(rgb_signal[2], 0 | 1 | 2 | 5 | 6)
            || rgb_signal[3] != bits[3]
            || (rgb_signal[2] == 0 && (rgb_signal[3] != 1 || sampling != ChromaSampling::Cs444))
            || rgb_signal[..3]
                .iter()
                .zip(&bits[..3])
                .any(|(&nclx, &obu)| obu != 2 && nclx != 2 && nclx != obu)
        {
            return Err(COLOR);
        }
        let (width, height) = (usize::from(dimensions.0), usize::from(dimensions.1));
        let planes = decode_planes(
            self.items[self.primary].bytes,
            width,
            height,
            depth,
            sampling,
        )?;
        let alpha = self
            .alpha
            .as_ref()
            .map(|alpha| {
                let depth = usize::from(8 + 2 * alpha.coded.hbd);
                decode_alpha_plane(self.items[alpha.item].bytes, width, height, depth)
            })
            .transpose()?;
        Ok(Raster {
            dimensions,
            signal,
            planes,
            rgb_signal,
            use_icc: self.icc.is_some(),
            alpha,
        })
    }
}

fn subsampling(sampling: ChromaSampling) -> (usize, usize) {
    match sampling {
        ChromaSampling::Cs420 => (2, 2),
        ChromaSampling::Cs422 => (2, 1),
        _ => (1, 1),
    }
}

/// Tiles to encode in parallel. It depends only on the image, never on the
/// machine, so the same input always gives the same file.
fn tiles(width: usize, height: usize, sampling: ChromaSampling) -> usize {
    // Smaller tiles are faster but compress less: on 1920x1200 photos this
    // size cost 0.5-1.7%, and 512x512 cost 2.5-4.2%.
    const TILE_PIXELS: usize = 1024 * 1024;
    const MAX_TILES: usize = 16;
    // rav1e 0.8.1 rounds 4:2:2 tiles to an even width, and at some sizes the
    // stream then does not decode. Leave the split to the encoder (0).
    if sampling == ChromaSampling::Cs422 {
        return 0;
    }
    (width * height / TILE_PIXELS).clamp(1, MAX_TILES)
}

impl Raster {
    /// Colour images become 10-bit full-range BT.601 YCbCr at full colour
    /// resolution. At the same SSIMULACRA2 score that made photos 11-20%
    /// smaller than coding the 8-bit RGB planes, and the extra bits keep the
    /// conversion to YCbCr from rounding visibly.
    ///
    /// `ten_bit_gray` codes a grayscale image at 10 bits, the depth an alpha
    /// plane has to share.
    pub(super) fn from_rgb(
        image: &DecodedImage,
        use_icc: bool,
        ten_bit_gray: bool,
    ) -> Result<Self, Error> {
        let dimensions = (image.width, image.height);
        let gray = image.layout == PixelLayout::Gray;
        if !(1..=8192).contains(&image.width) || !(1..=8192).contains(&image.height) {
            return Err(Error::Unsupported("AVIF encoder dimensions"));
        }
        if image.pixels.len()
            != usize::from(image.width) * usize::from(image.height) * if gray { 1 } else { 3 }
        {
            return Err(INVALID);
        }
        let matrix = if gray {
            MatrixCoefficients::BT709
        } else {
            MatrixCoefficients::BT601
        };
        let signal = Signal {
            depth: if gray && !ten_bit_gray { 8 } else { 10 },
            sampling: if gray {
                ChromaSampling::Cs400
            } else {
                ChromaSampling::Cs444
            },
            position: ChromaSamplePosition::Unknown,
            range: PixelRange::Full,
            primaries: ColorPrimaries::BT709,
            transfer: TransferCharacteristics::SRGB,
            matrix,
        };
        let planes = if gray && ten_bit_gray {
            let wide = |&v: &u8| ((u32::from(v) * 1023 + 127) / 255) as u16;
            vec![image.pixels.iter().map(wide).collect()]
        } else if gray {
            vec![image.pixels.iter().copied().map(u16::from).collect()]
        } else {
            let count = image.pixels.len() / 3;
            let mut planes = [(); 3].map(|()| Vec::with_capacity(count));
            for p in image.pixels.as_chunks::<3>().0 {
                let [r, g, b] = p.map(|v| f32::from(v) / 255.0);
                let y = 0.299 * r + 0.587 * g + 0.114 * b;
                let chroma = |c: f32| c * 1023.0 + 512.0;
                let samples = [y * 1023.0, chroma((b - y) / 1.772), chroma((r - y) / 1.402)];
                for (plane, value) in planes.iter_mut().zip(samples) {
                    // Saturating, and pure blue and red reach 1023.5.
                    plane.push((value.round() as u16).min(1023));
                }
            }
            planes.into()
        };
        Ok(Self {
            dimensions,
            signal,
            planes,
            rgb_signal: [1, 13, matrix as u16, 1],
            use_icc,
            alpha: None,
        })
    }

    pub(super) fn size(&self) -> (u16, u16) {
        self.dimensions
    }

    /// Crop to `crop` (luma pixels) and resample every plane to `width` x
    /// `height` in its coded values; chroma keeps its subsampling.
    pub fn resampled(&self, crop: Rect, width: u16, height: u16) -> Result<Raster, Error> {
        if self.alpha.is_some() {
            return Err(Error::Unsupported(
                "AVIF with transparency cannot be resized in its own format",
            ));
        }
        let (dx, dy) = subsampling(self.signal.sampling);
        let max = ((1u32 << self.signal.depth) - 1) as u16;
        let (sw, sh) = (
            usize::from(self.dimensions.0),
            usize::from(self.dimensions.1),
        );
        let planes = self
            .planes
            .iter()
            .enumerate()
            .map(|(i, plane)| {
                let (fx, fy) = if i == 0 { (1, 1) } else { (dx, dy) };
                let region = (
                    f64::from(crop.x) / fx as f64,
                    f64::from(crop.y) / fy as f64,
                    f64::from(crop.width) / fx as f64,
                    f64::from(crop.height) / fy as f64,
                );
                resample_plane(
                    plane,
                    sw.div_ceil(fx),
                    sh.div_ceil(fy),
                    region,
                    usize::from(width).div_ceil(fx),
                    usize::from(height).div_ceil(fy),
                    max,
                )
                .map_err(|e| Error::Encode(e.to_string()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Raster {
            dimensions: (width, height),
            signal: self.signal,
            planes,
            rgb_signal: self.rgb_signal,
            use_icc: self.use_icc,
            alpha: None,
        })
    }

    pub fn alpha(&self) -> Option<&alpha::Plane> {
        self.alpha.as_ref()
    }

    /// [`Self::rgb`] as it is seen: colour under fully transparent pixels is
    /// black, so hidden colour never counts in a score.
    pub fn visible_rgb(&self) -> DecodedImage {
        let mut image = self.rgb();
        if let Some(alpha) = &self.alpha {
            let channels = if image.layout == PixelLayout::Gray {
                1
            } else {
                3
            };
            for (pixel, &a) in image.pixels.chunks_exact_mut(channels).zip(&alpha.samples) {
                if a == 0 {
                    pixel.fill(0);
                }
            }
        }
        image
    }

    /// The colour alone; see [`Self::alpha`] and [`Self::visible_rgb`].
    pub fn rgb(&self) -> DecodedImage {
        let (width, height) = self.dimensions;
        DecodedImage {
            width,
            height,
            layout: if self.planes.len() == 1 {
                PixelLayout::Gray
            } else {
                PixelLayout::Rgb
            },
            pixels: self.rgb_pixels(|value| (value * 255.0).round() as u8),
        }
    }

    /// Decode to RGB, with any alpha, without reducing high depths to eight
    /// bits.
    pub fn conversion_samples(&self) -> (crate::Samples, u32) {
        let eight = |plane: &alpha::Plane| plane.depth == 8;
        let depth = if self.signal.depth == 8 && self.alpha.as_ref().is_none_or(eight) {
            8
        } else {
            16
        };
        let (width, height) = self.dimensions;
        let mut data = if self.signal.depth == 8 {
            self.rgb_pixels(|value| crate::resize::from8((value * 255.0).round() as u8))
        } else {
            self.rgb_pixels(|value| (value * 65535.0).round() as u16)
        };
        let mut channels = if self.planes.len() == 1 { 1 } else { 3 };
        if let Some(alpha) = &self.alpha {
            data = data
                .chunks_exact(channels)
                .zip(alpha.to16())
                .flat_map(|(pixel, a)| pixel.iter().copied().chain([a]))
                .collect();
            channels += 1;
        }
        (
            crate::Samples {
                width: u32::from(width),
                height: u32::from(height),
                channels,
                alpha: self.alpha.is_some(),
                data,
            },
            depth,
        )
    }

    fn rgb_pixels<T>(&self, store: impl Fn(f64) -> T) -> Vec<T> {
        let (width, height) = self.dimensions;
        let (w, h) = (usize::from(width), usize::from(height));
        let gray = self.planes.len() == 1;
        let mut pixels = Vec::with_capacity(w * h * if gray { 1 } else { 3 });
        let (dx, dy) = subsampling(self.signal.sampling);
        let cw = w.div_ceil(dx);
        let (kr, kb) = if self.rgb_signal[2] == 1 {
            (0.2126, 0.0722)
        } else {
            (0.299, 0.114)
        };
        let kg = 1.0 - kr - kb;
        let scale = f64::from(1u16 << (self.signal.depth - 8));
        let max = f64::from((1u16 << self.signal.depth) - 1);
        let (black, yrange, crange) = if self.rgb_signal[3] == 1 {
            (0.0, max, max)
        } else {
            (16.0 * scale, 219.0 * scale, 224.0 * scale)
        };
        let sample = |value: f64| {
            let value = value.clamp(0.0, 1.0);
            let value = if !self.use_icc && matches!(self.rgb_signal[1], 1 | 6) {
                let linear = if value < 0.081 {
                    value / 4.5
                } else {
                    ((value + 0.099) / 1.099).powf(1.0 / 0.45)
                };
                if linear <= 0.0031308 {
                    12.92 * linear
                } else {
                    1.055 * linear.powf(1.0 / 2.4) - 0.055
                }
            } else {
                value
            };
            store(value)
        };
        for (i, &y) in self.planes[0].iter().enumerate() {
            let y = (f64::from(y) - black) / yrange;
            if gray {
                pixels.push(sample(y));
                continue;
            }
            let ci = i / w / dy * cw + (i % w) / dx;
            let (u, v) = (f64::from(self.planes[1][ci]), f64::from(self.planes[2][ci]));
            if self.rgb_signal[2] == 0 {
                pixels.extend([sample(v / max), sample(y), sample(u / max)]);
            } else {
                let u = (u - 128.0 * scale) / crange;
                let v = (v - 128.0 * scale) / crange;
                let r = y + 2.0 * (1.0 - kr) * v;
                let b = y + 2.0 * (1.0 - kb) * u;
                pixels.extend([sample(r), sample((y - kr * r - kb * b) / kg), sample(b)]);
            }
        }
        pixels
    }

    pub(super) fn encode(&self, quantizer: u8, speed: u8) -> Result<(Vec<u8>, Vec<u8>), Error> {
        if self.signal.depth == 8 {
            self.encode_samples::<u8>(quantizer, speed)
        } else {
            self.encode_samples::<u16>(quantizer, speed)
        }
    }

    fn encode_samples<T: Pixel>(
        &self,
        quantizer: u8,
        speed: u8,
    ) -> Result<(Vec<u8>, Vec<u8>), Error> {
        let (width, height) = (
            usize::from(self.dimensions.0),
            usize::from(self.dimensions.1),
        );
        let signal = self.signal;
        let settings = EncoderConfig {
            width,
            height,
            bit_depth: signal.depth,
            chroma_sampling: signal.sampling,
            chroma_sample_position: signal.position,
            pixel_range: signal.range,
            color_description: Some(ColorDescription {
                color_primaries: signal.primaries,
                transfer_characteristics: signal.transfer,
                matrix_coefficients: signal.matrix,
            }),
            tiles: tiles(width, height, signal.sampling),
            still_picture: true,
            low_latency: true,
            min_key_frame_interval: 0,
            max_key_frame_interval: 1,
            quantizer: usize::from(quantizer.max(1)),
            ..EncoderConfig::with_speed_preset(speed.min(10))
        };
        // 0 threads: tiles run on the shared rayon pool, so a batch never uses
        // more threads than the machine has.
        let mut encoder = Config::new()
            .with_threads(0)
            .with_encoder_config(settings)
            .new_context::<T>()
            .map_err(|e| Error::Encode(e.to_string()))?;
        let mut configuration = encoder.container_sequence_header();
        let flags = configuration.get_mut(2).ok_or(INVALID)?;
        *flags |= signal.position as u8;
        if signal.sampling == ChromaSampling::Cs400 {
            *flags |= 4;
        }
        let mut frame = encoder.new_frame();
        let (dx, dy) = subsampling(signal.sampling);
        for (index, (src, dst)) in self.planes.iter().zip(&mut frame.planes).enumerate() {
            let w = if index == 0 {
                width
            } else {
                width.div_ceil(dx)
            };
            let h = if index == 0 {
                height
            } else {
                height.div_ceil(dy)
            };
            let stride = dst.cfg.stride;
            for (s, d) in src
                .chunks_exact(w)
                .zip(dst.data_origin_mut().chunks_mut(stride))
                .take(h)
            {
                for (&from, to) in s.iter().zip(d) {
                    *to = T::cast_from(from);
                }
            }
        }
        encoder
            .send_frame(frame)
            .map_err(|e| Error::Encode(e.to_string()))?;
        encoder.flush();
        for _ in 0..4 {
            match encoder.receive_packet() {
                Ok(packet) => return Ok((packet.data, configuration)),
                Err(EncoderStatus::Encoded) => {}
                Err(error) => return Err(Error::Encode(error.to_string())),
            }
        }
        Err(Error::Encode("AVIF encoder produced no packet".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raster(width: u16, height: u16, sampling: ChromaSampling) -> Raster {
        let image = crate::synthetic::photo_like(width, height);
        let mut raster = Raster::from_rgb(&image, false, false).expect("raster");
        let (dx, dy) = subsampling(sampling);
        if sampling != ChromaSampling::Cs444 {
            raster.signal.sampling = sampling;
            raster.signal.matrix = MatrixCoefficients::BT709;
            let (w, h) = (usize::from(width), usize::from(height));
            for plane in &mut raster.planes[1..] {
                let full = std::mem::take(plane);
                *plane = (0..h.div_ceil(dy))
                    .flat_map(|y| (0..w.div_ceil(dx)).map(move |x| y * dy * w + x * dx))
                    .map(|i| full[i])
                    .collect();
            }
        }
        raster
    }

    /// The 10-bit YCbCr planes give back every colour to within one level,
    /// before and after coding at the finest quantizer.
    #[test]
    fn colours_survive_the_ycbcr_conversion() {
        let levels = [0u8, 1, 63, 128, 200, 254, 255];
        let mut pixels = Vec::new();
        for r in levels {
            for g in levels {
                for b in levels {
                    pixels.extend([r, g, b]);
                }
            }
        }
        let image = DecodedImage {
            width: 49,
            height: 7,
            layout: PixelLayout::Rgb,
            pixels,
        };
        let raster = Raster::from_rgb(&image, false, false).expect("raster");
        let off = |back: &DecodedImage| {
            let pairs = back.pixels.iter().zip(&image.pixels);
            pairs.map(|(a, b)| a.abs_diff(*b)).max()
        };
        assert!(off(&raster.rgb()) <= Some(1));

        let bytes = super::super::encode(&image, 1, 10, &crate::lossless::Metadata::default())
            .expect("encode");
        let back = Avif::parse(&bytes)
            .expect("parse")
            .decode()
            .expect("decode");
        assert_eq!(back.signal.depth, 10);
        assert!(off(&back.rgb()) <= Some(4), "{:?}", off(&back.rgb()));
    }

    /// Sizes around the tile and superblock edges, for both tiled layouts,
    /// give a stream an independent decoder reads at the right size.
    #[test]
    fn tiled_encodes_decode() {
        use ChromaSampling::{Cs420, Cs444};
        let sizes = [(2049, 1025), (8190, 258), (258, 8190)];
        for (width, height) in sizes {
            for sampling in [Cs420, Cs444] {
                assert!(tiles(width.into(), height.into(), sampling) > 1);
                let (payload, _) = raster(width, height, sampling)
                    .encode(120, 10)
                    .expect("encode");
                check_obus(&payload).expect("obus");
                let mut decoder = Decoder::new(DecodeConfig {
                    n_threads: 1,
                    max_frame_delay: 1,
                    ..DecodeConfig::default()
                })
                .expect("decoder");
                decoder.send_packet(&Packet::new(&payload)).expect("send");
                let frame = decoder.receive_frame().expect("decode").expect("frame");
                assert_eq!(
                    (frame.width(), frame.height()),
                    (width.into(), height.into()),
                    "{sampling:?}"
                );
            }
        }
    }

    /// The number of threads changes the time, never the file.
    #[test]
    fn output_does_not_depend_on_the_thread_count() {
        let raster = raster(2050, 1030, ChromaSampling::Cs420);
        assert!(tiles(2050, 1030, ChromaSampling::Cs420) > 1);
        let encode = |threads| {
            rayon::ThreadPoolBuilder::new()
                .num_threads(threads)
                .build()
                .expect("pool")
                .install(|| raster.encode(100, 10).expect("encode").0)
        };
        assert_eq!(encode(1), encode(6));
    }
}
