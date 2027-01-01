//! Conversion between animated GIF, WebP and PNG. Verify the composited
//! canvases and displayed timing independently of the encoders.

use std::sync::atomic::{AtomicBool, Ordering};

use svelpix_codecs::lossless::animation::{
    self, Canvas, PIXEL_LIMIT, Plays, SEARCH_PIXEL_LIMIT, Timed, WebpFrames,
};
use svelpix_codecs::lossless::gif::Gif;
use svelpix_codecs::lossless::png::{self, Apng, Png};
use svelpix_codecs::lossless::webp::AnimatedWebp;
use svelpix_codecs::lossless::{Error, Metadata};
use svelpix_codecs::resize::{from8, to8};
use svelpix_codecs::{ColorProfile, Samples, Score, score_rgba16};

use super::super::raster::{
    Encoded, Failure, failure, lossless, metric, profile, reference, search_range, single, visible,
};
use super::super::{ExportFormat, ExportOptions, Exported, check, plan_geometry};
use super::{EXIF, custom_range, declared_icc};
use crate::inspect::ImageFormat;
use crate::optimize::{CheckStatus, ValidationReport};
use crate::policy::OptimizationPolicy;
use crate::reason::ReasonCode as R;
use crate::search::QualitySearch;

pub(super) fn is_animated(format: ImageFormat, data: &[u8]) -> Result<bool, Failure> {
    Ok(match format {
        ImageFormat::Gif => {
            Gif::parse(data)
                .and_then(Gif::frame_count)
                .map_err(failure)?
                > 1
        }
        ImageFormat::Webp => animation::is_animated_webp(data),
        ImageFormat::Png => matches!(Png::parse(data), Err(Error::Unsupported("animated PNG"))),
        _ => false,
    })
}

pub(super) fn check_apng_default(data: &[u8]) -> Result<(), Failure> {
    if is_animated(ImageFormat::Png, data)?
        && Apng::parse(data).map_err(failure)?.has_hidden_default()
    {
        return Err(failure(Error::Unsupported(
            "APNG has a hidden default image",
        )));
    }
    Ok(())
}

pub(super) fn has_lossy_webp_frames(data: &[u8]) -> bool {
    AnimatedWebp::parse(data).is_ok_and(|webp| webp.frames.iter().any(|frame| !frame.lossless))
}

enum Reader<'a> {
    Gif(Gif<'a>),
    Webp(&'a [u8]),
    Apng(Apng<'a>),
}

struct Source<'a> {
    reader: Reader<'a>,
    format: ImageFormat,
    target: ExportFormat,
    size: (u16, u16),
    frames: usize,
    plays: u32,
    metadata: Metadata,
    color: Option<ColorProfile>,
    background: Option<[u8; 3]>,
    budget: u64,
    work: u64,
}

struct Frame {
    canvas: Canvas,
    // Keep the full-precision reference only if its samples are off the 8-bit grid.
    high: Option<Vec<u16>>,
}

impl Timed for Frame {
    fn duration(&self) -> u32 {
        self.canvas.duration
    }
}

impl Frame {
    fn from_8bit(canvas: Canvas) -> Self {
        Self { canvas, high: None }
    }

    fn exact(&self, copy: &Canvas) -> bool {
        self.high.is_none() && animation::same_shown(&self.canvas.rgba, &copy.rgba)
    }

    fn alpha(&self) -> impl Iterator<Item = u16> + '_ {
        self.canvas
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .map(|(i, pixel)| {
                self.high
                    .as_ref()
                    .map_or_else(|| from8(pixel[3]), |data| data[i * 4 + 3])
            })
    }

    fn score(
        &self,
        copy: &Canvas,
        size: (u32, u32),
        color: Option<&ColorProfile>,
    ) -> Result<Score, Failure> {
        if let Some(high) = &self.high {
            return score_rgba16(size, high, &copy.rgba, color).map_err(metric);
        }
        let (a, b) = (samples(&self.canvas, size), samples(copy, size));
        reference(&visible(&a)?, color)?
            .score(&visible(&b)?)
            .map_err(metric)
    }
}

