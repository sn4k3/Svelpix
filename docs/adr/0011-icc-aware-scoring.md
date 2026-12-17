# ADR 0011: ICC-aware quality scoring

Status: Accepted (Gate B)

## Context

SSIMULACRA2 expects linear-light RGB with sRGB (BT.709) primaries. Until
now every JPEG was scored as sRGB, whatever ICC profile it carried. For a
Display P3, Adobe RGB or ProPhoto photo, the same 8-bit difference means a
larger colour difference than in sRGB, so those files were scored too
leniently. The specification asks to "honor ICC, sRGB and linear-light
assumptions" and to "test CMYK and wide-gamut inputs or skip them".

Encoding is not affected: Svelpix re-encodes the decoded samples unchanged and
keeps the original ICC profile, so the profile stays valid for the output.
Only the metric needs to know what the samples mean.

## Decision

- `svelpix-container` reassembles the ICC profile from its APP2 chunks
  (`JpegInventory::icc_profile`), only when the chunks are exactly
  `1..=count`.
- `svelpix-codecs::color::ColorProfile` parses ICC v2/v4 **matrix/TRC**
  profiles in pure Rust: `RGB ` with `rXYZ`/`gXYZ`/`bXYZ` and
  `rTRC`/`gTRC`/`bTRC`, or `GRAY` with `kTRC`; `curv` (gamma or table) and
  `para` (types 0–4) tone curves; XYZ connection space. Parsing is bounded
  (tag count, curve length, offsets checked) and never panics.
- The metric converts samples relative-colorimetrically through the D50
  connection space: tone curve → linear → XYZ (D50) with the profile matrix
  → linear sRGB with the inverse of the standard sRGB D50 matrix. Values
  outside the sRGB gamut stay outside [0, 1]; the metric clamps after opsin
  mixing like the reference implementation.
- A profile within rounding of sRGB (matrix within 0.002 of identity, tone
  curve within 0.002 of the sRGB EOTF at every 8-bit code) is scored exactly
  like an untagged file, so existing scores and thresholds do not move for
  sRGB images.
- Scored profiles skip a file with the new reason code
  `UNSUPPORTED_COLOR_PROFILE` when the profile is LUT-only, CMYK, Lab-PCS,
  malformed, or does not match the image (gray profile on a colour image or
  the reverse). The skip happens before decoding. The **Lossless** profile
  ignores the profile, because it never reinterprets pixels.
- The `perceptual_fidelity` check detail records the interpretation:
  `colour: sRGB (no ICC profile)`, `colour: sRGB (ICC profile)` or
  `colour: ICC matrix/TRC to linear sRGB`.

Little CMS 2 was not added. Matrix/TRC profiles cover the profiles cameras
and editors embed in JPEG photos, need about 300 lines of checked Rust and
no new native dependency. LUT-based RGB profiles are rare in photos and are
skipped, not guessed.

## Consequences

- Wide-gamut photos now need a higher JPEG quality to pass the same
  threshold, which is the intended, safer outcome.
- The thresholds were calibrated on sRGB content only. Calibration on a
  provenance-tracked wide-gamut corpus is still open (roadmap).
- `UNSUPPORTED_COLOR_PROFILE` is an additive change to the reason-code
  contract.
- The desktop before/after preview converts matrix/TRC profiles to sRGB the
  same way (clipping colours outside sRGB, after downscaling); untagged,
  sRGB and unusable profiles are shown as sRGB.

## Verification

- Unit tests (`svelpix-codecs`): sRGB recognition (and gamma 2.2 not
  recognized), Display P3 red maps to linear sRGB (1.2249, −0.0421, −0.0197)
  within 0.003, gray gamma 1.8, every truncation of a profile is an error,
  LUT-only and CMYK are `Unsupported`, bad signature and out-of-range tags
  are errors. Container: chunk reassembly out of order, missing, duplicate,
  inconsistent and zero counts.
- Core tests: an sRGB profile gives exactly the untagged scores; Display P3
  changes them; LUT-only, gray-on-RGB and garbage profiles skip Balanced with
  `UNSUPPORTED_COLOR_PROFILE` and no candidates, while Lossless still
  optimizes.
- Real profiles (Windows 11 `spool\drivers\color`, 2026-12-13), embedded in
  generated 640×480 JPEGs at quality 97, Balanced dry run: the Windows
  `sRGB Color Space Profile.icm` and `ewsrgb.icm` were recognized as sRGB
  (same score and quality as the untagged file: 90.78 at q93); Adobe RGB,
  ProPhoto, Wide Gamut RGB and two monitor profiles used the matrix/TRC path
  (q93–q95); `ewgray18`, `ewgray22` and `BlackWhite` on gray images used the
  gray path; `CoatedFOGRA39.icc` (CMYK, 654 KB, split over 10 chunks) and a
  gray profile on an RGB image were skipped with `UNSUPPORTED_COLOR_PROFILE`.
