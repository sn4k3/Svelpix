//! Exif figures 34 and 35, APP2 FPXR version 0. Offsets refer to FlashPix streams,
//! never to the primary JPEG codestream. Validate the group as a whole
//! and leave it at its original byte positions in the metadata prefix.
use crate::jpeg::{Segment, SegmentKind};

const ID: &[u8] = b"FPXR\0";

pub(super) fn classify(data: &[u8], segments: &mut [Segment]) {
    let is_fpxr = |s: &Segment| s.marker == 0xe2 && data[s.payload.clone()].starts_with(ID);
    let Some(start) = segments.iter().position(is_fpxr) else {
        return;
    };
    if segments[..start].iter().any(|s| !s.kind.is_metadata()) {
        return;
    }
    let count = segments[start..].iter().take_while(|s| is_fpxr(s)).count();
    let (group, rest) = segments[start..].split_at_mut(count);
    if rest.iter().any(is_fpxr) || validate(data, group).is_none() {
        return;
    }
    for segment in group {
        segment.kind = SegmentKind::FlashPix;
    }
}

struct Stream<'a> {
    size: u32,
    name: &'a [u8],
    parts: Vec<(u32, &'a [u8])>,
}

fn validate(data: &[u8], group: &[Segment]) -> Option<()> {
    let (directory, parts) = group.split_first()?;
    let list = data
        .get(directory.payload.clone())?
        .strip_prefix(b"FPXR\0\0\x01")?;
    let (count, mut list) = list.split_first_chunk::<2>()?;
    let count = u16::from_be_bytes(*count);
    if count == 0 {
        return None;
    }
    // Never allocate the declared stream sizes or follow the embedded paths.
    let mut streams = Vec::new();
    for _ in 0..count {
        let (size, rest) = list.split_first_chunk::<4>()?;
        let size = u32::from_be_bytes(*size);
        let (_, path) = rest.split_first()?; // default byte for sparse regions
        let end = path.as_chunks::<2>().0.iter().position(|c| *c == [0, 0])? * 2;
        let name = path.get(..end)?;
        if !name.starts_with(b"/\0") || name.len() == 2 {
            return None;
        }
        list = path.get(end + 2..)?;
        if size == u32::MAX {
            list = list.get(16..)?; // storage class ID
        }
        streams.push(Stream {
            size,
            name,
            parts: Vec::new(),
        });
    }
    if !list.is_empty() {
        return None;
    }
    for part in parts {
        let body = data
            .get(part.payload.clone())?
            .strip_prefix(b"FPXR\0\0\x02")?;
        let (index, rest) = body.split_first_chunk::<2>()?;
        let (offset, payload) = rest.split_first_chunk::<4>()?;
        let stream = streams.get_mut(usize::from(u16::from_be_bytes(*index)))?;
        if stream.size == u32::MAX || payload.is_empty() {
            return None;
        }
        stream.parts.push((u32::from_be_bytes(*offset), payload));
    }
    for mut stream in streams {
        if stream.has_stale_screen_nail_offset() {
            continue;
        }
        // Standard streams may be sparse and out of order.
        stream.parts.sort_unstable_by_key(|&(offset, _)| offset);
        let mut end = 0;
        for (start, bytes) in stream.parts {
            if start < end {
                return None;
            }
            end = start.checked_add(u32::try_from(bytes.len()).ok()?)?;
            if end > stream.size {
                return None;
            }
        }
    }
    Some(())
}

impl Stream<'_> {
    // Some Screen Nail property sets store a later chunk's offset on
    // the first chunk, even when that later chunk does not exist. Validate
    // against the complete bytes in file order. Do not repair the offsets.
    fn has_stale_screen_nail_offset(&self) -> bool {
        let Some((&(first, header), rest)) = self.parts.split_first() else {
            return false;
        };
        let Some(&(last, tail)) = self.parts.last() else {
            return false;
        };
        if !self
            .name
            .starts_with(b"/\0\x05\0S\0c\0r\0e\0e\0n\0 \0N\0a\0i\0l\0_\0")
            || !header.starts_with(b"\xfe\xff\0\0")
            || !tail.ends_with(b"\xff\xd9")
        {
            return false;
        }
        let mut pos = header.len();
        for (offset, bytes) in rest {
            if *offset as usize != pos {
                return false;
            }
            pos += bytes.len();
        }
        if pos != self.size as usize {
            return false;
        }
        if rest.len() >= 2 && first == last {
            return true;
        }

        // This camera stores the JPEG length independently in the last
        // four bytes of its 168-byte property set. Only accept its known
        // stale offsets, with the expected property format and JPEG start.
        const PROPERTY_ID: &[u8] = b"\x31\x02\0\x10\xc0\x6f\xd0\x11\xbd\x01\0\x60\x97\x19\xa1\x80";
        matches!(first, 62_197 | 123_637)
            && header.get(8..24) == Some(PROPERTY_ID)
            && header.get(28..44) == Some(PROPERTY_ID)
            && header.get(168..171) == Some(b"\xff\xd8\xff")
            && header.get(164..168) == Some(&(self.size - 168).to_le_bytes())
    }
}

