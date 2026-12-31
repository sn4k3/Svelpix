//! JPEG 2000: detection, and later the header guard and decoder.

// The decoder this module will use.
use hayro_jpeg2000 as _;

/// Whether `data` is a JP2 file or a raw JPEG 2000 codestream.
pub fn sniff(data: &[u8]) -> bool {
    data.starts_with(b"\0\0\0\x0cjP  \r\n\x87\n") || data.starts_with(b"\xff\x4f\xff\x51")
}
