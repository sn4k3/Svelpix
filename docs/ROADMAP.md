# Roadmap

Gates follow the private master specification (v1.7, section 18; not in the
repository). An item is done only with evidence: a command that was run and
its result, or a recorded manual check. Version 0.1.0 shipped on 2026-12-18
with Gates A to C. Version 1.0.0, dated 2026-12-23, adds multi-format
optimization, HEIC through the system codecs and format conversion. Version
1.1.0, dated 2026-12-25, adds size limits, names with placeholders, location
removal, savings previews and animated PNG and WebP. Version 1.2.0, dated
2026-12-28, adds watched folders in the desktop app, a tray icon, format
comparison and Start at Windows sign-in. Version 1.3.0, dated
2027-01-01, adds SVG, ICO, ICNS and multi-page TIFF optimization, transparency in
AVIF, TGA, QOI and Netpbm sources and Restore original in History. Earlier
evidence tables are in the Git history of this file.
Last updated: 2027-01-01.

## 1.3.0 release evidence (local, Windows 11 x64, 2026-12-31)

| Command | Result |
| --- | --- |
| `cargo test --locked --workspace` | pass (749 passed, 1 live GitHub test ignored by default) |
| `cargo test --locked --workspace` on Linux x64 (Debian 12 container) | pass (733 passed, 1 ignored) |
| `cargo clippy --locked --workspace --all-targets -- -D warnings`, Windows and Linux | pass |
| `cargo fmt --all -- --check` | pass |
| `cargo deny check` | advisories ok, bans ok, licenses ok, sources ok |
| `./scripts/check-branding.ps1 -RequirePublicRelease` | ok |
| `cargo +nightly fuzz run ico`, 600 seconds | 40 million inputs, no crash |
| `./scripts/package-msi.ps1` | x64 ZIP and MSI built; the packaged `svelpix --version` reports 1.3.0 |
| MSI upgrade from 1.2.0, back and again, and uninstall, on a Windows 10 22H2 virtual machine | pass (test build made before the version was set) |
| GitHub release workflow | not run yet |
| Linux and macOS packages by hand | not recorded |

## 1.2.0 release evidence (local, Windows 11 x64, 2026-12-28)

| Command | Result |
| --- | --- |
| `cargo test --workspace` | pass (1 live GitHub test ignored by default) |
| `cargo clippy --workspace --all-targets -- -D warnings` | pass |
| `cargo fmt --all -- --check` | pass |
| `cargo deny check` | advisories ok, bans ok, licenses ok, sources ok |
| `./scripts/check-branding.ps1 -RequirePublicRelease` | ok |
| `./scripts/package-msi.ps1`, GitHub release workflow | not run yet |
| MSI upgrade and uninstall from 1.1.0, Linux and macOS packages by hand | not recorded |
| macOS tray icon | never built or run on macOS |

## 1.1.0 release evidence (local, Windows 11 x64, 2026-12-25)

| Command | Result |
| --- | --- |
| `cargo test --locked --workspace` | pass (1 live GitHub test ignored by default) |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | pass |
| `cargo fmt --all -- --check`, `typos` | pass |
| `cargo deny check` | advisories ok, bans ok, licenses ok, sources ok |
| `./scripts/check-branding.ps1 -RequirePublicRelease` | ok |
| `./scripts/package-msi.ps1` | x64 ZIP and MSI built; checksums match; the packaged `svelpix --version` reports 1.1.0 |
| GitHub release workflow | pass (run 51852501862, all packages published) |
| MSI upgrade from 1.0.0, Linux and macOS packages by hand | not recorded |

## 1.0.0 release evidence (local, Windows 11 x64, Rust 1.100.1, 2026-12-21)

| Command | Result |
| --- | --- |
| `cargo test --workspace` | pass (1 live GitHub test ignored by default) |
| `cargo clippy --workspace --all-targets -- -D warnings` | pass |
| `cargo fmt --all -- --check` | pass |
| `cargo deny check` | advisories ok, bans ok, licenses ok, sources ok |
| `./scripts/check-branding.ps1 -RequirePublicRelease` | ok |
| GitHub workflows on `db3d8c7` | CI (Windows x64, Linux x64/ARM64, macOS ARM64), Security and CodeQL pass; the informational macOS step that requires HEIC through ImageIO passes on the hosted macOS 15 runner |
| Manual checks in the running app (by the owner) | pass: Convert screen, previews and queue import; multi-format queue and comparison (PNG, GIF first frame, WebP, TIFF, AVIF, JPEG XL, HEIC); search, filter, sort, multi-selection, interface size, high contrast, reduced motion, resource settings, persistent queue, settings import/export, MCP page; live theme and language switching and keyboard shortcuts; ICC-converted preview; CJK at other window sizes, display scaling, preview and results screens; interactive MSI installer and install scripts |

