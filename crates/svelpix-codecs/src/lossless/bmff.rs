//! Checked ISO BMFF box framing shared by AVIF and JPEG XL.

#[derive(Clone, Copy, Debug)]
pub(super) struct BoxRef<'a> {
    pub kind: [u8; 4],
    pub raw: &'a [u8],
    pub body: &'a [u8],
}

pub(super) fn take<'a>(rest: &mut &'a [u8]) -> Option<BoxRef<'a>> {
    let (header, _) = rest.split_first_chunk::<8>()?;
    let kind = header[4..8].try_into().ok()?;
    let (size, width) = match u32::from_be_bytes(header[..4].try_into().ok()?) {
        0 => (rest.len(), 8),
        1 => (
            usize::try_from(u64::from_be_bytes(rest.get(8..16)?.try_into().ok()?)).ok()?,
            16,
        ),
        n => (n as usize, 8),
    };
    let (raw, tail) = rest.split_at_checked(size)?;
    let body = raw.get(width..)?;
    *rest = tail;
    Some(BoxRef { kind, raw, body })
}

pub(super) fn push(out: &mut Vec<u8>, kind: &[u8; 4], body: &[u8]) -> Option<()> {
    out.extend_from_slice(
        &u32::try_from(body.len().checked_add(8)?)
            .ok()?
            .to_be_bytes(),
    );
    out.extend_from_slice(kind);
    out.extend_from_slice(body);
    Some(())
}
