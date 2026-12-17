# ADR 0015: Motion Photo 1.0 with byte-exact video

Status: Accepted (Gate C, partial: synthetic files only, no device samples)

## Context

Motion Photos were detected and skipped (`UNSUPPORTED_MOTION_PHOTO`). Gate C
asks for supported Motion Photo variants with byte-exact video
preservation, and forbids claims for devices without real samples.

The Motion Photo format 1.0
(<https://developer.android.com/media/platform/motion-photo-format>, read
2026-12-13) stores a primary image with Camera XMP
(`http://ns.google.com/photos/1.0/camera/`, `MotionPhoto` = 1) and a
Container directory (`…/container/`, items in `…/container/item/`). The
video item must be the last bytes of the file. Locations are computed from
the primary image length plus the primary item's optional `Padding`, and
the video item's `Length` is its byte size; readers can locate the video from
the end of the file. The deprecated MicroVideo fields "must be ignored".

Svelpix keeps the original metadata prefix byte-exact and replaces only the
codestream. If the bytes after EOI are also kept byte-exact, the directory
(Padding and Length) still describes the new file correctly. No XMP needs
rewriting.

## Decision

- `svelpix_container::motion::parse` accepts only the strict layout:
  - one standard XMP segment, no extended XMP, valid UTF-8, namespaces found
    by URI (any prefix), attribute-form items only (element-form items are
    rejected), no entity references in values;
  - `Camera:MotionPhoto="1"` and a `Container:Directory`;
  - exactly two items: `Primary` `image/jpeg` (Length absent or 0, optional
    Padding) and `MotionPhoto` `video/mp4` or `video/quicktime` with a
    positive Length and no Padding;
  - Padding + Length equal to the number of bytes after EOI;
  - the video is a sequence of complete top-level ISO-BMFF boxes, `ftyp`
    first, with a `moov` box.
  Anything else (vendor trailers such
  as Samsung's, extra bytes) stays skipped with `UNSUPPORTED_MOTION_PHOTO`
  and the specific reason in the detail. XMP is searched as text, never
  parsed as XML.
- `splice_codestream` appends the source's bytes after EOI unchanged;
  `verify_splice` rejects any difference (`TrailingMismatch`). Inspection
  admits trailing bytes only for a verified Motion Photo, so other files
  still have none.
- Every candidate is checked independently after serialization: the output
  is re-parsed as a Motion Photo and its video must equal the source's video
  byte for byte. The `motion_payload` validation check reports the MIME
  type, size and padding.
- HDR gain maps are checked first. Ultra HDR motion photos were skipped at
  first (see ADR 0016).
- The video is never decoded or re-encoded.

## Amendment (2026-12-16): Ultra HDR motion photos and MicroVideo

- A three-item directory [Primary, GainMap, MotionPhoto] is accepted when
  the middle item is an `image/jpeg` gain map with a positive length and no
  padding. The video is the last Length bytes; padding + map + video must
  equal the trailing length. Inspection requires the motion parser and the
  Ultra HDR parser to agree on the gain-map range and the trailing range;
  otherwise the file is skipped (`UNSUPPORTED_HDR_VARIANT`, layouts disagree).
  The gain map follows ADR 0016 and the video stays byte-exact.
- Legacy MicroVideo is accepted only in its strictest form:
  `MicroVideo="1"`, `MicroVideoVersion="1"`, a digits-only
  `MicroVideoOffset` > 0 equal to the bytes after EOI, no `Container`
  directory, and a video that passes the same ISO-BMFF box check. Any other
  MicroVideo variant stays skipped.
- Both were verified with synthetic files only (regression tests in
  `svelpix-container` and `svelpix-core`); no device sample was tested.

## Consequences

- Motion Photos in the supported layout are optimized like other JPEGs; the
  video is untouched and the still image follows the profile's checks.
- No device has been tested. Device-specific claims (for example vivo or
  Pixel models) stay blocked until real samples with redistribution rights
  are available; COMPATIBILITY.md says so.
- Videos whose `Camera:MotionPhotoPresentationTimestampUs` refers to a frame
  are unaffected (the video is unchanged).
- `SpliceError::UnexpectedTrailing` became `TrailingMismatch` (internal API).

## Verification

- Container tests: v1 layout with and without padding; declared length
  mismatch; vendor bytes after the video; broken box size; missing `ftyp`;
  `MotionPhoto="0"`; MicroVideo-only; extra gain-map item; entity in a value;
  no XMP; truncated and garbled XMP never panic. Splice keeps the video at
  the new end and verification rejects a changed or truncated tail.
- Core test: a decodable 256×192 Motion Photo is optimized under Balanced and
  Maximum compression; lossless candidates also pass the motion-verified
  splice; the output ends with the identical video and re-parses as a Motion
  Photo; a wrong declared length is skipped.
- CLI run (2026-12-13, debug build): a 960×720 Pillow q98 file with a
  5,040-byte MP4 structure went from 230,420 to 90,308 bytes; the last 5,040
  bytes of the output equal the source video, Pillow decodes the output and
  the XMP is intact; `svelpix inspect` reports "Motion photo: yes, Can
  optimize: yes".
