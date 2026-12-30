# ADR 0016: Ultra HDR gain maps kept byte-exact, HDR rendition checked

Status: Accepted (Gate C, first gain-map variant). Cross-checked against
the reference codec (libultrahdr v2.0.2); not yet validated on real device
samples.

## Extension for RGB gain maps

The original single-channel decision below now also covers three-component
gain-map JPEGs. Following the [Android gain map equations](https://developer.android.com/media/platform/hdr-image-format)
and [libultrahdr channel records](https://github.com/google/libultrahdr/blob/main/lib/src/gainmapmetadata.cpp),
the validator samples each RGB channel independently. Shared parameters
apply to all three channels. Per-channel ISO metadata requires three complete,
valid records and an RGB map. When scalar XMP is present it must agree
with every ISO channel. XMP arrays remain unsupported.

The map must fit within the base image dimensions so it fits the batch
memory reservation. The original MPF and gain map verification still apply.
The splice can also move self-contained comments, ICC chunks, XMP, recognized
camera settings and ISO metadata from before the first scan, retaining their
order and checking every byte. Late Exif and metadata between scans remain
unsupported. RGB reconstruction and retargeting have synthetic test coverage,
and three real vivo X200 Ultra RGB gain-map photos were optimized and checked
independently on 2026-12-14 ([COMPATIBILITY](../COMPATIBILITY.md#tested-devices)).
Sections below written before this extension describe multi-channel maps
as skipped; this extension supersedes them.

## Context

The specification (§6) makes HDR gain maps the defining feature: optimize
only the primary (SDR) image, keep the compressed gain map byte-for-byte,
reassemble the container with correct offsets, and validate both the SDR
base and the reconstructed HDR result. Until now every gain-map or MPF
signal was skipped with `UNSUPPORTED_HDR_VARIANT`.

Android Ultra HDR v1 (JPEG_R) is documented publicly
(<https://developer.android.com/media/platform/hdr-image-format>):

- The primary image's XMP carries `hdrgm:Version="1.0"` and a GContainer
  directory: a `Primary` item, then a `GainMap` item with `Item:Length`.
  The gain map is located from the primary image length plus `Padding`.
- The gain map is also an MPF secondary image. MPF offsets are relative to
  the MPF TIFF header, so the primary entry's size and the gain-map entry's
  offset change when the primary image changes length.
- The gain-map JPEG carries the `hdrgm` parameters (`GainMapMin/Max`,
  `Gamma`, `OffsetSDR/HDR`, `HDRCapacityMin/Max`, `BaseRenditionIsHDR`).
- HDR = (SDR + offset_sdr) × 2^(log_boost × weight) − offset_hdr, with
  log_boost interpolated between min and max by the gamma-decoded map.

## Decision

Support one strict layout (`svelpix_container::gainmap`), with the gain-map
parameters in hdrgm XMP, ISO 21496-1, or both:

- XMP form: one standard XMP segment in each image, attribute form only; directory
  is exactly `Primary` (`image/jpeg`, no length) and `GainMap`
  (`image/jpeg`, positive length, no padding); declared sizes match the
  bytes after EOI exactly.
- The gain map is a complete single-channel 8-bit Huffman JPEG with
  `hdrgm:Version="1.0"`, one value per property, `BaseRenditionIsHDR` false,
  and values in range (|log2| ≤ 16, gamma in (0, 64], offsets in [0, 1],
  capacity max > min ≥ 0).
- ISO 21496-1 form (libultrahdr's default output, no XMP): one version-only
  ISO segment in the primary image (minimum version 0) and one ISO segment
  in the gain map with single-channel parameters, forward direction (SDR
  base), no reserved flag bits, non-zero denominators. The same ranges
  apply. Fields after the known ones (a later writer version) are kept but
  not read. Without a directory, the MPF index alone locates the map, which
  must end the file. The binary layout follows libultrahdr's reader
  (`gainmapmetadata.cpp`, Apache-2.0); the standard itself is not freely
  available, so the readings were cross-checked against `ultrahdr_app -P`.
- When both forms are present, every value must agree within 1e-3
  (relative); otherwise the file is skipped.
- One MPF segment with version `0100`, exactly two images; the primary
  entry describes the primary image and the second entry locates the gain
  map exactly. The MPF segment may sit after the image tables (libultrahdr
  writes it just before the scan) if it is the only late metadata segment
  and precedes the scan; the splice then moves it, unchanged, to the end of
  the leading metadata, and verification checks exactly that.
- With a Motion Photo in the same file only in the layout of ADR 0015's
  2026-12-16 amendment (gain map item between the primary and the video;
  both parsers must agree on every range).

An explicit zero padding value on the XMP gain-map item is treated as absent.
For ordinary two-image files, an understated, nonzero MPF primary size is
accepted only if the parsed end of the primary JPEG, the MPF gain-map offset
and size, and the XMP directory locate the same complete gain-map JPEG. It
must follow the primary immediately and end at EOF. The existing verified
vivo layout has its own rules for accounting for the camera trailer.

Everything else (at the time: multi-channel or per-channel maps, now covered
by the RGB extension above; Adobe/Apple variants
without this directory or ISO metadata, depth maps, extra MPF images,
other HDR + motion layouts) stays inspect-only with a precise detail.

Output: the existing splice (byte-identical metadata prefix and trailing
bytes, verified), then `gainmap::retarget` rewrites only the two MPF fields,
then the output is parsed again and must locate a byte-identical gain map
with identical parameters. The XMP needs no change. The validation report
records the gain map's size and BLAKE3 hash.

HDR validation: for scored profiles, the source's HDR rendition is built
at full boost (weight 1, the strongest amplification) and every lossy
candidate that passes the SDR checks is rendered with the same gain map
and must reach the same SSIMULACRA2 threshold. Lossless candidates have
identical pixels, so their HDR rendition is identical by construction.

Scoring space: linear HDR with SDR white at 203 cd/m² (BT.2408), encoded
with PQ (ST 2084), then given to SSIMULACRA2 as if it were an sRGB signal.
This is a perceptual proxy, not a standardized HDR metric, and it is not
calibrated.

ISO 21496-1 metadata may declare that the map applies in the alternate
(HDR) colour space (`useBaseColorSpace` 0, libultrahdr's default). The
proxy still applies it in the base colour space and the validation detail
says so; the gain map and its metadata are preserved byte-exact either way,
so this affects only the score, not what a viewer shows.

## Evidence (2026-12-14)

- Unit tests: layout acceptance (with and without padding, defaults),
  retargeting (only the two MPF fields change), rejection of version,
  directory, range, MPF, base-rendition, per-channel, length and motion
  cases, and no panics on corrupted or truncated files.
- Optimizer tests: the output keeps a byte-identical gain map and
  parameters, `hdr_gain_map` passes, every passing lossy candidate has an
  HDR score at or above the threshold; an inconsistent MPF index is skipped
  with `UNSUPPORTED_HDR_VARIANT`.
- Metric test: identical HDR rendition scores 100, quality 30 scores below
  quality 90.
- End to end (synthetic 12 MP Ultra HDR file, Maximum compression):
  4,581,126 → 2,856,010 bytes, SDR 80.41, HDR proxy 88.06. An independent
  Python/Pillow check read the MPF index of the output, found the primary
  size and gain-map offset retargeted, the gain map byte-identical at the
  end of the file, and decoded both images.
- libultrahdr cross-check (v2.0.2, commit d8e97e3, built in a temporary
  folder and deleted afterwards): a 2048×1536 PQ BT.2100 scene encoded with
  `ultrahdr_app -M 0 -q 95` (single-channel map, ISO only, MPF before the
  scan). Svelpix inspected it as optimizable and wrote 713,552 → 570,611 bytes
  (Balanced, HDR proxy 93.23) and → 186,459 bytes (Maximum compression,
  HDR proxy 90.64). `ultrahdr_app -P` reported identical metadata for source
  and outputs (max boost 49.2611, gamma 1, offsets 0, capacity 1–49.2611);
  `ultrahdr_app -m 1 -o 2` decoded all three to PQ. Decoded HDR versus the
  decoded source: PSNR 59.13 dB (Balanced) and 53.80 dB (Maximum
  compression); the source itself was 52.10 dB from the original scene. The
  multi-channel variant (`-M 1`) was skipped by the build tested then
  (`multi-channel gain map`); it was not re-tested after the RGB extension.
- Memory (1 worker, Balanced): 12 MP 383 → 565 MiB, 50 MP 1,515 →
  2,280 MiB (about 47 B/px); the job estimate uses 56 B/px for scored HDR.

## Consequences

- Ultra HDR v1 photos are optimized instead of skipped; the gain map and
  every other byte outside the primary codestream and the two MPF fields
  are unchanged.
- On the synthetic files the HDR proxy scored above the SDR score, so the
  SDR threshold decided. Whether the proxy ever binds, and what threshold
  it needs, must be calibrated on real HDR photos with visual comparison.
- Real vivo X200 Ultra results are in
  [COMPATIBILITY](../COMPATIBILITY.md#tested-devices).
- Not done: real device samples from Pixel, Samsung and iPhone, a libultrahdr
  re-check of RGB maps, alternate-colour-space scoring, Adobe and Apple variants,
  partial-boost renditions.
