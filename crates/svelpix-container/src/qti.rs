//! Qualcomm (QTI) camera debug data: consecutive APP4 chunks that each start
//! with "QTI Debug Metadata\0". The first chunk's payload begins with the
//! little-endian length of the whole record, counting the identifier once.
//! It is an opaque dump that refers to nothing else in the file.
//!
//! Recognize only a complete, self-consistent group among the leading
//! metadata. Anything else (a gap, a short middle chunk, a length that does
//! not add up, a stray chunk elsewhere) stays unknown data and is skipped.
use crate::jpeg::{Segment, SegmentKind};

pub(crate) const ID: &[u8] = b"QTI Debug Metadata\0";
/// Largest APPn payload: every chunk but the last is full.
const FULL: usize = 65533;

pub(super) fn classify(data: &[u8], segments: &mut [Segment]) {
    let is_qti = |s: &Segment| {
        s.marker == 0xe4
            && s.kind == SegmentKind::UnknownApp
            && data
                .get(s.payload.clone())
                .is_some_and(|b| b.starts_with(ID))
    };
    let Some(start) = segments.iter().position(is_qti) else {
        return;
    };
    if segments[..start].iter().any(|s| !s.kind.is_metadata()) {
        return;
    }
    let count = segments[start..].iter().take_while(|s| is_qti(s)).count();
    let (group, rest) = segments[start..].split_at_mut(count);
    if rest.iter().any(is_qti) || !consistent(data, group) {
        return;
    }
    for segment in group {
        segment.kind = SegmentKind::VendorDebug;
    }
}

fn consistent(data: &[u8], group: &[Segment]) -> bool {
    let Some((last, full)) = group.split_last() else {
        return false;
    };
    if full.iter().any(|s| s.payload.len() != FULL) || last.payload.len() < ID.len() {
        return false;
    }
    let total = ID.len()
        + group
            .iter()
            .map(|s| s.payload.len() - ID.len())
            .sum::<usize>();
    let first = group[0].payload.start + ID.len();
    data.get(first..first + 4)
        .and_then(|b| b.try_into().ok())
        .is_some_and(|b| u32::from_le_bytes(b) as usize == total)
}

#[cfg(test)]
pub(crate) mod fixture {
    use super::{FULL, ID};

    /// APP4 chunks of a QTI record with `body` bytes after the length field.
    pub fn chunks(body: usize) -> Vec<Vec<u8>> {
        let total = ID.len() + 4 + body;
        let mut record = (total as u32).to_le_bytes().to_vec();
        record.extend((0..body).map(|i| (i % 251) as u8));
        record
            .chunks(FULL - ID.len())
            .map(|part| [ID, part].concat())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::fixture::chunks;
    use crate::jpeg::{JpegInventory, SegmentKind};
    use crate::test_support::minimal_jpeg;

    fn kinds(app4: Vec<Vec<u8>>, extra: &[(u8, Vec<u8>)]) -> Vec<SegmentKind> {
        let mut segments: Vec<_> = app4.into_iter().map(|b| (0xE4, b)).collect();
        segments.extend_from_slice(extra);
        let data = minimal_jpeg(&segments);
        JpegInventory::parse(&data)
            .expect("parse")
            .segments
            .iter()
            .filter(|s| s.marker == 0xE4)
            .map(|s| s.kind)
            .collect()
    }

    #[test]
    fn a_complete_group_is_recognized() {
        for body in [10, 65_533, 150_000] {
            let found = kinds(chunks(body), &[]);
            assert!(!found.is_empty());
            assert!(
                found.iter().all(|k| *k == SegmentKind::VendorDebug),
                "{body}: {found:?}"
            );
        }
    }

    #[test]
    fn an_inconsistent_group_stays_unknown() {
        let unknown = |app4, extra: &[(u8, Vec<u8>)]| {
            kinds(app4, extra)
                .iter()
                .all(|k| *k == SegmentKind::UnknownApp)
        };
        // Declared length off by one.
        let mut wrong = chunks(150_000);
        wrong[0][super::ID.len()] ^= 1;
        assert!(unknown(wrong, &[]));
        // A short chunk before the last.
        let mut short = chunks(150_000);
        short[0].pop();
        assert!(unknown(short, &[]));
        // A missing chunk.
        let mut missing = chunks(150_000);
        missing.remove(1);
        assert!(unknown(missing, &[]));
        // Another QTI chunk after a different segment.
        let stray = chunks(10).remove(0);
        let mut app4 = chunks(150_000);
        let tail = app4.split_off(2);
        assert!(unknown(
            app4,
            &[
                (0xE5, b"x".to_vec()),
                (0xE4, tail[0].clone()),
                (0xE4, stray)
            ]
        ));
        // The identifier on another APP number.
        let data = minimal_jpeg(&[(0xE5, chunks(10).remove(0))]);
        let inv = JpegInventory::parse(&data).expect("parse");
        assert_eq!(inv.segments[0].kind, SegmentKind::UnknownApp);
    }
}
