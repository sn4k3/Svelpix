//! Netpbm (PBM, PGM, PPM and PAM): detection, and later the strict checks and
//! decoder.

/// Whether `data` starts with a `P1` to `P7` header. PFM (`PF`, `Pf`) is not
/// supported and not recognized.
pub fn sniff(data: &[u8]) -> bool {
    matches!(data, [b'P', b'1'..=b'7', next, ..] if next.is_ascii_whitespace() || *next == b'#')
}