/// Accumulate fractions of a target unit in fixed point. Rounding the running
/// total and taking its difference avoids accumulating a per-frame error.
#[derive(Default)]
struct Timing {
    total: u128,
    rounded: u128,
}

impl Timing {
    fn duration(&mut self, num: u16, den: u16, unit: u32) -> u32 {
        let ms = u32::from(num) * 1000;
        let den = u32::from(den);
        let divisor = u128::from(den * unit);
        self.total += ((u128::from(ms) << 64) + divisor / 2) / divisor;
        // The extra half-unit rounds ties up. Allow for the sub-nanosecond
        // accumulated fixed-point error at a tie (frames are limited by work).
        let next = (self.total + (1 << 63) + (1 << 30)) >> 64;
        let rounded = (next - self.rounded) as u32 * unit;
        self.rounded = next;
        if ms > den * 10 {
            rounded.max(10 + unit)
        } else {
            rounded.min(10)
        }
    }
}

impl<'a> Source<'a> {
    fn new(
        format: ImageFormat,
        data: &'a [u8],
        options: &ExportOptions,
        policy: &OptimizationPolicy,
    ) -> Result<Self, Failure> {
        let target = options.format;
        let budget = policy.limits.memory_budget_bytes;
        let strip = policy.strip_metadata;
        let (reader, (w, h), frames, plays, mut metadata) = match format {
            ImageFormat::Gif => {
                let gif = Gif::parse(data).map_err(failure)?;
                let xmp = if strip {
                    None
                } else {
                    gif.xmp().map_err(failure)?.map(<[u8]>::to_vec)
                };
                let plays = if target == ExportFormat::Png {
                    gif.play_count().map_err(failure)?
                } else {
                    play_count(gif.plays().map_err(failure)?)
                };
                (
                    Reader::Gif(gif),
                    (u32::from(gif.width), u32::from(gif.height)),
                    gif.frame_count().map_err(failure)?,
                    plays,
                    Metadata {
                        xmp,
                        ..Metadata::default()
                    },
                )
            }
            ImageFormat::Webp => {
                if target == ExportFormat::Png {
                    AnimatedWebp::parse(data).map_err(failure)?;
                }
                let probe = WebpFrames::new(data, budget).map_err(failure)?;
                (
                    Reader::Webp(data),
                    (probe.width, probe.height),
                    probe.frames as usize,
                    play_count(probe.plays),
                    probe.metadata,
                )
            }
            ImageFormat::Png => {
                let png = Apng::parse(data).map_err(failure)?;
                if png.has_hidden_default() {
                    return Err(failure(Error::Unsupported(
                        "APNG has a hidden default image",
                    )));
                }
                let metadata = png
                    .conversion_metadata(strip, budget / 16)
                    .map_err(failure)?;
                let fields = (png.dimensions, png.frames as usize, png.plays);
                (Reader::Apng(png), fields.0, fields.1, fields.2, metadata)
            }
            _ => {
                return Err((
                    R::UnsupportedOperation,
                    "unsupported animation source".into(),
                ));
            }
        };
        let (Ok(width), Ok(height)) = (u16::try_from(w), u16::try_from(h)) else {
            return Err((
                R::ResourceLimit,
                format!("canvas too large for {}", target.id()),
            ));
        };
        if !plan_geometry(width, height, None, options).is_unchanged(width, height) {
            return Err((
                R::UnsupportedOperation,
                "animations are converted at their own size".into(),
            ));
        }
        let work = (frames as u64).saturating_mul(u64::from(w) * u64::from(h));
        if work > PIXEL_LIMIT {
            return Err((
                R::ResourceLimit,
                format!("{frames} frames of {w}x{h} exceed the animation limit"),
            ));
        }
        if strip {
            metadata.exif = None;
            metadata.xmp = None;
        } else if target != ExportFormat::Gif
            && let Some(exif) = &mut metadata.exif
            && exif.starts_with(EXIF)
        {
            exif.drain(..EXIF.len());
        }
        if format == ImageFormat::Png {
            metadata.icc = metadata.icc.map(declared_icc);
        }
        let background = options.background;
        let color = match target {
            ExportFormat::Gif | ExportFormat::Webp => profile(metadata.icc.as_deref())?,
            _ if background.is_some() => profile(metadata.icc.as_deref())?,
            _ => None,
        };
        if target == ExportFormat::Gif {
            if plays > u32::from(u16::MAX) + 1 {
                return Err(failure(Error::Unsupported(
                    "play count exceeds the GIF range",
                )));
            }
            if metadata.exif.is_some() {
                return Err((
                    R::UnsupportedMetadataLayout,
                    "GIF cannot carry EXIF; remove metadata to convert".into(),
                ));
            }
            if color
                .as_ref()
                .is_some_and(|p| p.is_gray() || !p.is_srgb_equivalent())
            {
                return Err((
                    R::UnsupportedColorProfile,
                    "GIF has no colour profile to keep this animation's colours".into(),
                ));
            }
            metadata.icc = None;
        } else if target == ExportFormat::Webp {
            if plays > u32::from(u16::MAX) {
                return Err(failure(Error::Unsupported(
                    "play count exceeds the WebP range",
                )));
            }
            if color.as_ref().is_some_and(ColorProfile::is_gray)
                && !(background.is_some()
                    && matches!(&reader, Reader::Apng(png) if png.is_grayscale()))
            {
                return Err((
                    R::UnsupportedColorProfile,
                    "webp requires an RGB ICC profile".into(),
                ));
            }
        }
        if background.is_some() && color.as_ref().is_some_and(|p| !p.is_srgb_equivalent()) {
            metadata.icc = None;
        }
        Ok(Self {
            reader,
            format,
            target,
            size: (width, height),
            frames,
            plays,
            metadata,
            color,
            background,
            budget,
            work,
        })
    }

