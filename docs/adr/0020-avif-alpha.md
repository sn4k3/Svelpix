# ADR 0020 — AVIF transparency

Status: Accepted

## Context

Svelpix skipped every AVIF with transparency and could not convert a
transparent image to AVIF. AVIF keeps transparency in a second, monochrome AV1
image, linked to the colour one, of the same size and bit depth and in full
range ([AVIF §4.1](https://aomediacodec.github.io/av1-avif/)).

Transparency has to survive exactly. `rav1e`, which codes the colour, has no
lossless mode: its finest quantizer still changes samples
([rav1e#151](https://github.com/xiph/rav1e/issues/151)).

## Decision

- **The alpha plane is coded by `gamut-av1` 0.6.0**, lossless, monochrome,
  10-bit like the colour image. The version is pinned: the crate is young.
- **Every coded plane is decoded before use** by `av1oxide`, which shares no
  code with the encoder, and compared sample for sample. Every candidate copy is
  then decoded again and compared. A difference refuses the file.
- **Converting** takes alpha that is exactly 8-bit (16-bit values are multiples
  of 257), coded as `round(a × 1023 / 255)`, which rounds back to `a`. Other
  16-bit alpha is skipped with `CONVERSION_ALPHA_UNSUPPORTED`. An image that is
  opaque everywhere gets no alpha item. Grayscale with transparency is coded at
  10 bits, the depth the two images must share.
- **Optimizing copies the alpha image byte for byte** and re-encodes the colour
  only. Colour under fully transparent pixels is black in the score.
- **Reading** scales 10- and 12-bit alpha to 16 bits. For targets that hold 8
  bits (WebP, GIF, BMP, ICO) it is rounded to 8 bits before the opacity tests.

Skipped, with a reason code:

| Input | Why |
| --- | --- |
| Premultiplied alpha (`prem`) | The colour values would have to be converted |
| Alpha of another size or depth, limited range, or with its own `colr` | Not what AVIF allows, or ambiguous |
| Alpha whose rotation, mirroring or crop differs from the image's | The planes would not line up |
| Depth maps, gain maps, further images | Not transparency |
| Resizing a transparent AVIF in its own format | The alpha image is never re-encoded there; convert to another format instead |
| Optimizing when colour and alpha share one `av1C` property and the new colour coding differs | Replacing it would change the alpha image's description |

## Consequences

- Transparency adds its plane at full size: a lossless alpha image can be larger
  than the colour image, and a converted copy larger than the PNG it came from.
- The lossless encoder writes AV1 level 6.0 at most, so transparent copies are
  limited to 35.6 megapixels (`RESOURCE_LIMIT`), below the 8192×8192 of opaque
  AVIF.
- The existing AVIF memory estimate (160 bytes per pixel) is unchanged: see the
  measurements below.
- A PNG or TIFF copy of a Svelpix AVIF is 16-bit, with alpha at the stored 10-bit
  precision; it rounds to the original 8-bit values.

## Alternatives

- **`rav1e` at quantizer 1 with correction passes**: exact only for readers
  that round, and it can store opaque as 1021 of 1023. Kept as the fallback if
  `gamut-av1` has to be dropped.
- **libaom**: a second native build for one plane.

## Verification

- Planes are exact for noise, gradients, hard and soft edges from 1×1 to
  4161×11 and 11×4161 (more than one AV1 tile).
- On Windows x64, transparent AVIFs written by Svelpix from synthetic images
  (colour and grayscale, up to 6000×4000) were decoded by libavif 1.4.2 with
  dav1d 1.5.3 (Pillow 13.0.0): the alpha values equal the source's.
- Transparent AVIFs written by that libavif (4:2:0, 4:4:4, grayscale, rotated,
  with XMP) were optimized; dav1d reads the same alpha from both files.
- Peak memory of a 24-megapixel conversion was 2.8 GiB opaque and 3.0 GiB with
  random alpha, about 134 bytes per pixel.

Not verified: browsers, Windows' AV1 extension, other platforms, and a fuzz run
of the `avif_alpha` target (no nightly toolchain was available).
