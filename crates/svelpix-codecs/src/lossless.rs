//! Codecs for same-format optimizations that preserve all decoded samples.

pub mod animation;
pub mod avif;
mod bmff;
pub mod bmp;
pub mod gif;
pub mod heif;
pub mod jxl;
pub mod png;
pub mod tiff;
pub mod webp;

/// Maps source EXIF to an optional orientation-only TIFF payload.
/// Callers supply the metadata policy independently of the codec.
pub type ExifRewrite = fn(&[u8]) -> Option<Vec<u8>>;

/// Portable metadata for a newly encoded still image. EXIF uses a TIFF
/// payload without a container-specific prefix.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Metadata {
    pub icc: Option<Vec<u8>>,
    pub exif: Option<Vec<u8>>,
    pub xmp: Option<Vec<u8>>,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid {0} container")]
    Invalid(&'static str),
    #[error("{0}")]
    Unsupported(&'static str),
    #[error("{0}")]
    Hdr(&'static str),
    #[error("{0}")]
    Color(&'static str),
    #[error("{0}")]
    Auxiliary(&'static str),
    #[error("{0}")]
    Decode(String),
    #[error("{0}")]
    Encode(String),
    #[error("{0}")]
    Layout(&'static str),
    #[error("{0}")]
    Resource(&'static str),
    #[error("cancelled")]
    Cancelled,
}