    fn size32(&self) -> (u32, u32) {
        (u32::from(self.size.0), u32::from(self.size.1))
    }

    fn is_apng(&self) -> bool {
        self.format == ImageFormat::Png
    }

    fn read(&self) -> Result<impl Iterator<Item = Result<Frame, Error>> + '_, Error> {
        let frames: Box<dyn Iterator<Item = Result<Frame, Error>> + '_> = match &self.reader {
            Reader::Gif(gif) => {
                Box::new(gif.canvases(self.budget)?.map(|f| f.map(Frame::from_8bit)))
            }
            Reader::Webp(data) => {
                Box::new(WebpFrames::new(data, self.budget)?.map(|f| f.map(Frame::from_8bit)))
            }
            Reader::Apng(png) => {
                let unit = if self.target == ExportFormat::Gif {
                    10
                } else {
                    1
                };
                let mut timing = Timing::default();
                Box::new(png.canvases(self.budget)?.map(move |frame| {
                    let frame = frame?;
                    let duration = timing.duration(frame.delay_num, frame.delay_den, unit);
                    let rgba = frame.rgba.iter().map(|&v| to8(v)).collect();
                    let high = frame
                        .rgba
                        .iter()
                        .any(|v| v % 257 != 0)
                        .then_some(frame.rgba);
                    Ok(Frame {
                        canvas: Canvas { rgba, duration },
                        high,
                    })
                }))
            }
        };
        Ok(frames.map(|frame| self.prepare(frame?)))
    }

    fn prepare(&self, mut frame: Frame) -> Result<Frame, Error> {
        let transparent = frame.alpha().any(|a| a != u16::MAX);
        let changing_profile = self.color.as_ref().is_some_and(|p| !p.is_srgb_equivalent());
        if let Some(background) = self.background {
            if self.format == ImageFormat::Gif {
                for pixel in frame.canvas.rgba.as_chunks_mut::<4>().0 {
                    if pixel[3] == 0 {
                        *pixel = [background[0], background[1], background[2], 255];
                    }
                }
            } else if transparent || changing_profile {
                let inexact = frame.high.is_some();
                let (width, height) = self.size32();
                let mut image = Samples {
                    width,
                    height,
                    channels: 4,
                    alpha: true,
                    data: frame
                        .high
                        .take()
                        .unwrap_or_else(|| frame.canvas.rgba.iter().copied().map(from8).collect()),
                };
                if self.color.as_ref().is_some_and(ColorProfile::is_gray)
                    && matches!(&self.reader, Reader::Apng(png) if png.is_grayscale())
                {
                    image.channels = 2;
                    image.data = image
                        .data
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .flat_map(|p| [p[0], p[3]])
                        .collect();
                }
                let blended =
                    svelpix_codecs::color::composite_srgb(image, background, self.color.as_ref())
                        .map_err(|error| {
                        if self.is_apng() || self.target == ExportFormat::Png {
                            Error::Color("cannot composite animation with this colour profile")
                        } else {
                            Error::Encode(error.to_string())
                        }
                    })?;
                let rgba = blended
                    .data
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .flat_map(|p| [p[0], p[1], p[2], u16::MAX]);
                frame.canvas.rgba = rgba.clone().map(to8).collect();
                frame.high = inexact.then(|| rgba.collect());
            }
        }
        Ok(frame)
    }

    fn color_for_score(&self) -> Option<&ColorProfile> {
        self.color.as_ref().filter(|_| self.metadata.icc.is_some())
    }

    fn timing(&self, rounding: &str) -> String {
        let plays = if self.plays == 0 {
            "loops forever".to_string()
        } else {
            format!("plays {} time(s)", self.plays)
        };
        format!(
            "{} frames shown for the same time{rounding}; {plays}",
            self.frames
        )
    }

    fn finish(
        &self,
        data: &[u8],
        encoded: Encoded,
        candidates: usize,
        min_score: f64,
        rounding: &str,
    ) -> Exported {
        let mut exported = finish(
            data,
            self.size,
            self.target,
            encoded,
            candidates,
            min_score,
            self.timing(rounding),
        );
        let carried = [
            ("ICC", &self.metadata.icc),
            ("EXIF", &self.metadata.exif),
            ("XMP", &self.metadata.xmp),
        ]
        .into_iter()
        .filter_map(|(name, bytes)| bytes.as_ref().map(|_| name))
        .collect::<Vec<_>>();
        if !carried.is_empty() {
            exported.validation.checks.push(check(
                "metadata_carried",
                CheckStatus::Passed,
                Some(carried.join(", ")),
            ));
        }
        if self.background.is_some() && self.color.as_ref().is_some_and(|p| !p.is_srgb_equivalent())
        {
            exported.validation.checks.push(check(
                "color_profile_converted",
                CheckStatus::Passed,
                Some("rendered into sRGB".into()),
            ));
        }
        exported
    }
}

