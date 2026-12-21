//! The SPS bounds and VUI fields must agree before pixels are decoded or replaced.
use super::{BoxRef, Error, INVALID, read as word};

const UNSUPPORTED: Error = Error::Unsupported("HEIF coded sample format or parameter sets");
/// Coded width or height that a small picture may always be padded to.
const MIN_CODED_SIZE: u32 = 256;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Signal {
    chroma: u8,
    depth: u8,
    pub(super) colour: ColourSignal,
    chroma_location: [u32; 2],
    pub(super) nal_width: usize,
}

impl Signal {
    /// Same sample format and colour signalling, at any picture width.
    pub(super) fn same_coding(&self, other: &Self) -> bool {
        (self.chroma, self.depth, self.colour, self.chroma_location)
            == (
                other.chroma,
                other.depth,
                other.colour,
                other.chroma_location,
            )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ColourSignal {
    pub primaries: u16,
    pub transfer: u16,
    pub matrix: u16,
    pub full_range: Option<bool>,
}

impl ColourSignal {
    // Code 2 is unspecified. A video signal can declare its range independently.
    const UNSPECIFIED: Self = Self {
        primaries: 2,
        transfer: 2,
        matrix: 2,
        full_range: None,
    };

    /// The signalling to request from the system encoder: the source's own,
    /// or nothing when its range is not declared.
    pub(super) fn request(self) -> Option<svelpix_syscodec::Colour> {
        Some(svelpix_syscodec::Colour {
            primaries: self.primaries,
            transfer: self.transfer,
            matrix: self.matrix,
            full_range: self.full_range?,
        })
    }

    /// Colours the score can compare as sRGB-like RGB. The BT.601 primaries
    /// (5 and 6, which Samsung cameras declare) lie within a few thousandths
    /// of BT.709 in chromaticity.
    pub(super) fn metric_supported(self) -> bool {
        matches!(self.primaries, 1 | 2 | 5 | 6)
            && matches!(self.transfer, 1 | 2 | 6 | 13)
            && matches!(self.matrix, 1 | 2 | 5 | 6)
    }
}

struct Bits {
    rbsp: Vec<u8>,
    pos: usize,
}

impl Bits {
    fn new(nal: &[u8]) -> Result<Self, Error> {
        if nal.len() > 16_384 {
            return Err(UNSUPPORTED);
        }
        let mut rbsp = Vec::with_capacity(nal.len());
        let mut zeros = 0;
        for &byte in nal {
            if zeros == 2 && byte == 3 {
                zeros = 0;
                continue;
            }
            rbsp.push(byte);
            zeros = if byte == 0 { zeros + 1 } else { 0 };
        }
        Ok(Self { rbsp, pos: 0 })
    }

    fn bits(&mut self, n: usize) -> Result<u32, Error> {
        let mut value = 0;
        for _ in 0..n {
            let byte = *self.rbsp.get(self.pos / 8).ok_or(INVALID)?;
            value = (value << 1) | u32::from((byte >> (7 - self.pos % 8)) & 1);
            self.pos += 1;
        }
        Ok(value)
    }

    fn flag(&mut self) -> Result<bool, Error> {
        Ok(self.bits(1)? != 0)
    }

    fn ue(&mut self) -> Result<u32, Error> {
        let mut zeros = 0;
        while !self.flag()? {
            zeros += 1;
            if zeros > 30 {
                return Err(INVALID);
            }
        }
        Ok((1 << zeros) - 1 + self.bits(zeros)?)
    }

    fn skip_ue(&mut self, n: usize) -> Result<(), Error> {
        for _ in 0..n {
            self.ue()?;
        }
        Ok(())
    }

    fn skip(&mut self, n: usize) -> Result<(), Error> {
        self.pos += n;
        if self.pos > self.rbsp.len() * 8 {
            return Err(INVALID);
        }
        Ok(())
    }

    fn scaling_list(&mut self) -> Result<(), Error> {
        for size in 0..4 {
            for _ in 0..if size == 3 { 2 } else { 6 } {
                if self.flag()? {
                    self.skip_ue(if size > 1 { 65 } else { 1 << (4 + 2 * size) })?;
                } else {
                    self.ue()?;
                }
            }
        }
        Ok(())
    }

    fn reference_sets(&mut self) -> Result<(), Error> {
        let count = self.ue()?;
        if count > 64 {
            return Err(UNSUPPORTED);
        }
        let mut previous = 0;
        for i in 0..count {
            if i != 0 && self.flag()? {
                self.skip(1)?;
                self.ue()?;
                let mut retained = 0;
                for _ in 0..=previous {
                    if self.flag()? || self.flag()? {
                        retained += 1;
                    }
                }
                previous = retained;
            } else {
                let negative = self.ue()?;
                let positive = self.ue()?;
                previous = negative.checked_add(positive).ok_or(INVALID)?;
                if previous > 64 {
                    return Err(UNSUPPORTED);
                }
                for _ in 0..previous {
                    self.ue()?;
                    self.skip(1)?;
                }
            }
        }
        Ok(())
    }
}

impl Signal {
    pub(super) fn metric_supported(&self) -> bool {
        self.colour.metric_supported()
    }

    pub(super) fn effective_colour(&self, property: Option<BoxRef<'_>>) -> ColourSignal {
        if let Some([a, b, c, d, e, f, range]) =
            property.and_then(|property| property.body.strip_prefix(b"nclx"))
        {
            return ColourSignal {
                primaries: u16::from_be_bytes([*a, *b]),
                transfer: u16::from_be_bytes([*c, *d]),
                matrix: u16::from_be_bytes([*e, *f]),
                full_range: Some(range & 128 != 0),
            };
        }
        // ICC describes the resulting RGB. The YCbCr conversion still follows VUI.
        self.colour
    }
}

/// RBSP bit positions of the VUI range flag and colour description, where
/// the SPS has them.
#[derive(Default)]
struct Fields {
    range: Option<usize>,
    colour: Option<usize>,
}

fn sps(
    nal: &[u8],
    dimensions: (u32, u32),
    chroma: u8,
    depth: u8,
) -> Result<(Signal, Fields), Error> {
    let mut fields = Fields::default();
    let mut bits = Bits::new(nal)?;
    bits.skip(4)?;
    let sublayers = bits.bits(3)? as usize;
    bits.skip(97)?;
    let mut layers = Vec::new();
    for _ in 0..sublayers {
        layers.push((bits.flag()?, bits.flag()?));
    }
    if sublayers != 0 {
        bits.skip((8 - sublayers) * 2)?;
    }
    for (profile, level) in layers {
        bits.skip(88 * usize::from(profile) + 8 * usize::from(level))?;
    }
    bits.ue()?;
    if bits.ue()? != u32::from(chroma) {
        return Err(UNSUPPORTED);
    }
    let (width, height) = (bits.ue()?, bits.ue()?);
    let (visible_width, visible_height) = if bits.flag()? {
        let horizontal = bits.ue()?.checked_add(bits.ue()?).ok_or(INVALID)?;
        let vertical = bits.ue()?.checked_add(bits.ue()?).ok_or(INVALID)?;
        let sub_width = if matches!(chroma, 1 | 2) { 2 } else { 1 };
        let sub_height = if chroma == 1 { 2 } else { 1 };
        (
            width.checked_sub(horizontal * sub_width).ok_or(INVALID)?,
            height.checked_sub(vertical * sub_height).ok_or(INVALID)?,
        )
    } else {
        (width, height)
    };
    // Padding is at most one 64-sample CTU, except that encoders with a
    // minimum picture size (Apple codes a 64x64 image as 160x64) may pad a
    // small picture up to that size.
    let padded = |visible: u32| visible.saturating_add(63).max(MIN_CODED_SIZE);
    if (visible_width, visible_height) != dimensions
        || width > padded(visible_width)
        || height > padded(visible_height)
        || bits.ue()? + 8 != u32::from(depth)
        || bits.ue()? + 8 != u32::from(depth)
    {
        return Err(UNSUPPORTED);
    }
    let poc_bits = bits.ue()? as usize + 4;
    if poc_bits > 16 {
        return Err(INVALID);
    }
    let first = if bits.flag()? { 0 } else { sublayers };
    bits.skip_ue(3 * (sublayers + 1 - first) + 6)?;
    if bits.flag()? && bits.flag()? {
        bits.scaling_list()?;
    }
    bits.skip(2)?;
    if bits.flag()? {
        bits.skip(8)?;
        bits.skip_ue(2)?;
        bits.skip(1)?;
    }
    bits.reference_sets()?;
    if bits.flag()? {
        let count = bits.ue()? as usize;
        if count > 32 {
            return Err(UNSUPPORTED);
        }
        bits.skip(count * (poc_bits + 1))?;
    }
    bits.skip(2)?;
    let mut signal = Signal {
        chroma,
        depth,
        colour: ColourSignal::UNSPECIFIED,
        chroma_location: [0; 2],
        nal_width: 0,
    };
    if bits.flag()? {
        if bits.flag()? && bits.bits(8)? == 255 {
            bits.skip(32)?;
        }
        if bits.flag()? {
            bits.skip(1)?;
        }
        if bits.flag()? {
            bits.skip(3)?;
            fields.range = Some(bits.pos);
            signal.colour.full_range = Some(bits.flag()?);
            if bits.flag()? {
                fields.colour = Some(bits.pos);
                signal.colour.primaries = bits.bits(8)? as u16;
                signal.colour.transfer = bits.bits(8)? as u16;
                signal.colour.matrix = bits.bits(8)? as u16;
            }
        }
        if bits.flag()? {
            signal.chroma_location = [bits.ue()?, bits.ue()?];
        }
    }
    if matches!(signal.colour.transfer, 16 | 18) {
        return Err(Error::Hdr("HEVC HDR transfer function"));
    }
    Ok((signal, fields))
}

/// Declarative SEI stored with the parameter sets. Alternative transfer
/// characteristics can signal PQ or HLG while the VUI declares SDR.
fn sei(nal: &[u8]) -> Result<(), Error> {
    fn value(bytes: &mut &[u8]) -> Result<usize, Error> {
        let mut value = 0usize;
        loop {
            let (&byte, rest) = bytes.split_first().ok_or(INVALID)?;
            *bytes = rest;
            value = value.checked_add(usize::from(byte)).ok_or(INVALID)?;
            if byte != 0xFF {
                return Ok(value);
            }
        }
    }
    let rbsp = Bits::new(nal)?.rbsp;
    let mut rest = rbsp.as_slice();
    loop {
        let kind = value(&mut rest)?;
        let size = value(&mut rest)?;
        let (body, tail) = rest.split_at_checked(size).ok_or(INVALID)?;
        if kind == 147 && matches!(body.first(), Some(16 | 18)) {
            return Err(Error::Hdr("HEVC HDR alternative transfer function"));
        }
        rest = tail;
        if let [0x80] = rest {
            return Ok(());
        }
    }
}

pub(super) fn read(configuration: &[u8], dimensions: (u32, u32)) -> Result<Signal, Error> {
    let (head, mut tail) = configuration.split_first_chunk::<23>().ok_or(INVALID)?;
    let chroma = head[16] & 3;
    let depth = 8 + (head[17] & 7);
    if head[0] != 1 || chroma == 3 || head[17] & 7 != head[18] & 7 {
        return Err(UNSUPPORTED);
    }
    let mut result = None;
    for _ in 0..head[22] {
        let kind = word(&mut tail, 1)? as u8 & 63;
        let count = word(&mut tail, 2)?;
        // One VPS and one SPS. Encoders such as Apple's may store several
        // PPS, and declarative SEI (39 prefix, 40 suffix) is allowed here.
        let limit = match kind {
            32 | 33 => 1,
            34 | 39 | 40 => 64,
            _ => return Err(UNSUPPORTED),
        };
        if count == 0 || count > limit {
            return Err(UNSUPPORTED);
        }
        for _ in 0..count {
            let size = word(&mut tail, 2)? as usize;
            let (nal, remaining) = tail.split_at_checked(size).ok_or(INVALID)?;
            tail = remaining;
            let (header, bytes) = nal.split_first_chunk::<2>().ok_or(INVALID)?;
            if header[0] != kind << 1 || header[1] != 1 {
                return Err(UNSUPPORTED);
            }
            match kind {
                33 => {
                    if result
                        .replace(sps(bytes, dimensions, chroma, depth)?.0)
                        .is_some()
                    {
                        return Err(UNSUPPORTED);
                    }
                }
                39 | 40 => sei(bytes)?,
                _ => {}
            }
        }
    }
    if !tail.is_empty() || depth != 8 || chroma != 1 {
        return Err(UNSUPPORTED);
    }
    let mut result = result.ok_or(INVALID)?;
    result.nal_width = usize::from(head[21] & 3) + 1;
    Ok(result)
}

/// Re-escape an RBSP: an emulation prevention byte goes after two zero bytes
/// when the next byte is 0 to 3.
fn escape(rbsp: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rbsp.len() + rbsp.len() / 64 + 1);
    let mut zeros = 0;
    for &byte in rbsp {
        if zeros == 2 && byte <= 3 {
            out.push(3);
            zeros = 0;
        }
        out.push(byte);
        zeros = if byte == 0 { zeros + 1 } else { 0 };
    }
    out
}

fn set_bits(rbsp: &mut [u8], at: usize, width: usize, value: u32) -> Result<(), Error> {
    for i in 0..width {
        let bit = at + i;
        let byte = rbsp.get_mut(bit / 8).ok_or(INVALID)?;
        let mask = 0x80 >> (bit % 8);
        if (value >> (width - 1 - i)) & 1 == 1 {
            *byte |= mask;
        } else {
            *byte &= !mask;
        }
    }
    Ok(())
}

/// The same `hvcC` with the SPS declaring `colour` instead of what it
/// declares now. Only bits that already exist are rewritten: the range flag
/// and, when present, the colour description. Every other field must read
/// back unchanged.
pub(super) fn declare(
    configuration: &[u8],
    dimensions: (u32, u32),
    colour: ColourSignal,
) -> Result<Vec<u8>, Error> {
    let before = read(configuration, dimensions)?;
    let (head, mut tail) = configuration.split_first_chunk::<23>().ok_or(INVALID)?;
    let chroma = head[16] & 3;
    let depth = 8 + (head[17] & 7);
    let mut out = head.to_vec();
    for _ in 0..head[22] {
        let kind = word(&mut tail, 1)? as u8;
        let count = word(&mut tail, 2)?;
        out.push(kind);
        out.extend_from_slice(&u16::try_from(count).map_err(|_| INVALID)?.to_be_bytes());
        for _ in 0..count {
            let size = word(&mut tail, 2)? as usize;
            let (nal, remaining) = tail.split_at_checked(size).ok_or(INVALID)?;
            tail = remaining;
            let nal = if kind & 63 == 33 {
                let (header, bytes) = nal.split_first_chunk::<2>().ok_or(INVALID)?;
                let (_, fields) = sps(bytes, dimensions, chroma, depth)?;
                let mut rbsp = Bits::new(bytes)?.rbsp;
                let range = colour.full_range.ok_or(UNSUPPORTED)?;
                set_bits(
                    &mut rbsp,
                    fields.range.ok_or(UNSUPPORTED)?,
                    1,
                    u32::from(range),
                )?;
                match fields.colour {
                    Some(at) => {
                        set_bits(&mut rbsp, at, 8, u32::from(colour.primaries))?;
                        set_bits(&mut rbsp, at + 8, 8, u32::from(colour.transfer))?;
                        set_bits(&mut rbsp, at + 16, 8, u32::from(colour.matrix))?;
                    }
                    None if (colour.primaries, colour.transfer, colour.matrix) == (2, 2, 2) => {}
                    None => return Err(UNSUPPORTED),
                }
                [header.as_slice(), &escape(&rbsp)].concat()
            } else {
                nal.to_vec()
            };
            out.extend_from_slice(
                &u16::try_from(nal.len())
                    .map_err(|_| UNSUPPORTED)?
                    .to_be_bytes(),
            );
            out.extend_from_slice(&nal);
        }
    }
    let after = read(&out, dimensions)?;
    if after.colour != colour
        || (
            after.chroma,
            after.depth,
            after.chroma_location,
            after.nal_width,
        ) != (
            before.chroma,
            before.depth,
            before.chroma_location,
            before.nal_width,
        )
    {
        return Err(UNSUPPORTED);
    }
    Ok(out)
}
pub(super) fn payload(mut bytes: &[u8], width: usize) -> Result<(), Error> {
    let mut slices = 0;
    while !bytes.is_empty() {
        let size = word(&mut bytes, width)? as usize;
        let (nal, tail) = bytes.split_at_checked(size).ok_or(INVALID)?;
        let [first, second] = *nal.first_chunk::<2>().ok_or(INVALID)?;
        if first & 0x81 != 0 || second != 1 {
            return Err(UNSUPPORTED);
        }
        match first >> 1 {
            16..=21 => slices += 1,
            35 | 38 => {}
            _ => return Err(UNSUPPORTED),
        }
        bytes = tail;
    }
    if slices == 0 {
        return Err(INVALID);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Bits, Error, escape, read, sei};

    /// `hvcC` that macOS ImageIO wrote for a 64x64 image: Main Still Picture,
    /// coded 160x64 with a conformance window cropping 96 columns.
    const APPLE_64X64: &str = concat!(
        "010370000000B000000000001EF000FCFDF8F800000B03",
        "A00001001740010C01FFFF037000000300B0000003000003001E7024",
        "A1000100224201010370000003",
        "00B0000003000003001EA0142041C18F887B9165537020206008",
        "A20001000944",
        "01C060ACB21014C9",
    );

    #[test]
    fn small_picture_padded_to_encoder_minimum_is_read() {
        let configuration = hex(APPLE_64X64);
        let signal = read(&configuration, (64, 64)).expect("Apple 64x64 hvcC");
        assert_eq!((signal.chroma, signal.depth), (1, 8));
        // The crop must still match exactly, and padding stays bounded.
        assert!(read(&configuration, (65, 64)).is_err());
        assert!(read(&configuration, (64, 63)).is_err());
    }

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).expect("hex"))
            .collect()
    }

    #[test]
    fn declarative_sei_is_walked_and_hdr_transfer_refused() {
        // Content light level, then mastering display after a 0xFF type extension.
        assert!(sei(&[144, 4, 0, 1, 0, 2, 0xFF, 0x8A, 1, 7, 0x80]).is_ok());
        // Alternative transfer characteristics: BT.709 is SDR, PQ and HLG are not.
        assert!(sei(&[147, 1, 1, 0x80]).is_ok());
        for transfer in [16, 18] {
            assert!(matches!(sei(&[147, 1, transfer, 0x80]), Err(Error::Hdr(_))));
        }
        for malformed in [
            &[][..],
            &[0x80],
            &[144, 4, 0, 1, 0x80],
            &[144, 1, 0],
            &[0xFF, 0xFF],
        ] {
            assert!(sei(malformed).is_err(), "{malformed:?}");
        }
    }

    #[test]
    fn escape_inverts_emulation_prevention() {
        assert_eq!(
            escape(&[0, 0, 0, 0, 0, 1, 0, 0, 4]),
            [0, 0, 3, 0, 0, 3, 0, 1, 0, 0, 4]
        );
        for rbsp in [
            vec![0x42, 0, 0, 2, 0, 0, 3, 0x80],
            vec![1, 0, 0, 0, 0, 0, 0, 0x80],
            vec![0x80],
        ] {
            assert_eq!(Bits::new(&escape(&rbsp)).expect("escaped NAL").rbsp, rbsp);
        }
    }
}
