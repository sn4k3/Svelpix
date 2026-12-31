# Testing

## Running

```powershell
cargo test --workspace                 # all crates, including the desktop
cargo test -p svelpix-container          # one crate
cargo test -p svelpix-cli --test cli     # CLI + MCP end-to-end against the built binary
cargo bench -p svelpix-core --bench engine -- --test   # criterion smoke run
```

## Fuzzing

`fuzz/` is a separate cargo-fuzz crate (excluded from the workspace) with
one target for each parser of untrusted input. It needs a nightly toolchain and
`cargo install cargo-fuzz`; see [fuzz/README.md](../fuzz/README.md). Campaigns
and their limits are recorded in [FUZZING.md](FUZZING.md).

## Test corpus and provenance

No photographs are committed. Every test image is **generated in code**:

- `svelpix_container::test_support::minimal_jpeg` builds small structural JPEGs
  (markers only) for parser, HDR, motion, trailing-data and splice tests.
- `svelpix_codecs::synthetic::photo_like` produces deterministic photo-like RGB
  images (gradients, edges, noise that follows luminance). The tests encode them
  with `jpeg-encoder` at known settings.
- PNG, GIF, WebP, TIFF, AVIF and JPEG XL suites generate format-specific
  still images, animations or metadata fixtures in memory. HEIC tests
  generate images with the system codec (WIC, ImageIO or libheif) and skip
  when it is absent. Set `SVELPIX_REQUIRE_HEIC=1` to require the real HEIC
  tests on a configured machine.
