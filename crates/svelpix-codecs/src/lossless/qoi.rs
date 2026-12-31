//! QOI: detection, and later the strict checks and decoder.

/// Whether `data` starts with the QOI magic.
pub fn sniff(data: &[u8]) -> bool {
    data.starts_with(b"qoif")
}
