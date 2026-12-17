# ADR 0008: Lossless JPEG transcoding as a verified candidate

Status: Accepted (Gate B, first item)

## Context

Gate A re-encoded every file. JPEGs saved with standard Huffman tables
(common for cameras, phones and many libraries) carry entropy-coding overhead
that can be removed without touching the image. Re-encoding alone also skipped
already-efficient files (`INSUFFICIENT_SAVINGS`) that this could still shrink.
The Lossless profile (LOSS-01) needs an exact, documented invariant.

## Decision

- `svelpix_codecs::transcode_lossless(data, progressive)` uses libjpeg-turbo's
  `tj3Transform` with `TJXOP_NONE`, `TJXOPT_OPTIMIZE`, optionally
  `TJXOPT_PROGRESSIVE`, and `TJXOPT_COPYNONE`. Quantized DCT coefficients,
  quantization tables, sampling and dimensions are kept; only Huffman
  tables and scan structure change.
- The transcoded codestream goes through the same splice as re-encodes: the
  original metadata prefix is kept byte for byte, then the container is
  verified.
- **Invariant (LOSS-01):** a lossless candidate is accepted only if the
  complete spliced file, decoded at full resolution by libjpeg-turbo,
  produces pixels bit-identical to the decoded original.
- Every profile evaluates two lossless candidates first (optimized baseline,
  progressive). They do not count against the re-encode budget. The Lossless
  profile stops there; lossy profiles continue with the quality search and
  keep the smallest accepted file. Ties prefer the lossless candidate.
- Results report `method` (`lossless_transcode` / `reencode`), `pixel_exact`,
  and `score = null` for lossless candidates.

## Evidence

- Unit test `lossless_transcode_keeps_pixels_exactly` (97×61, 4:2:0, partial
  MCUs on both edges; baseline and progressive).
- Engine tests `lossless_profile_keeps_pixels_and_metadata_exactly` (an
  independent decode comparison plus a prefix byte check) and
  `lossless_profile_respects_minimum_savings`.
- Spot measurements: see [BENCHMARKS.md](../BENCHMARKS.md).

## Consequences

- Restart intervals (DRI/RSTn) are not carried over; the transform does not
  copy them. The image data is unchanged. This is documented in
  COMPATIBILITY.md.
- The invariant is defined on libjpeg-turbo's decode. Coefficient equality is
  implied by the transform; it is not checked separately at the coefficient
  level.
- Files already written with optimized tables or progressive coding usually
  gain little and are skipped under the minimum-savings rule.