- HDR and Motion Photo detection uses synthetic segments that follow the
  published signatures (MPF APP2, `hdrgm`, ISO 21496-1 URN, `GCamera` /
  `Container` XMP, a trailing `ftyp` box). **These are not real device files.**
  Real-device results are listed in
  [COMPATIBILITY.md](COMPATIBILITY.md#tested-devices).

Private samples can be kept in `tests/private/` (ignored by Git). Never commit
them. See [tests/fixtures/README.md](../tests/fixtures/README.md).

## What the suites cover

| Suite | Covers |
| --- | --- |
| `svelpix-container` unit + proptest | Marker parsing bounds, entropy skipping, classification, HDR/motion/trailing detection, Motion Photo 1.0 layout check (padding, length mismatch, vendor trailer, broken MP4 boxes, strict MicroVideo v1 accepted and loose MicroVideo rejected, gain map plus video directory, entities, truncated/garbled XMP), splice and verification (video kept byte-exact, changed tail rejected), DQT parsing and IJG quality fit (exact for IJG tables, `None` for malformed tables); random bytes never panic; Ultra HDR layout check (padding, defaults, version, directory, ranges, MPF, base rendition, per-channel, length, motion), MPF retargeting changes only two fields, ISO 21496-1 parsing (common and separate denominators, early and late MPF, XMP/ISO agreement, multi-channel, backward, reserved flags, version, zero denominator, truncation, extension fields, extra late metadata), splice moving only the listed late segments, corrupted/truncated files never panic; location removal in EXIF, XMP, IPTC and Motion Photo video |
| `svelpix-codecs` | Decode/encode round trip, metric sanity, streamed SSIMULACRA2 bit-identical to the `ssimulacra2` crate (9 sizes × 4 distortions; decoded JPEGs as sRGB, Display P3 and gray), lossless transcode pixel equality (partial MCUs, baseline and progressive), ICC matrix/TRC parsing (sRGB recognition, Display P3 primaries, gray gamma, truncation and malformed profiles), display rendering to sRGB; gain-map HDR reference (identical = 100, q30 < q90, size mismatch rejected), PQ reference points, bilinear map sampling |
| `svelpix-core` | Identity validation (including a second synthetic display name), reason codes, policy, inspection decisions, optimization with metadata preservation, Lossless profile (pixel-exact, independent decode check, minimum savings), region selection (smooth/detailed, deterministic, small images), skip paths; Ultra HDR optimization (gain map and parameters byte-identical, HDR score on every passing lossy candidate, inconsistent MPF skipped, ISO-only file with a late MPF index optimized and its MPF moved), HDR memory estimate; Ultra HDR Motion Photo and MicroVideo optimization keeping the gain map and video byte-exact; location removal and size limits in every writable format (`tests/location_and_limit.rs`) |
| `svelpix-runtime` (unit + `tests/batch.rs`) | In-place replacement: fault matrix (I/O error and crash at five steps, with and without backups), locked file, changed source, failed backup, read-only and hard-linked refusals, indeterminate commit, restore, backup pruning (age, altered and missing backups, unfinished entries). Discovery (relative layout, Unicode names, exclusions), writer (collision rename, no-clobber, containment, verification, source-change precommit), settings (round trip, recovery, backup of invalid files, migration), history (recording, dry-run exclusion, stats, privacy mode, retention, clear, persistence, newer-schema refusal), end-to-end batches including `ALREADY_OPTIMIZED` dedupe, memory budget (reservation waits, release, cancel; over-budget file skipped with `RESOURCE_LIMIT`), size limits and name patterns |
| `svelpix-core` added formats (`tests/avif.rs`, `svg.rs`, `ico.rs`, `icns.rs`, `icns_optimize.rs`, `simple_sources.rs`, `tiff_pages.rs`) | AVIF transparency kept exactly and hostile alpha layouts refused; SVG crash and bomb documents on a 2 MB thread, external files never read, rendering, size rules, optimizer checks and location removal; ICO optimization and creation, refused layouts and limits; ICNS entries read by the test’s own parser, ICNS optimization with copied entries, table of contents, refused layouts, location rules and second runs; every TGA, QOI and Netpbm variant against generated pixels; multi-page TIFF page order, byte-identical verbatim pages, metadata removal on every page and refusal to convert or resize |
| `svelpix-i18n` | Catalog parsing, key parity across locales, `$app` use, negotiation (pt-BR, pt-PT, de-AT, zh scripts, fallback), formatting |
| `svelpix-mcp` | Default deny, grant containment, tool responses, `export_images` confirmation and resized copies, `validate_image` within read roots, unique tool names |
| `svelpix-cli` (`tests/cli.rs`) | Exit codes, JSON/JSONL output, history dedupe and `history` commands, `export`/`validate`/`benchmark` commands, real MCP stdio session (9 tools). Every spawned binary gets its own `SVELPIX_CONFIG_DIR` so tests never touch real settings or history |
| `svelpix-desktop` | Single-instance handoff (Unicode paths, activation, lock release), queue model (event application, clearing, display names, filter/search/sort, removal keeping active rows), UI scale steps and exclusion pattern parsing, preview preparation (box downscale, BGRA order, EXIF orientations 3/6/8, grayscale, ICC conversion to sRGB) |

## Desktop packaging checks

On 2026-12-15 the Linux x64 build ran under Xvfb with Mesa Vulkan.
Eight concurrent launches left one process and one visible window. The
AppImage passed `scripts/check-linux-packages.sh`. Installation checks
covered Debian 12, Rocky Linux 10 and Arch Linux in disposable containers.
The reduced Red Hat UBI repositories lacked the desktop dependencies.

The Linux ARM64 cross-build ran the desktop tests and opened a single
X11 window under QEMU. The ARM64 AppImage runtime extracted its contents
and the bundled CLI printed its version. Native ARM64 hardware and both
macOS architectures still need verification on their respective runners.

## Manual checks (not automated yet)

GPUI drag and drop, file dialogs, theme following and live language switching
are not covered by automated tests. Last manual check (Windows 11, debug
build): the window opened titled with the display name, it followed the system
dark theme, it rendered in pt-PT automatically on a pt-PT system, and the
first-run output-folder card was shown.

GUI batch pass (Windows 11, debug build, dark theme, Balanced): the app was
started with `SVELPIX_CONFIG_DIR` pointing at a temporary settings folder
(auto-optimize and subfolders on, temporary output folder) and a folder path
argument containing `a.jpg`, `sub\b.jpg` and `notes.txt`. Both JPEGs were
optimized into `out\trip\` and `out\trip\sub\` (178 KiB → 133 KiB and
37.9 KiB → 30.7 KiB), the text file was not queued, the summary and totals
were shown, and SHA-256 hashes of all three originals were unchanged. A window
capture showed the queue cells misaligned with the column headers; this was
fixed (rows now take the full width) and the rerun capture showed them aligned.
Drag and drop and the native file dialogs: the owner ran the manual pass on
2026-12-14 (dragging photos and a folder, *Add files*, *Add folder*, *Choose
output folder*) and marked it done with no problems reported; no further
details were recorded. Live theme/language switching and the keyboard
shortcuts were not part of that pass.

Before/after preview (same day): an image stored sideways with EXIF
orientation 6 was optimized, its row was clicked (mouse messages posted to
the window) and both sides were shown upright, fitted inside the neutral
surround; **Close** returned to the queue.

Settings → History (same day, pt-PT, light theme, temporary
`SVELPIX_CONFIG_DIR`): after one file was optimized the section showed the
switches, the retention buttons and the totals line; the first click on
**Clear history** armed the button (confirmation label), the second deleted
the entry, showed the "1 entry deleted" notice and the "history is empty"
line. In a second pass the CLI recorded two optimized files and two
`ALREADY_OPTIMIZED` skips into a temporary history; the app's Settings then
listed all four, newest first, with UTC times, file names, size changes and
the localized skip reason, and the pt-PT totals line used the plural forms.
Window captures were taken with `PrintWindow` and clicks were posted as mouse
messages.

History across processes (Windows 11, debug build, 2026-12-13): with a
temporary `SVELPIX_CONFIG_DIR`, the desktop app optimized a folder passed on
the command line and recorded it (`svelpix history list` showed the entry,
190 KiB → 168 KiB); `svelpix optimize` on the app's output folder then
skipped the file with `ALREADY_OPTIMIZED`.

Color profiles (Windows 11, 2026-12-13): JPEGs generated with 13 ICC
profiles from `C:\Windows\System32\spool\drivers\color` (sRGB, Adobe RGB,
ProPhoto, Wide Gamut RGB, two monitor profiles, three gray profiles, a
654 KB CMYK profile split over 10 chunks, and a gray profile on an RGB image)
were run through a Balanced dry run. Results are in
[ADR 0011](adr/0011-icc-aware-scoring.md#verification).

In-place replacement (Windows 11, NTFS, 2026-12-13): with a temporary
`SVELPIX_CONFIG_DIR`, `--replace` without `--yes` was refused (exit 2);
with `--yes` a 116 KiB photo was replaced (29.6 KiB) and backed up; a rerun
skipped it with `ALREADY_OPTIMIZED`; `journal restore 1` brought back the
original (SHA-256 equal). See [ADR 0012](adr/0012-in-place-replacement.md).

## Regression procedure

1. Reproduce with a generated fixture where possible. If only a private file
   shows the problem, reduce it to a structural fixture (markers only) or
   describe it with `svelpix inspect --json`.
2. Add the failing test first, then fix.
3. Any change to container parsing, metadata, HDR or motion handling needs a
   test for the preserved case **and** for the skip case.