#[cfg(test)]
mod tests {
    use crate::{analyze, jpeg::JpegInventory, test_support::minimal_jpeg};

    const LIST: &[u8] = b"FPXR\0\0\x01\0\x01\0\0\0\x08\0/\0A\0\0\0";
    const FIRST: &[u8] = b"FPXR\0\0\x02\0\0\0\0\0\0abc";
    const LAST: &[u8] = b"FPXR\0\0\x02\0\0\0\0\0\x05def";

    fn unknown(parts: &[&[u8]]) -> usize {
        let data = minimal_jpeg(&parts.iter().map(|p| (0xe2, p.to_vec())).collect::<Vec<_>>());
        analyze(&data, &JpegInventory::parse(&data).expect("jpeg")).unknown_app_segments
    }

    #[test]
    fn camera_screen_nail_requires_matching_lengths_and_contiguous_chunks() {
        let mut list = b"FPXR\0\0\x01\0\x01".to_vec();
        let mut body = vec![0; 168];
        body[..4].copy_from_slice(b"\xfe\xff\0\0");
        let id = b"\x31\x02\0\x10\xc0\x6f\xd0\x11\xbd\x01\0\x60\x97\x19\xa1\x80";
        body[8..24].copy_from_slice(id);
        body[28..44].copy_from_slice(id);
        body[164..168].copy_from_slice(&12_u32.to_le_bytes());
        body.extend_from_slice(b"\xff\xd8\xff1234567\xff\xd9");
        list.extend_from_slice(&180_u32.to_be_bytes());
        list.push(0);
        list.extend(
            "/\u{5}Screen Nail_1234\0"
                .encode_utf16()
                .flat_map(u16::to_le_bytes),
        );
        let part = |offset: u32, bytes: &[u8]| {
            [b"FPXR\0\0\x02\0\0".as_slice(), &offset.to_be_bytes(), bytes].concat()
        };
        let first = part(62_197, &body[..174]);
        let last = part(174, &body[174..]);
        assert_eq!(unknown(&[&list, &part(62_197, &body)]), 0);
        assert_eq!(unknown(&[&list, &part(123_637, &body[..174]), &last]), 0);
        assert_eq!(unknown(&[&list, &first, &last]), 0);
        assert_eq!(
            unknown(&[
                &list,
                &first,
                &part(174, &body[174..177]),
                &part(177, &body[177..])
            ]),
            0
        );
        assert_ne!(unknown(&[&list, &first, &part(175, &body[174..])]), 0);
        assert_ne!(unknown(&[&list, &part(62_198, &body)]), 0);
        for i in [8, 28, 164, 168, 179] {
            let mut damaged = body.clone();
            damaged[i] ^= 1;
            assert_ne!(unknown(&[&list, &part(62_197, &damaged)]), 0);
        }
        list[12] ^= 1;
        assert_ne!(unknown(&[&list, &first, &last]), 0);
    }

    #[test]
    fn accepts_sparse_out_of_order_streams_but_no_unrelated_app2() {
        assert_eq!(unknown(&[LIST, LAST, FIRST]), 0);
        assert_eq!(unknown(&[LIST, FIRST, LAST, b"unknown"]), 1);
        assert_eq!(unknown(&[LIST, FIRST, b"unknown", LAST]), 4);
    }

    #[test]
    fn rejects_truncated_directories_overlaps_and_invalid_references() {
        for n in 0..LIST.len() {
            assert_ne!(unknown(&[&LIST[..n], FIRST]), 0);
        }
        for n in 0..=13 {
            assert_ne!(unknown(&[LIST, &FIRST[..n]]), 0);
        }
        assert_eq!(unknown(&[LIST, FIRST, FIRST]), 3);
        assert_eq!(unknown(&[LIST, LIST]), 2);
        for index in [5, 6, 8, 9, 12] {
            let mut bad = LAST.to_vec();
            bad[index] = 0xff;
            assert_eq!(unknown(&[LIST, &bad]), 2);
        }
    }
}
