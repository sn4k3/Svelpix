//! In-memory access to optional operating-system image codecs.

#[cfg(windows)]
mod wic;

#[derive(Debug)]
pub struct RgbImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Error(String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

#[cfg(not(windows))]
const UNSUPPORTED: &str = "HEIC system codec not supported on this platform yet";

/// Probe encode and decode through the installed system HEIC codec.
pub fn availability() -> Result<(), Error> {
    #[cfg(windows)]
    {
        wic::availability()
    }
    #[cfg(not(windows))]
    {
        Err(Error(UNSUPPORTED.into()))
    }
}

/// Decode the first image as packed RGB, with a bound on decoded pixels.
pub fn decode_heic(data: &[u8], max_pixels: u64) -> Result<RgbImage, Error> {
    #[cfg(windows)]
    {
        wic::decode(data, max_pixels)
    }
    #[cfg(not(windows))]
    {
        let _ = (data, max_pixels);
        Err(Error(UNSUPPORTED.into()))
    }
}

/// Encode packed RGB in memory using HEVC and a quality from 0 to 1.
pub fn encode_heic(image: &RgbImage, quality: f32) -> Result<Vec<u8>, Error> {
    #[cfg(windows)]
    {
        wic::encode(image, quality)
    }
    #[cfg(not(windows))]
    {
        let _ = (image, quality);
        Err(Error(UNSUPPORTED.into()))
    }
}
