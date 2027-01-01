# ADR 0013: Streamed, bit-identical SSIMULACRA2

Status: Accepted (Gate B)

## Context

Scoring dominated working memory. With `ssimulacra2::compute_frame_ssimulacra2`
a scored 12 MP photo peaked at 1,933 MiB (169 B/px); the batch runner
reserved 208 B/px, so at the default 8 GiB budget any scored photo above
about 40 MP was skipped with `RESOURCE_LIMIT`. The specification asks to
design for 50 MP and 200 MP photographs.

The crate converts both images to linear RGB and XYB at every scale,
clones the reference for every candidate, and keeps the five blurred planes
of all three channels (s11, s22, s12, mu1, mu2) at full resolution.

Thresholds, regional margins and recorded scores all depend on the exact
metric. A different or approximate metric (tiling, reduced precision,
downscaled scoring) would change scores and need a new `METRIC_VERSION` and
recalibration.

## Decision

`svelpix-codecs::metric` restructures the same computation so that its result
is bit-identical to ssimulacra2-rs 0.5.1, with far less memory:

- Linear RGB is produced in bands of rows from the decoded image (the
  conversion is per pixel, so bands equal the whole-image conversion) and is
  never held at full resolution. Each band is converted to planar XYB and
  2×2-downscaled into the next scale.
- The reference's XYB pyramid (16 B/px) is built once per source file and
  reused for every candidate.
- The candidate's full-resolution scale is streamed: bands are converted
  while the previous band is scored, and pushed to one stream per channel.
  The recursive Gaussian's vertical pass at row n only needs horizontally
  blurred rows n−6 and n+4, so each stream keeps a ring of 96 rows per blur.
  SSIM and edge sums accumulate in the same pixel order and precision as the
  crate. Smaller scales (a quarter of the pixels and less) are materialized.
- Operation order, `mul_add`, the blur constants, the 108 weights and the
  scale-loop rule are copied from the crate (BSD-2-Clause, attributed in
  THIRD_PARTY_NOTICES.md). The weights were extracted from the crate source
  by script, not retyped.
- Rows are blurred, and bands converted, in parallel with rayon (already in
  the graph through `ssimulacra2`; now a direct dependency). Each task writes
  disjoint rows, so parallelism does not change results.

`METRIC_ID` and `METRIC_VERSION` stay unchanged, because the scores are the
same. The crate remains a dependency for colour conversion (`LinearRgb`,
`Xyb`) and as the reference in tests.

The job memory estimate drops from 208 to 40 B/px when scoring (base 16 to
24 MiB).

### CPU features (added for 1.0.0)

Release builds target baseline x86-64, which has no fused multiply-add, so
every `mul_add` was a library call and the loops could not be vectorized. The
inner loops now live in `metric::kernels`, written once and compiled a second
time with AVX2 and FMA; that copy runs when the CPU has both. `mul_add` is
correctly rounded either way, and nothing else is fused or reordered, so the
scores keep their exact bits. The cube root and XYB arithmetic of `yuvxyb` are
copied there because a function in another crate cannot be compiled for other
CPU features. 8-bit sRGB samples are converted through a 256-entry table filled
by the crate's own conversion.

On an i9-13900K one 12 MP score took 1.86 s before and 0.62 s after with one
thread, and 0.57 s and 0.19 s with all threads of the performance cores.
ARM64 always has fused multiply-add, so it gains only the table.

### Images under 8 pixels (added for 1.3.0)

The crate refuses a side under 8, which made every lossy copy of such a picture
fail as undecodable. The row source now repeats each pixel until the short side
reaches 8; from 8 pixels on the code path and the scores are unchanged, so
`METRIC_VERSION` stays. Enlarging only that far means a 7×7 picture is judged
like an 8×8 one. Enlarging to 128 pixels, so that all six scales take part, was
measured and rejected: it asks for a nearly exact copy, which JPEG and WebP
cannot give for most tiny pictures with more than one colour.

## Consequences

- Scored photos peak at 31–33 B/px from 12 to 100 MP. At the default budget a
  scored photo fits up to roughly 200 MP; several large photos still run one
  at a time.
- The synthetic corpus runs 2.7× faster with one worker (41.9 s to 15.4 s),
  mostly because the crate's vertical blur and maps ran on one thread.
- About 600 lines of numeric code (plus tests) are now ours to maintain. Upgrading
  `ssimulacra2` means re-running the equality tests; a crate change in the
  metric itself would show up there as a test failure, not silently.

## Verification

- `metric::tests::matches_the_reference_crate_exactly`: same f64 bits as the
  crate for 9 sizes (8×8 to 640×360, odd sizes, heights around the band and
  batch sizes, fewer scales for small images) × 4 distortion strengths.
- `metric::kernels::tests::accelerated_and_portable_copies_are_identical`:
  both copies of every loop give the same bits, at lengths around the vector
  and block sizes (x86-64 CPUs with AVX2 and FMA).
- `tests::metric_matches_the_reference_crate_on_decoded_images`: same bits
  as the crate run on whole-image conversion for decoded JPEGs, untagged
  sRGB, a Display P3 profile and grayscale, at 3 sizes.
- Benchmark corpus (docs/BENCHMARKS.md): identical selections, sizes and
  scores before and after. Peak working set 1,933 to 388 MiB (whole corpus,
  1 worker). Synthetic 50 MP and 100.8 MP photos: 1,505 and 2,993 MiB
  Balanced, where the crate's metric would have needed about 8 and 16 GiB
  (extrapolated at 169 B/px; not run).
