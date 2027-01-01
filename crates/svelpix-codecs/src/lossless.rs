//! Codecs for same-format optimizations that preserve all decoded samples.

pub mod animation;
pub mod avif;
mod bmff;
pub mod bmp;
pub mod gif;
pub mod heif;
pub mod icns;
pub mod ico;
pub mod jxl;
pub mod png;
pub mod pnm;
pub mod qoi;
pub mod simple;
pub mod svg;
pub mod tga;
pub mod tiff;
pub mod webp;

/// Maps source EXIF to an optional orientation-only TIFF payload.
/// Callers supply the metadata policy independently of the codec.
pub type ExifRewrite = fn(&[u8]) -> Option<Vec<u8>>;

/// A kind of metadata block a [`MetadataEdit`] can be given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Block {
    /// A TIFF structure without an `Exif\0\0` prefix.
    Exif,
    Xmp,
    /// Photoshop image resources, which hold IPTC.
    Photoshop,
}

/// Edits one metadata block in place and tells whether it changed. An error
/// means the block cannot be edited reliably.
pub type MetadataEdit<'a> = &'a mut dyn FnMut(Block, &mut [u8]) -> Result<bool, &'static str>;

/// Apply `edit` to blocks that are slices of `data`. `None` when none
/// changed. Every length and offset stays the same.
fn edit_slices<'a>(
    data: &'a [u8],
    blocks: impl IntoIterator<Item = (Block, &'a [u8])>,
    edit: MetadataEdit<'_>,
) -> Result<Option<Vec<u8>>, Error> {
    const OUTSIDE: Error = Error::Layout("metadata outside the file");
    let mut out = data.to_vec();
    let mut changed = false;
    for (block, bytes) in blocks {
        let start = (bytes.as_ptr() as usize)
            .checked_sub(data.as_ptr() as usize)
            .ok_or(OUTSIDE)?;
        let end = start.checked_add(bytes.len()).ok_or(OUTSIDE)?;
        let bytes = out.get_mut(start..end).ok_or(OUTSIDE)?;
        changed |= edit(block, bytes).map_err(Error::Layout)?;
    }
    Ok(changed.then_some(out))
}

/// A block without the `Exif\0\0` prefix some writers add.
fn bare_exif(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(b"Exif\0\0").unwrap_or(bytes)
}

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
    /// A system codec gave no answer within its time limit.
    #[error("{0}")]
    Stalled(String),
    #[error("cancelled")]
    Cancelled,
}