fn play_count(plays: Plays) -> u32 {
    match plays {
        Plays::Forever => 0,
        Plays::Times(n) => u32::from(n),
    }
}

fn samples(canvas: &Canvas, (width, height): (u32, u32)) -> Samples {
    Samples {
        width,
        height,
        channels: 4,
        alpha: true,
        data: canvas.rgba.iter().map(|&v| from8(v)).collect(),
    }
}

pub(super) fn convert(
    format: ImageFormat,
    data: &[u8],
    options: &ExportOptions,
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
) -> Result<Exported, Failure> {
    match (format, options.format) {
        (ImageFormat::Gif, ExportFormat::Png | ExportFormat::Webp)
        | (ImageFormat::Webp, ExportFormat::Png | ExportFormat::Gif)
        | (ImageFormat::Png, ExportFormat::Gif | ExportFormat::Webp) => {}
        _ => {
            let detail = match format {
                ImageFormat::Gif => "an animated GIF converts only to WebP or APNG",
                ImageFormat::Webp => "an animated WebP converts only to GIF or APNG",
                _ => "an APNG converts only to GIF or WebP",
            };
            return Err((R::UnsupportedOperation, detail.into()));
        }
    }
    let source = Source::new(format, data, options, policy)?;
    match source.target {
        ExportFormat::Webp => to_webp(&source, data, options, cancel),
        ExportFormat::Gif => to_gif(&source, data, options, policy, cancel),
        ExportFormat::Png => to_apng(&source, data, options, policy, cancel),
        _ => unreachable!("checked animation target"),
    }
}

