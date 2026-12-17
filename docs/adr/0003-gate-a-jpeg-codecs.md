# ADR 0003: Gate A JPEG codecs and quality metric

Status: Accepted for Gate A. Gate B revisits the encoder (Jpegli) and adds
lossless coefficient optimization.

## Context

Gate A needs a working decode, encode and validate loop for ordinary JPEGs.
The components must be permissively licensed, buildable from source on
Windows, and correct on real files.

## Decision

- **Decode:** libjpeg-turbo 3.1.0 through `turbojpeg` 1.5.1 (features `cmake`
  and `require-simd`). It is built from the source bundled in `turbojpeg-sys`,
  with no prebuilt binaries and no pkg-config.
- **Encode:** `jpeg-encoder` 0.7.1, pure Rust, with optimized Huffman tables,
  Robidoux (ImageMagick-style) quantization tables, the source's chroma
  subsampling, and baseline or progressive output.
- **Metric:** SSIMULACRA2 through `ssimulacra2` 0.5.1. Each candidate is
  scored after full serialization and re-decoding, against the decoded
  original, at full resolution.

## Evidence

- `zune-jpeg` 0.5.15 was tried first as the decoder. On baseline 4:2:0
  output from `jpeg-encoder`, it produced wrong pixels: SSIMULACRA2 scores of
  −819 and −44, while Pillow (libjpeg-turbo) decoded the same files correctly.
  It was replaced by libjpeg-turbo.
- Release build, one worker: a 600×800 Pillow q95 4:2:0 photo-like file went
  from 141,071 to 131,166 bytes at encoder quality 96 (SSIMULACRA2 90.34).
  See [BENCHMARKS.md](../BENCHMARKS.md).

## Consequences

- libjpeg-turbo forces the static MSVC runtime (ADR 0004) and needs CMake and
  NASM at build time.
- The metric assumes sRGB/BT.709 input. ICC profiles are preserved byte-exact,
  but scoring does not color-manage them yet.
- Re-encoding an already well-compressed JPEG with a different quantizer often
  cannot beat the original at a strict threshold. Such files are skipped with
  `INSUFFICIENT_SAVINGS`. Lossless transcoding
  ([ADR 0008](0008-lossless-transcode.md)) now covers part of that case.
- Licenses: IJG attribution is required (NOTICE), and the libjpeg-turbo BSD
  text ships in THIRD_PARTY_NOTICES.md.
