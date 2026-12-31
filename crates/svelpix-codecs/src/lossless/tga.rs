//! TGA: detection, and later the strict checks and decoder.

// The decoder of this module, `qoi` and `pnm`.
use image as _;

/// TGA has no magic number: a TGA 2.0 footer, or a header whose fields are
/// all consistent with the file's length. Run it after every other format,
/// since some of their headers can look like this one.
pub fn sniff(data: &[u8]) -> bool {
    (data.len() >= 18 + 26 && data.ends_with(b"TRUEVISION-XFILE.\0")) || is_consistent(data)
}

fn is_consistent(data: &[u8]) -> bool {
    let Some(&header) = data.first_chunk::<18>() else {
        return false;
    };
    let [id, map_type, kind, m0, m1, n0, n1, entry, ..] = header;
    let [.., w0, w1, h0, h1, depth, descriptor] = header;
    if !matches!(kind, 1..=3 | 9..=11)
        || !matches!(depth, 8 | 15 | 16 | 24 | 32)
        || descriptor & 0xc0 != 0
    {
        return false;
    }
    let map_bytes = match map_type {
        0 if !matches!(kind, 1 | 9) && [m0, m1, n0, n1, entry] == [0; 5] => 0,
        1 if matches!(entry, 15 | 16 | 24 | 32) && [n0, n1] != [0; 2] => {
            usize::from(u16::from_le_bytes([n0, n1])) * usize::from(entry).div_ceil(8)
        }
        _ => return false,
    };
    let width = u64::from(u16::from_le_bytes([w0, w1]));
    let height = u64::from(u16::from_le_bytes([h0, h1]));
    let mut left = width * height;
    if left == 0 {
        return false;
    }
    let pixel = usize::from(depth).div_ceil(8);
    let mut at = 18 + usize::from(id) + map_bytes;
    if kind < 8 {
        return data.len() as u64 == at as u64 + left * pixel as u64;
    }
    // Run-length packets: every one takes at least two bytes, so the walk is
    // bounded by the file.
    while left > 0 {
        let Some(&packet) = data.get(at) else {
            return false;
        };
        let count = u64::from(packet & 0x7f) + 1;
        if count > left {
            return false;
        }
        left -= count;
        let stored = if packet & 0x80 != 0 { 1 } else { count };
        at += 1 + stored as usize * pixel;
    }
    at == data.len()
}