fn check_cancel(cancel: &AtomicBool) -> Result<(), Failure> {
    if cancel.load(Ordering::Relaxed) {
        Err(failure(Error::Cancelled))
    } else {
        Ok(())
    }
}

fn metadata_changed(format: &str) -> Failure {
    (
        R::MetadataIntegrityFailed,
        format!("the {format} copy changed the animation's metadata"),
    )
}

fn copy_changed(format: &str, field: &str) -> Failure {
    (
        R::QualityThresholdNotMet,
        format!("the {format} copy changed the animation's {field}"),
    )
}

fn check_alpha(source: &Frame, copy: &Canvas) -> Result<(), Failure> {
    if source
        .alpha()
        .eq(copy.rgba.as_chunks::<4>().0.iter().map(|p| from8(p[3])))
    {
        Ok(())
    } else {
        Err((
            R::QualityThresholdNotMet,
            "conversion changed transparency".into(),
        ))
    }
}

fn to_webp(
    source: &Source<'_>,
    data: &[u8],
    options: &ExportOptions,
    cancel: &AtomicBool,
) -> Result<Exported, Failure> {
    let cancelled = || cancel.load(Ordering::Relaxed);
    let (w, h) = source.size32();
    let count = source.plays as u16;
    let plays = if count == 0 {
        Plays::Forever
    } else {
        Plays::Times(count)
    };
    let frames = || {
        source
            .read()
            .map(|iter| iter.map(|frame| frame.map(|f| f.canvas)))
    };
    let check_copy = |bytes: &[u8],
                      visit: &mut dyn FnMut(&Frame, &Canvas) -> Result<(), Failure>|
     -> Result<(), Failure> {
        AnimatedWebp::parse(bytes).map_err(failure)?;
        let output = WebpFrames::new(bytes, source.budget).map_err(failure)?;
        if (output.width, output.height) != (w, h) || output.plays != plays {
            return Err(copy_changed("WebP", "size or play count"));
        }
        if output.metadata != source.metadata {
            return Err(metadata_changed("WebP"));
        }
        let same = animation::walk(
            source.read().map_err(failure)?.map(|f| f.map_err(failure)),
            output.map(|f| f.map_err(failure)),
            |a, b| {
                check_cancel(cancel)?;
                visit(a, b)
            },
        )?;
        if !same {
            return Err(copy_changed("WebP", "timing"));
        }
        Ok(())
    };
    let encode = |exact: bool, quality: u8| -> Result<Vec<u8>, Failure> {
        let encoded = animation::encode_webp(
            w,
            h,
            plays,
            exact,
            quality,
            frames().map_err(failure)?,
            cancelled,
        );
        let Reader::Apng(apng) = &source.reader else {
            let bytes = encoded.map_err(failure)?;
            return match &source.metadata.xmp {
                Some(xmp) => animation::with_xmp(bytes, xmp).map_err(failure),
                None => Ok(bytes),
            };
        };
        let timing_ok = |bytes: &[u8]| {
            AnimatedWebp::parse(bytes).is_ok_and(|webp| {
                let mut timing = Timing::default();
                apng.delays()
                    .map(|(num, den)| timing.duration(num, den, 1))
                    .eq(webp.frames.iter().map(|frame| frame.duration()))
            })
        };
        let bytes = match encoded {
            Ok(bytes) if timing_ok(&bytes) => bytes,
            Err(Error::Cancelled) => return Err(failure(Error::Cancelled)),
            Err(Error::Unsupported(detail)) => return Err(failure(Error::Unsupported(detail))),
            _ => animation::encode_webp_frames(
                w,
                h,
                count,
                exact,
                quality,
                frames().map_err(failure)?,
                cancelled,
            )
            .map_err(failure)?,
        };
        if !timing_ok(&bytes) {
            return Err(copy_changed("WebP", "timing"));
        }
        animation::with_animation_metadata(bytes, &source.metadata).map_err(failure)
    };

    let range = custom_range(
        options.custom.map(|p| p.for_format(ImageFormat::Webp)),
        ExportFormat::Webp.quality_range(),
    );
    let bytes = encode(true, 100)?;
    let mut exact = true;
    let mut score = Score::UNMEASURED;
    check_copy(&bytes, &mut |a, b| {
        if !a.exact(b) {
            exact = false;
            if source.is_apng() && !options.lossless {
                check_alpha(a, b)?;
                score = score.worst(a.score(b, (w, h), source.color_for_score())?);
            }
        }
        Ok(())
    })?;
    if options.lossless && source.is_apng() && !exact {
        return Err((
            R::QualityThresholdNotMet,
            "the WebP copy cannot keep every APNG sample exactly".into(),
        ));
    }
    let exact_len = bytes.len();
    let base = if exact || options.lossless || !source.is_apng() {
        lossless(bytes, exact)
    } else {
        single(bytes, score, options.min_score, options.always_convert)
    };
    if options.lossless || !source.is_apng() && base.is_err() {
        check_cancel(cancel)?;
        return base.map(|encoded| {
            source.finish(data, encoded, 1, options.min_score, webp_rounding(source))
        });
    }
    let mut candidates = 1;
    let search_lossy = source.work <= SEARCH_PIXEL_LIMIT && {
        candidates += 1;
        match encode(false, range.0) {
            Ok(trial) => trial.len() < exact_len || base.is_err(),
            Err((reason, _)) if source.is_apng() && base.is_ok() && reason != R::Cancelled => false,
            Err(error) => return Err(error),
        }
    };
    let encoded = if search_lossy {
        let scored = |quality| {
            const BELOW: &str = "below the target";
            let bytes = encode(false, quality)?;
            let mut score = Score::UNMEASURED;
            let checked = check_copy(&bytes, &mut |a, b| {
                check_alpha(a, b)?;
                score = score.worst(a.score(b, (w, h), source.color_for_score())?);
                if !score.passes(options.min_score) && !options.always_convert {
                    return Err((R::QualityThresholdNotMet, BELOW.into()));
                }
                Ok(())
            });
            match checked {
                Err((R::QualityThresholdNotMet, detail)) if detail == BELOW => Ok((bytes, score)),
                other => other.map(|()| (bytes, score)),
            }
        };
        match search_range(
            options.min_score,
            options.always_convert,
            cancel,
            QualitySearch::new(range.0, range.1),
            scored,
        ) {
            Ok(lossy) => {
                candidates += lossy.candidates;
                if lossy.bytes.len() < exact_len || base.is_err() {
                    Ok(lossy)
                } else {
                    base
                }
            }
            Err((R::QualityThresholdNotMet, _)) => base,
            Err((reason, _)) if source.is_apng() && base.is_ok() && reason != R::Cancelled => base,
            Err(other) => return Err(other),
        }
    } else {
        base
    }?;
    check_cancel(cancel)?;
    Ok(source.finish(
        data,
        encoded,
        candidates,
        options.min_score,
        webp_rounding(source),
    ))
}

