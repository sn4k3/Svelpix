//! ICO: detection, and later the parser, optimizer and writer.

/// Whether `data` starts like an icon file (not a cursor) with a complete
/// directory of 1 to 256 entries.
pub fn sniff(data: &[u8]) -> bool {
    let Some(&[0, 0, 1, 0, low, high]) = data.first_chunk::<6>() else {
        return false;
    };
    let count = usize::from(u16::from_le_bytes([low, high]));
    (1..=256).contains(&count) && data.len() >= 6 + 16 * count
}
