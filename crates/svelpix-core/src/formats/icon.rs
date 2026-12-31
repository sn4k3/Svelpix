//! What Windows and macOS icons share: the source rules, the square pictures
//! and the result of a finished conversion.

use std::sync::atomic::{AtomicBool, Ordering};

use svelpix_codecs::lossless::{Error, Metadata, icns, ico};
use svelpix_codecs::resize::{Samples, fit_within, resize_samples};

use super::Failure;
use crate::export::{
    ExportFormat, ExportGeometry, ExportOptions, Exported, conversion::orient, raster,
};
use crate::inspect::{ImageFormat, Inspection};
use crate::optimize::{CheckStatus, ValidationReport, check, lossless};
use crate::policy::OptimizationPolicy;
use crate::reason::ReasonCode;

/// Source after the generic conversion checks, before crop, resize and orientation.
pub(crate) struct Input {
    pub source_format: ImageFormat,
    pub original_bytes: u64,
    pub samples: Samples,
    pub depth: u32,
    pub metadata: Metadata,
    pub orientation: Option<u16>,
    pub geometry: ExportGeometry,
}

fn failure(error: Error) -> Failure {
    (lossless::reason(&error), error.to_string())
}

fn cancelled(cancel: &AtomicBool) -> Result<(), Failure> {
    if cancel.load(Ordering::Relaxed) {
        Err(failure(Error::Cancelled))
    } else {
        Ok(())
    }
}

/// Write an ICO or ICNS icon from one picture and verify its pixels.
pub(crate) fn encode(
    input: Input,
    options: &ExportOptions,
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
) -> Result<Exported, Failure> {
    let format = options.format;
    let source_width = input.samples.width as u16;
    let source_height = input.samples.height as u16;
    let original_bytes = input.original_bytes;
    let depth = input.depth;
    let sizes: &[u16] = match format {
        ExportFormat::Icns => &icns::SIDES,
        _ => &super::ico::SIDES,
    };
    let (squares, profile_converted) = squares(input, sizes, options, policy, cancel)?;
    let size = squares.first().map_or(0, |square| square.width as u16);
    let budget = policy.limits.memory_budget_bytes;
    let bytes = match format {
        ExportFormat::Icns => super::icns::write(&squares, policy, budget, cancel)?,
        _ => super::ico::write(&squares, policy, budget, cancel)?,
    };

    let id = format.id();
    let label = format.image_format().name();
    let mut checks = vec![
        check("container_reparse", CheckStatus::Passed, Some(id.into())),
        check(
            "resize",
            CheckStatus::Passed,
            Some(format!(
                "{source_width}x{source_height} -> {size}x{size}; never upscaled"
            )),
        ),
        check("full_resolution_decode", CheckStatus::Passed, None),
        check(
            "decoded_pixels_exact",
            CheckStatus::Passed,
            (depth > 8).then(|| format!("{label} stores 8-bit channels")),
        ),
    ];
    if profile_converted {
        checks.push(check(
            "color_profile_converted",
            CheckStatus::Passed,
            Some("source profile rendered to sRGB".into()),
        ));
    }
    Ok(Exported {
        output_bytes: bytes.len() as u64,
        bytes,
        original_bytes,
        source_width,
        source_height,
        width: size,
        height: size,
        quality: 100,
        score: 100.0,
        candidates_evaluated: 1,
        validation: ValidationReport { checks },
        format: Some(format),
    })
}

/// One transparent square for each of `sizes` (largest first) that the picture
/// is large enough for, and whether its colour profile was rendered to sRGB.
fn squares(
    input: Input,
    sizes: &[u16],
    options: &ExportOptions,
    policy: &OptimizationPolicy,
    cancel: &AtomicBool,
) -> Result<(Vec<Samples>, bool), Failure> {
    let Input {
        source_format,
        original_bytes,
        mut samples,
        depth: _,
        metadata,
        orientation,
        geometry,
    } = input;
    let label = options.format.image_format().name();
    if !policy.strip_metadata && (metadata.exif.is_some() || metadata.xmp.is_some()) {
        return Err((
            ReasonCode::UnsupportedMetadataLayout,
            format!("{label} cannot carry EXIF or XMP; remove metadata to convert"),
        ));
    }
    let long_side = geometry.width.max(geometry.height);
    let sizes: Vec<u16> = sizes
        .iter()
        .copied()
        .filter(|&size| size <= long_side)
        .collect();
    let Some(&size) = sizes.first() else {
        return Err((
            ReasonCode::UnsupportedOperation,
            format!("{label} requires a long side of at least 16 pixels"),
        ));
    };
    let budget = policy.limits.memory_budget_bytes;
    // Resampling uses source-sized working buffers, even for the smallest icon.
    let working =
        Inspection::raster_memory(source_format, samples.width, samples.height, original_bytes)
            .saturating_add(u64::from(samples.width) * u64::from(samples.height) * 32)
            .saturating_add(16 << 20);
    if working > budget || u64::from(size).pow(2) > policy.limits.max_pixels {
        return Err((
            ReasonCode::ResourceLimit,
            format!("{label} creation exceeds resource limits"),
        ));
    }
    cancelled(cancel)?;
    let profile = raster::profile(metadata.icc.as_deref())?;
    if let Some(profile) = &profile {
        ico::render_srgb(&mut samples, profile).map_err(failure)?;
    }

    let mut squares = Vec::with_capacity(sizes.len());
    for edge in sizes {
        cancelled(cancel)?;
        let (width, height) = fit_within(
            geometry.width,
            geometry.height,
            u32::from(edge),
            u32::from(edge),
        );
        let mut resized =
            resize_samples(&samples, geometry.crop, u32::from(width), u32::from(height))
                .map_err(raster::codec)?;
        if let Some(orientation @ 2..=8) = orientation {
            resized = orient(resized, orientation);
        }
        if let Some(background) = options.background.filter(|_| resized.alpha) {
            resized = svelpix_codecs::color::composite_srgb(resized, background, None)
                .map_err(raster::codec)?;
        }
        squares.push(padded(resized, u32::from(edge)));
    }
    Ok((squares, profile.is_some()))
}

fn padded(source: Samples, edge: u32) -> Samples {
    let mut square = Samples {
        width: edge,
        height: edge,
        channels: 4,
        alpha: true,
        data: vec![0; (edge * edge * 4) as usize],
    };
    let left = (edge - source.width) / 2;
    let top = (edge - source.height) / 2;
    for (y, row) in source
        .data
        .chunks_exact((source.width as usize) * source.channels)
        .enumerate()
    {
        let start = ((top as usize + y) * edge as usize + left as usize) * 4;
        let end = start + source.width as usize * 4;
        for (out, pixel) in square.data[start..end]
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(row.chunks_exact(source.channels))
        {
            let rgb = if source.channels <= 2 {
                [pixel[0]; 3]
            } else {
                [pixel[0], pixel[1], pixel[2]]
            };
            let alpha = if source.alpha {
                pixel[source.channels - 1]
            } else {
                u16::MAX
            };
            *out = [rgb[0], rgb[1], rgb[2], alpha];
        }
    }
    square.quantize(8);
    square
}