fn webp_rounding(source: &Source<'_>) -> &'static str {
    if source.is_apng() {
        ", cumulative durations rounded to 1 ms (keeping the 10 ms boundary)"
    } else {
        ""
    }
}

/// The GIF delay for a WebP duration, keeping delays above 10 ms above
/// the browser's short-frame threshold.
fn gif_duration(duration: u32) -> u32 {
    let rounded = (duration + 5) / 10 * 10;
    if duration > 10 && rounded <= 10 {
        20
    } else {
        rounded
    }
}

fn to_gif(
    source: &Source<'_>,
    data: &[u8],
    options: &ExportOptions,
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
) -> Result<Exported, Failure> {
    let rounded_source = || -> Result<_, Failure> {
        Ok(source.read().map_err(failure)?.map(|frame| {
            frame.map(|mut frame| {
                if !source.is_apng() {
                    frame.canvas.duration = gif_duration(frame.canvas.duration);
                }
                frame
            })
        }))
    };
    let mut clears = false;
    let mut rounded = false;
    let mut previous: Option<Vec<u8>> = None;
    for frame in source.read().map_err(failure)? {
        check_cancel(cancel)?;
        let frame = frame.map_err(failure)?;
        if options.lossless && frame.high.is_some() {
            return Err((
                R::QualityThresholdNotMet,
                "16-bit APNG samples cannot be reduced exactly to 8 bits".into(),
            ));
        }
        if frame.alpha().any(|a| a != 0 && a != u16::MAX) {
            return Err((
                R::ConversionAlphaUnsupported,
                "GIF keeps only fully transparent or fully opaque pixels".into(),
            ));
        }
        rounded |= gif_duration(frame.canvas.duration) != frame.canvas.duration;
        if let Some(before) = &previous {
            clears |= before
                .as_chunks::<4>()
                .0
                .iter()
                .zip(frame.canvas.rgba.as_chunks::<4>().0)
                .any(|(a, b)| a[3] != 0 && b[3] == 0);
        }
        previous = Some(frame.canvas.rgba);
    }
    drop(previous);
    let cancelled = || cancel.load(Ordering::Relaxed);
    let mut bytes = Gif::encode_canvases(
        source.size,
        source.plays,
        clears,
        source.is_apng(),
        rounded_source()?.map(|frame| frame.map(|f| f.canvas)),
        cancelled,
    )
    .map_err(failure)?;
    if let Some(text) = export_comment(source, policy) {
        bytes = Gif::parse(&bytes)
            .and_then(|gif| gif.optimize(source.budget, false, Some(&text), cancelled))
            .map_err(failure)?;
    }
    if let Some(xmp) = &source.metadata.xmp {
        bytes = Gif::parse(&bytes)
            .and_then(|gif| gif.with_xmp(xmp))
            .map_err(|error| (R::UnsupportedMetadataLayout, error.to_string()))?;
    }
    let copy = Gif::parse(&bytes).map_err(failure)?;
    if copy.xmp().map_err(failure)? != source.metadata.xmp.as_deref() {
        return Err(metadata_changed("GIF"));
    }
    if (copy.width, copy.height) != source.size
        || copy.play_count().map_err(failure)? != source.plays
    {
        return Err(copy_changed("GIF", "size or play count"));
    }
    if source.is_apng()
        && !animation::walk_timing(
            rounded_source()?,
            copy.canvases(source.budget).map_err(failure)?,
            |ms| ms,
            |_, _| {
                if cancelled() {
                    Err(Error::Cancelled)
                } else {
                    Ok(())
                }
            },
        )
        .map_err(failure)?
    {
        return Err(copy_changed("GIF", "timing"));
    }
    let mut exact = true;
    let mut score = Score::UNMEASURED;
    let same_time = animation::walk(
        rounded_source()?.map(|f| f.map_err(failure)),
        copy.canvases(source.budget)
            .map_err(failure)?
            .map(|f| f.map_err(failure)),
        |a, b| {
            check_cancel(cancel)?;
            check_alpha(a, b)?;
            if !a.exact(b) {
                exact = false;
                score = score.worst(a.score(b, source.size32(), None)?);
            }
            Ok(())
        },
    )?;
    if !same_time {
        return Err(copy_changed("GIF", "timing"));
    }
    let encoded = if exact {
        lossless(bytes, true)?
    } else if options.lossless {
        let detail = if source.is_apng() {
            "the GIF copy cannot keep every frame's samples exactly"
        } else {
            "a frame has more than 256 colours, so the GIF copy is not exact"
        };
        return Err((R::QualityThresholdNotMet, detail.into()));
    } else {
        single(bytes, score, options.min_score, options.always_convert)?
    };
    let rounding = if source.is_apng() {
        ", cumulative durations rounded to 10 ms (keeping the 10 ms boundary)"
    } else if rounded {
        ", durations rounded to 10 ms"
    } else {
        ""
    };
    Ok(source.finish(data, encoded, 1, options.min_score, rounding))
}

fn export_comment(source: &Source<'_>, policy: &OptimizationPolicy) -> Option<String> {
    let (w, h) = source.size;
    (!policy.omit_comment).then(|| {
        format!(
            "Exported by {} {} | format={}-{} size={w}x{h}",
            crate::identity().display_name,
            crate::identity::ENGINE_VERSION,
            source.format.id(),
            source.target.id(),
        )
    })
}

fn to_apng(
    source: &Source<'_>,
    data: &[u8],
    options: &ExportOptions,
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
) -> Result<Exported, Failure> {
    let comment = export_comment(source, policy);
    let bytes = png::encode_animation(
        source.size32(),
        source.plays,
        policy.codecs.png_level,
        source.budget,
        &source.metadata,
        comment.as_deref(),
        || {
            source
                .read()
                .map(|iter| iter.map(|frame| frame.map(|f| f.canvas)))
        },
        || cancel.load(Ordering::Relaxed),
    )
    .map_err(failure)?;
    let copy = Apng::parse(&bytes).map_err(failure)?;
    if copy.dimensions != source.size32() || copy.plays != source.plays {
        return Err(copy_changed("APNG", "size or play count"));
    }
    if copy
        .conversion_metadata(false, source.budget / 16)
        .map_err(failure)?
        != source.metadata
        || copy.last_comment().as_deref() != comment.as_deref()
    {
        return Err(metadata_changed("APNG"));
    }
    let back = || -> Result<_, Failure> {
        Ok(copy.canvases(source.budget).map_err(failure)?.map(|f| {
            let f = f.map_err(failure)?;
            let (num, den) = (u32::from(f.delay_num) * 1000, u32::from(f.delay_den));
            if num % den != 0 {
                return Err(copy_changed("APNG", "timing"));
            }
            Ok(Canvas {
                rgba: f.rgba.into_iter().map(to8).collect(),
                duration: num / den,
            })
        }))
    };
    let original = || {
        source
            .read()
            .map_err(failure)
            .map(|frames| frames.map(|f| f.map_err(failure)))
    };
    let pixels = |a: &Frame, b: &Canvas| {
        check_cancel(cancel)?;
        if a.exact(b) {
            Ok(())
        } else {
            Err(copy_changed("APNG", "pixels"))
        }
    };
    if !animation::walk(original()?, back()?, pixels)?
        || !animation::walk_timing(original()?, back()?, |ms| ms, pixels)?
    {
        return Err(copy_changed("APNG", "timing"));
    }
    Ok(source.finish(data, lossless(bytes, true)?, 1, options.min_score, ""))
}

fn finish(
    data: &[u8],
    (width, height): (u16, u16),
    target: ExportFormat,
    encoded: Encoded,
    candidates: usize,
    min_score: f64,
    timing: String,
) -> Exported {
    let fidelity = if encoded.exact.is_some() {
        check("decoded_pixels_exact", CheckStatus::Passed, None)
    } else if !encoded.score.passes(min_score) {
        let (score, quality) = (encoded.score.ssimulacra2, encoded.quality);
        let missed = match encoded.score.colour_note().filter(|_| score >= min_score) {
            Some(note) => format!(
                "always convert: lowest frame ssimulacra2 {score:.2} at the highest quality {quality}, but {note}"
            ),
            None => format!(
                "always convert: lowest frame ssimulacra2 {score:.2} at the highest quality {quality} is below the target {min_score:.1}"
            ),
        };
        check(
            "perceptual_fidelity",
            CheckStatus::NotApplicable,
            Some(missed),
        )
    } else {
        check(
            "perceptual_fidelity",
            CheckStatus::Passed,
            Some(format!(
                "lowest frame ssimulacra2 {:.2} >= {:.1}",
                encoded.score.ssimulacra2, min_score
            )),
        )
    };
    let validation = ValidationReport {
        checks: vec![
            check(
                "container_reparse",
                CheckStatus::Passed,
                Some(target.id().into()),
            ),
            check("animation_timing", CheckStatus::Passed, Some(timing)),
            check("full_resolution_decode", CheckStatus::Passed, None),
            fidelity,
        ],
    };
    Exported {
        original_bytes: data.len() as u64,
        output_bytes: encoded.bytes.len() as u64,
        bytes: encoded.bytes,
        source_width: width,
        source_height: height,
        width,
        height,
        quality: encoded.quality,
        score: encoded.score.ssimulacra2,
        candidates_evaluated: candidates,
        validation,
        format: Some(target),
    }
}