## Shipped

- **Added formats (1.3.0).** SVG and SVGZ, ICO, ICNS and multi-page TIFF
  optimization, AVIF with transparency, and TGA, QOI and Netpbm sources
  ([compatibility](COMPATIBILITY.md#formats-and-operations), ADRs
  [0020](adr/0020-avif-alpha.md), [0021](adr/0021-svg.md),
  [0022](adr/0022-ico.md), [0024](adr/0024-multipage-tiff.md),
  [0025](adr/0025-icns-optimize.md)). Covered by automated tests on generated
  files and short fuzz runs ([FUZZING](FUZZING.md)).
- **Formats per watched folder and Restore original in History (1.3.0).**
- **Desktop tray icon.** Keep batches and watched folders running with the
  window hidden, and start the app minimized or in the tray.
- **Compare formats.** Compare one image across conversion formats by size,
  quality score and before/after preview.
- **Desktop watched folders.** Optimize incoming images into a separate
  folder while the app is open or minimized.
- **Gate A, foundation (0.1.0):** workspace and identity
  ([ADR 0001](adr/0001-workspace-architecture.md),
  [0002](adr/0002-gpui-distribution.md)), bounds-checked JPEG inventory and
  strict skip policy, verified no-clobber writer
  ([0007](adr/0007-output-safety.md)), GPUI desktop app on the shared engine,
  Fluent localization ([0005](adr/0005-localization-fluent.md)), stable
  result contracts and read-only MCP ([0006](adr/0006-mcp-rmcp-stdio.md)).
- **Gate B, adaptive JPEG and safe batches (0.1.0):** lossless transcoding
  ([0008](adr/0008-lossless-transcode.md)), quantization estimate, regional
  check, ICC-aware scoring ([0011](adr/0011-icc-aware-scoring.md)),
  before/after preview, keyboard access, in-place replacement with journal
  and recovery ([0012](adr/0012-in-place-replacement.md)), local history
  ([0010](adr/0010-local-history.md)), streamed SSIMULACRA2
  ([0013](adr/0013-streamed-metric.md)), MCP jobs
  ([0009](adr/0009-mcp-jobs.md)), pseudo-locale and CJK layout check. Jpegli
  was evaluated and not adopted ([0014](adr/0014-jpegli-evaluation.md)).
- **Gate C, HDR and packaging (0.1.0):** Ultra HDR gain maps
  ([0016](adr/0016-ultra-hdr-gain-maps.md)) and Motion Photos
  ([0015](adr/0015-motion-photos.md)) kept byte-exact, first real device set
  (26 vivo X200 Ultra photos, [COMPATIBILITY](COMPATIBILITY.md#tested-devices)),
  portable ZIP with SBOM, per-user MSI ([RELEASING](RELEASING.md)).
- **Specification v1.7 additions (0.1.0):** CLI `export`, `validate`,
  `benchmark` and `watch`; queue search, filter, sort and multi-selection;
  interface size, high contrast and reduced motion; 12 locales; `tracing`,
  Butteraugli, fuzz targets and Criterion benches.
- **Gates D and E, multi-format (1.0.0):** PNG, GIF, static WebP,
  single-image TIFF, static SDR AVIF and static JPEG XL; HEIC through WIC,
  ImageIO and libheif ([0017](adr/0017-system-codecs-unsafe-exception.md));
  format conversion to every target plus **Auto (smallest)**
  ([0018](adr/0018-format-conversion.md)); shared file picker and per-format
  settings. Covered by automated tests on generated fixtures.
- **Also in 1.0.0 (added after the first evidence run):** TIFF as an explicit, lossless conversion
  target (not in Auto; camera EXIF carried, thumbnail dropped); BMP as a
  conversion source (core to V5 headers, palettes, RLE, bit fields, embedded
  ICC; optimization skips it) and an explicit target (not in Auto); history
  search, paging and local-time display; opt-in automatic backup retention
  (off by default, never enabled by a settings import); MCP progress
  notifications exercised by a client test (which fixed a missing final
  update); a per-user "Send to" shortcut on Windows (since replaced by the
  File Explorer menu, [0019](adr/0019-explorer-context-menu.md)); a first libFuzzer
  campaign ([FUZZING](FUZZING.md)); the Convert list in alphabetical order
  with Auto first; animated GIF to animated WebP and back, through a libwebp
  FFI module ([0017](adr/0017-system-codecs-unsafe-exception.md),
  [0018](adr/0018-format-conversion.md)); Auto trying PNG and GIF last for
  lossy sources; BigTIFF read and write (automatic over 4 GiB); the High
  Compression profile and profiles shared with Convert; list keys and Delete
  with a confirmation; the backup choice kept when Replace originals is
  toggled. Local evidence on 2026-12-22 (commit `081a340`): `cargo fmt
  --check`, `cargo clippy -D warnings`, `cargo test --workspace` (410 passed,
  1 ignored), `cargo deny check` and `check-branding.ps1
  -RequirePublicRelease` pass. A shortcut written by the app was launched by
  Windows with file arguments. The MSI and the new desktop controls are not
  yet built or checked by hand.
- **Also in 1.0.0 (after commit `081a340`):** GIF XMP read, kept by
  optimization and carried by conversion in both directions (GIF to WebP and
  back, still and animated); **Drop unrecognised metadata** extended from
  JPEG to GIF application extensions, WebP chunks and JPEG XL boxes (AVIF
  and HEIF stay out, see [0018](adr/0018-format-conversion.md)); a
  `drop_unknown` fuzz target (first run on 2026-12-23). Local evidence on 2026-12-22:
  `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test --workspace`,
  `cargo deny check` and `check-branding.ps1` pass, and a real Photoshop GIF
  with XMP (155 frames) converts losslessly to WebP in a CLI dry run.

## Open items

### Added formats

- Try previews, the Inspect window and Compare formats by hand with each
  format added in 1.3.0.
- Real files: scanner TIFFs, drawings from several editors, icons from other
  tools.
- Browsers and the Windows AV1 extension with transparent AVIF copies.

### Accessibility

- A screen-reader pass of the desktop app.

### Real files and calibration

- Real device samples: iPhone, Pixel and Samsung (HEIC, gain maps, motion
  photos), vivo Motion Photos and other vivo firmware. Claims stay limited to
  the tested files.
- Conversions of real camera files.
- Profile and regional-margin calibration on a provenance-tracked corpus with
  blinded visual comparisons.
- HDR proxy calibration (including alternate-colour-space gain maps); Apple's
  auxiliary gain-map image is still skipped.
- Wide-gamut threshold calibration; LUT-based RGB profiles are still
  unsupported.
- Re-evaluate Jpegli on a real-photo corpus, with a binding that fits the
  static CRT and returns errors.

### Platforms and robustness

- HEIC on a physical Mac (only the hosted macOS 15 runner so far).
- In-place replacement on FAT/exFAT and network drives, real power-loss
  tests.
- MCP: MCP Inspector or real-client verification, cross-process
  reservations.
- Longer fuzzing with instrumented C codecs and real AVIF, HEIC and JPEG XL
  seeds, longer runs of the new `bmp`, `drop_unknown` and `tiff` targets
  ([FUZZING](FUZZING.md) lists the limits of the first campaign).
- Benchmark numbers from the new runner.

### Product

- CLI: clap's parse errors and syntax tokens such as `[default: …]` are
  still English.
- Native-speaker review of the catalogs (especially `nl`, `ko`, `zh-Hant`
  and CJK).
- The File Explorer menu in the first level of the Windows 11 right-click menu
  (it is under Show more options). That needs a signed package identity
  ([0019](adr/0019-explorer-context-menu.md)).
- HDR AVIF, RAW and PSD stay out of scope for now. Converting or resizing
  multi-page TIFF is not offered.
- JPEG 2000 is left out: `hayro-jpeg2000` 0.6.0 opened a truncated codestream
  in strict mode without an error and changed pixels (2026-12-30).

### Planned features

Ideas accepted for later releases, not started and in no fixed order.

- **Web export.** Several widths in AVIF, WebP and JPEG, with ready-to-paste
  `<picture>` code.
- **Folder analysis.** Find which folders and formats waste the most space.
- **Duplicate finder.** Exact and near-identical photos. Report only:
  originals are never deleted.
- **CI use.** A GitHub Action that fails when a repository contains images
  that could be much smaller.

### Planned format support

- **Animated WebP and APNG optimization.** Implemented. Same-format optimization
  preserves frame rectangles, timing and loop count.

## Owner-side items

Open:

1. **Real HDR and Motion Photo device samples** with redistribution rights,
   and a provenance-tracked corpus of real photographs.

Settled for 0.1.0: name and clearance, publisher (PTRTECH), security and Code
of Conduct contacts, support channel (GitHub Discussions), public repository
with a protected `release` environment, and unsigned releases (see
[RELEASING](RELEASING.md)).
