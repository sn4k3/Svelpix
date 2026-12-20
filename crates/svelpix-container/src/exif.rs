//! Minimal, bounds-checked EXIF/TIFF reader for the values Svelpix needs to
//! inspect. It never rewrites EXIF; preservation is byte-exact (see
//! [`crate::splice_codestream`]). [`orientation_only`] builds a replacement
//! only when the user asked to remove metadata.

const TAG_ORIENTATION: u16 = 0x0112;
const TYPE_SHORT: u16 = 3;
const MAX_IFD_ENTRIES: usize = 1024;

#[derive(Clone, Copy)]
enum Endian {
    Little,
    Big,
}

impl Endian {
    fn u16(self, b: &[u8], at: usize) -> Option<u16> {
        let s: [u8; 2] = b.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(match self {
            Self::Little => u16::from_le_bytes(s),
            Self::Big => u16::from_be_bytes(s),
        })
    }

    fn u32(self, b: &[u8], at: usize) -> Option<u32> {
        let s: [u8; 4] = b.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(match self {
            Self::Little => u32::from_le_bytes(s),
            Self::Big => u32::from_be_bytes(s),
        })
    }
}

/// A complete EXIF APP1 payload (`Exif\0\0` and a big-endian TIFF) holding
/// only the Orientation tag. Used when other metadata is removed on request.
pub fn orientation_only(orientation: u16) -> Vec<u8> {
    let mut b = b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01".to_vec();
    b.extend(TAG_ORIENTATION.to_be_bytes());
    b.extend(TYPE_SHORT.to_be_bytes());
    b.extend(1u32.to_be_bytes());
    b.extend(orientation.to_be_bytes());
    b.extend([0, 0, 0, 0, 0, 0]);
    b
}

/// Read the IFD0 Orientation tag from a TIFF structure (the APP1 payload
/// after the `Exif\0\0` identifier). Returns `None` when absent or malformed.
pub fn orientation(tiff: &[u8]) -> Option<u16> {
    let endian = match tiff.get(..2)? {
        b"II" => Endian::Little,
        b"MM" => Endian::Big,
        _ => return None,
    };
    if endian.u16(tiff, 2)? != 42 {
        return None;
    }
    let ifd = usize::try_from(endian.u32(tiff, 4)?).ok()?;
    let count = usize::from(endian.u16(tiff, ifd)?);
    if ifd < 8 || count > MAX_IFD_ENTRIES {
        return None;
    }
    let start = ifd.checked_add(2)?;
    let table = tiff.get(start..start.checked_add(count * 12)?)?;
    let mut orientation = None;
    for entry in table.as_chunks::<12>().0 {
        if endian.u16(entry, 0)? != TAG_ORIENTATION {
            continue;
        }
        if orientation.is_some()
            || endian.u16(entry, 2)? != TYPE_SHORT
            || endian.u32(entry, 4)? != 1
        {
            return None;
        }
        let value = endian.u16(entry, 8)?;
        if !(1..=8).contains(&value) {
            return None;
        }
        orientation = Some(value);
    }
    orientation
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_little_and_big_endian() {
        let le = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0";
        assert_eq!(orientation(le), Some(6));
        let be = b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x03\0\0";
        assert_eq!(orientation(be), Some(3));
    }

    #[test]
    fn malformed_is_none() {
        assert_eq!(orientation(b""), None);
        assert_eq!(orientation(b"II*\0\xff\xff\xff\xff"), None);
        assert_eq!(orientation(b"II*\0\x08\0\0\0\xff\xff"), None);
        // Orientation must be one inline SHORT.
        assert_eq!(
            orientation(b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x02\0\x06\0\0"),
            None
        );
        // invalid orientation value
        assert_eq!(
            orientation(b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x09\0\0\0"),
            None
        );
    }
}

#[cfg(test)]
mod orientation_only_tests {
    use super::*;

    #[test]
    fn minimal_exif_reads_back() {
        for o in 1..=8 {
            let app = orientation_only(o);
            assert_eq!(orientation(&app[6..]), Some(o));
        }
    }
}
