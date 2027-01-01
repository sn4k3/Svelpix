//! In-memory access to optional operating-system image codecs.
//!
//! HEIC uses the codecs of the operating system, so no HEVC codec ships
//! with the application:
//!
//! * Windows: Windows Imaging Component with Microsoft's HEIF and HEVC
//!   extensions.
//! * macOS: ImageIO.
//! * Linux and other Unix systems: the installed `libheif`, loaded at run
//!   time, with its HEVC decoder and encoder plugins.
//!
//! On Windows a decode and an encode have a time limit (see `bounded`).

#[cfg(any(windows, test))]
mod bounded;

#[cfg(target_vendor = "apple")]
mod imageio;
#[cfg(all(unix, not(target_vendor = "apple")))]
mod libheif;
#[cfg(windows)]
mod wic;

#[cfg(target_vendor = "apple")]
use imageio as backend;
#[cfg(all(unix, not(target_vendor = "apple")))]
use libheif as backend;
#[cfg(windows)]
use wic as backend;

#[derive(Debug)]
pub struct RgbImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// The colour signalling an encoded HEVC stream should declare (ITU-T H.273
/// code points). Backends that cannot choose it ignore it; callers compare
/// the encoded stream against the source either way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colour {
    pub primaries: u16,
    pub transfer: u16,
    pub matrix: u16,
    pub full_range: bool,
}

#[derive(Clone, Debug)]
pub enum Error {
    /// The codec failed, or cannot be used.
    Codec(String),
    /// The codec gave no answer within the time limit.
    Stalled(String),
    /// The caller stopped waiting.
    Cancelled,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Codec(message) | Self::Stalled(message) => f.write_str(message),
            Self::Cancelled => f.write_str("cancelled"),
        }
    }
}

impl std::error::Error for Error {}

#[cfg(not(any(windows, unix)))]
mod backend {
    use super::{Colour, Error, RgbImage};

    const UNSUPPORTED: &str = "HEIC system codec not supported on this platform";

    pub(super) fn availability(_: &dyn Fn() -> bool) -> Result<(), Error> {
        Err(Error::Codec(UNSUPPORTED.into()))
    }

    pub(super) fn decode(_: &[u8], _: u64, _: &dyn Fn() -> bool) -> Result<RgbImage, Error> {
        Err(Error::Codec(UNSUPPORTED.into()))
    }

    pub(super) fn encode(
        _: &RgbImage,
        _: f32,
        _: Option<Colour>,
        _: &dyn Fn() -> bool,
    ) -> Result<Vec<u8>, Error> {
        Err(Error::Codec(UNSUPPORTED.into()))
    }
}

/// Byte length of a packed image, refusing empty or oversized images.
fn dimensions(
    width: u32,
    height: u32,
    channels: u32,
    max_pixels: u64,
) -> Result<(u32, usize), Error> {
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > max_pixels {
        return Err(Error::Codec(
            "HEIC dimensions exceed the pixel limit".into(),
        ));
    }
    let stride = width.checked_mul(channels);
    stride
        .and_then(|stride| Some((stride, usize::try_from(stride.checked_mul(height)?).ok()?)))
        .ok_or_else(|| Error::Codec("HEIC dimensions exceed the codec's buffer size".into()))
}

/// A zeroed buffer, failing instead of aborting when memory is short.
fn buffer(length: usize) -> Result<Vec<u8>, Error> {
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(length)
        .map_err(|error| Error::Codec(error.to_string()))?;
    bytes.resize(length, 0);
    Ok(bytes)
}

fn check_encode_input(image: &RgbImage, quality: f32) -> Result<(), Error> {
    let (_, length) = dimensions(image.width, image.height, 3, u64::MAX)?;
    if image.pixels.len() != length || !(0.0..=1.0).contains(&quality) {
        return Err(Error::Codec("Invalid HEIC encode input".into()));
    }
    if image.width.min(image.height) < HEIC_MIN_SIDE {
        return Err(Error::Codec(
            "Image too small for the system HEIC codec".into(),
        ));
    }
    Ok(())
}

/// A cached encode and decode round trip, so a missing encoder or decoder is
/// reported once, before any file is processed.
fn probe(advice: &str, cancelled: &dyn Fn() -> bool) -> Result<(), Error> {
    let image = RgbImage {
        width: 64,
        height: 64,
        pixels: vec![128; 64 * 64 * 3],
    };
    backend::encode(&image, 0.9, None, cancelled)
        .and_then(|data| backend::decode(&data, 64 * 64, cancelled))
        .map(|_| ())
        .map_err(|error| match error {
            Error::Codec(message) => Error::Codec(format!("{advice}: {message}")),
            // A stall or a cancel says nothing about what is installed.
            other => other,
        })
}

/// Probe encode and decode through the installed system HEIC codec.
pub fn availability() -> Result<(), Error> {
    backend::availability(&|| false)
}

/// [`availability`], no longer waiting once `cancelled` answers true.
pub fn availability_unless(cancelled: &dyn Fn() -> bool) -> Result<(), Error> {
    backend::availability(cancelled)
}

/// Whether a decode followed by an encode keeps the coded YCbCr values
/// whatever colour matrix the source declares, so the output may carry the
/// source's declaration in place of the encoder's.
///
/// True for WIC: measured, its HEVC encoder converts with BT.709 full range
/// while declaring an unspecified matrix, and its decoder converts with
/// BT.709 whatever matrix the stream declares (it follows only the range).
/// The other backends honour the declared matrix in both directions.
pub fn keeps_coded_values() -> bool {
    cfg!(windows)
}

/// Decode the first image as packed RGB, with a bound on decoded pixels.
///
/// On Windows the wait for the system decoder ends after two minutes without
/// progress, plus five seconds for every megapixel of `max_pixels`
/// ([`Error::Stalled`]), and as soon as `cancelled` answers true.
pub fn decode_heic(
    data: &[u8],
    max_pixels: u64,
    cancelled: &dyn Fn() -> bool,
) -> Result<RgbImage, Error> {
    backend::decode(data, max_pixels, cancelled)
}

/// Smallest side [`encode_heic`] writes. Below 8 pixels the Windows codec
/// writes files it cannot read back, and it ends the process on a 1x100
/// image.
pub const HEIC_MIN_SIDE: u32 = if cfg!(windows) { 8 } else { 1 };

/// Encode packed RGB in memory using HEVC and a quality from 0 to 1,
/// declaring `colour` where the backend supports it.
pub fn encode_heic(
    image: &RgbImage,
    quality: f32,
    colour: Option<Colour>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<u8>, Error> {
    check_encode_input(image, quality)?;
    backend::encode(image, quality, colour, cancelled)
}

#[cfg(test)]
mod tests {
    #[test]
    fn heic_encode_decode_probe() {
        if let Err(error) = super::availability() {
            assert!(
                std::env::var_os("SVELPIX_REQUIRE_HEIC").is_none(),
                "{error}"
            );
            eprintln!("HEIC fixture skipped: {error}");
        }
    }
}
