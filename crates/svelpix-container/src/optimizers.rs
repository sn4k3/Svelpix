//! Signature comments that other JPEG optimizers write into their output.
//! A match only says that the file was already optimized by that tool; it
//! never changes how the file is parsed.
use crate::jpeg::{JpegInventory, SegmentKind};

/// Comment prefix and tool name. Matched case-sensitively at the start of a
/// COM segment.
const SIGNATURES: &[(&[u8], &str)] = &[
    (b"Optimized by JPEGmini", "JPEGmini"),
    (b"Compressed by jpeg-recompress", "jpeg-recompress"),
];

/// Name of the optimizer that left its signature comment in `data`, if any.
pub fn signature(data: &[u8], inv: &JpegInventory) -> Option<&'static str> {
    inv.segments
        .iter()
        .filter(|s| s.kind == SegmentKind::Comment)
        .filter_map(|s| data.get(s.payload.clone()))
        .find_map(|text| {
            SIGNATURES
                .iter()
                .find(|(prefix, _)| text.starts_with(prefix))
                .map(|&(_, name)| name)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::minimal_jpeg;

    fn tool(comment: &[u8]) -> Option<&'static str> {
        let d = minimal_jpeg(&[(0xFE, comment.to_vec())]);
        signature(&d, &JpegInventory::parse(&d).expect("parse"))
    }

    #[test]
    fn recognizes_known_optimizer_comments_only() {
        assert_eq!(tool(b"Optimized by JPEGmini 3.18.32.25"), Some("JPEGmini"));
        assert_eq!(
            tool(b"Compressed by jpeg-recompress"),
            Some("jpeg-recompress")
        );
        // Ordinary comments, other casing and text elsewhere in the comment.
        assert_eq!(tool(b"Holiday 2026"), None);
        assert_eq!(tool(b"optimized by jpegmini"), None);
        assert_eq!(tool(b"Photo. Optimized by JPEGmini"), None);
        // Text outside a comment segment does not count.
        let d = minimal_jpeg(&[(0xE5, b"Optimized by JPEGmini".to_vec())]);
        assert_eq!(
            signature(&d, &JpegInventory::parse(&d).expect("parse")),
            None
        );
    }
}
