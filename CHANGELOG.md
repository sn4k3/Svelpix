# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - 2026-12-17

First release.

### Changed

- Settings schema 2 adds resource mode, worker limit, minimum savings, exclusions, interface size, high contrast, reduced motion and queue restore; version 1 files load with defaults for the new fields.
- Adopted Svelpix for the desktop, CLI, MCP, Cargo packages and Windows installer.
  Point MCP clients to `svelpix.exe` and use `SVELPIX_CONFIG_DIR` for portable data.
- Desktop: Settings moved from the navigation tabs to an icon button in the title bar,
  beside the pin button (Ctrl+, or Cmd+, on macOS).
- Desktop: an About section in Settings shows the version, description, license, system
  details (OS, build target, displays, language, data folder) and component versions,
  with a button to copy them for support requests.
- The desktop app restores replacement mode, backup mode and automatic replacement after a restart.
  Automatic replacement still switches off when you enter replacement mode or change the backup mode.

### Added

- Windows ARM64: portable ZIP and MSI (`-Arch arm64` in `scripts/package-portable.ps1` and `scripts/package-msi.ps1`, cross-compiled on x64), built by the release workflow next to x64. Not yet tested on ARM64 hardware.
- WinGet: `scripts/winget-manifest.ps1` writes the manifests (package `PTRTECH.Svelpix`, x64 and ARM64 MSIs) from the files of a published release, and `.github/workflows/winget.yml` submits them to microsoft/winget-pkgs with wingetcreate when the `WINGET_TOKEN` secret is set.
- Windows installer: one MSI for every language (`svelpix-<version>-windows-x64-unsigned.msi`) instead of one per language; the installer has no dialogs and the app picks its own language.
- Publisher and copyright holder: PTRTECH (`branding.toml` `[distribution] publisher`). It appears in NOTICE, the About section, the MSI publisher and the Windows file properties (CompanyName, LegalCopyright).
- Desktop queue: an HDR photo written as SDR (Compress as SDR) shows an **HDR → SDR** badge instead of **HDR**.
- Adaptive custom profiles take a quality range: the editor's quality slider gets a second handle for the floor, and the search never goes below it (`CustomProfile.min_quality`, default 40, the lowest quality the search tries, so saved profiles keep their behaviour; a floor above the ceiling acts as the ceiling).
- Desktop: comparison shortcuts 1 (1:1), 0 (fit) and S (slider), shown in the button tooltips; Ctrl pressed twice on the queue opens Quick settings with the General switches (the empty queue shows this as a tip below the add buttons); each optimized row shows its compression level (JPEG quality badge with the SSIMULACRA2 score in the tooltip, or Lossless).
- Desktop comparison: a slider view (one pane, original left of a draggable divider, copy right of it; Tab and the arrow keys move it), a shimmering placeholder while the photos load, and an option to maximize the window while comparing and restore it afterwards (settings `preview_slider`, default `false`, and `preview_maximize`, default `true`). The comparison hides the queue progress bar and Clear queue.
- Copies and exports no longer make numbered duplicates of themselves: when the output name already holds exactly the same bytes (for example a second run with the same settings), nothing is written and the file is skipped with the new reason code `IDENTICAL_OUTPUT_EXISTS`, with `output_path` naming the existing copy.
- Opt-in **Remove metadata** and **Compress as SDR (discard HDR)** (desktop Settings, CLI `--strip-metadata` and `--discard-hdr` on the batch commands; `OptimizationPolicy` and settings gain `strip_metadata` and `discard_hdr`, both default `false`). The source is prepared first (ICC, orientation and HDR/Motion Photo structure kept, or the gain map dropped), then inspected again under the same rules. Camera C2PA credentials keep their separate opt-in. With SDR output, HDR photos can be resized. Not exposed through MCP yet.
- vivo X200 Ultra portrait photos with the blur re-editing album (depth data, unblurred original and a second camera image after the gain map) are recognized; the album is validated stream by stream and kept byte for byte. Any other trailing data is still skipped.
- Desktop: a context menu on queue rows (Open with default app, Show in folder, Remove from list) acting on the selection; Show in folder now opens every selected folder.
- Desktop resize rules no longer skip photos they cannot resize (HDR gain map, motion photo, camera credentials, trailing data): those are optimized at their original size and marked **Not resized**. Results gain `not_resized` (reason code).
- Custom profiles can use adaptive compression: the quality setting becomes a ceiling and the search finds the lowest quality that meets the profile's SSIMULACRA2 score. `CustomProfile` gains `adaptive` (default `false`, so saved profiles behave as before).
- Resize rules for copies: built-in rules (web, email, Full HD, 4K UHD, 12 MP, square 1:1, portrait 4:5, wallpaper 16:9, print 3:2) and named custom rules with long edge, bounding box, megapixel limit, aspect-ratio centre crop and fixed or photo-following orientation. Desktop: a **Resize** section and editor (copies only; untouched photos are optimized as usual). CLI `export`: `--resize`, `--long-edge`, `--max-megapixels`, `--aspect`, `--fixed-orientation`. MCP `export_images`: `resize`, `long_edge`, `max_megapixels`, `aspect`, `fixed_orientation`. Settings gain `resize_profiles` and `active_resize`; `ExportOptions` gains `rules` and `optimize_fallback`. Exports can now also write same-folder copies.
- Replacing originals can now omit supported camera C2PA credentials, with its own opt-in: the desktop switch **Omit camera C2PA credentials when replacing originals** (shown in replacement mode, off by default, not inherited from the copies switch) and CLI `--unsigned-in-place` (requires `--replace`). Settings gain `unsigned_in_place` (default `false`); `BatchRequest` gains `unsigned_in_place`.
- Desktop: a Help (?) menu beside Settings with About, the website, Donate (GitHub Sponsors, PayPal), user guide (also F1), changelog, latest release, issue/question/feature/HDR-compatibility/security report links, copy system information and open settings folder. Links come from `branding.toml` `[distribution]` (`https://` only; unset entries are disabled).
- CLI: `export` (resized JPEG copies with web, e-mail, original-size and custom presets; HDR and motion photos refused; AVIF/JPEG XL/WebP refused until supported), `validate` (independent candidate check, exit code 3 on failure), `benchmark` (`benchmark.json` and `benchmark.csv`, nothing written to images) and `watch` (settled files only, temporary names ignored, history dedup). Shared batch options `--exclude`, `--min-savings-percent`, `--min-savings-kib`, `--resource-mode` (quiet, balanced, maximum) and `--csv`; global `--verbose` and `SVELPIX_LOG` diagnostics without paths or metadata.
- MCP: `validate_image` and `export_images` (requires `confirm_transform`), `get_capabilities.exports`, and progress notifications when a call carries a progress token. Results add `exported`/`would_export` and `export_size`.
- Desktop: queue search, filter, sort and multi-selection with retry, remove and show in folder; interface size 75–200 % (Ctrl+=, Ctrl+-, Ctrl+0); high contrast and reduced motion (follow the system or override); resource mode, worker limit, minimum savings and exclusion patterns; unfinished items restored after a restart; settings import/export (TOML) and resets; an Integrations page with a copyable MCP configuration.
- Ultra HDR motion photos (gain map followed by the video) and strict MicroVideo v1 files are optimized with the gain map and video kept byte-exact and re-verified.
- Dutch (`nl`), Korean (`ko`) and Traditional Chinese (`zh-Hant`) catalogs: 12 languages in total.
- Butteraugli distance as an informational secondary metric in validation reports.
- cargo-fuzz targets for the container parsers and inspection (`fuzz/`), and Criterion benchmarks (`cargo bench -p svelpix-core`).
- Desktop copies can be saved next to each photo with a name suffix (default `-svelpix`, now the default destination) or in a chosen folder. Earlier suffixed copies are not optimized again.

- In-place replacement hardening after an independent review: one replacement or journal command at a time (lock file), a new backup folder per operation, prune keeps backups of photos changed or deleted since, the settings folder is never a source of an in-place run, link roots are not followed, restore verifies before overwriting and completes after an interruption.

- Ultra HDR files with ISO 21496-1 gain-map metadata (the default output of Google's libultrahdr, without XMP) are optimized; an MPF index placed after the image tables is moved, unchanged, into the leading metadata. When XMP and ISO metadata are both present they must agree. Checked against libultrahdr v2.0.2.
- Per-user Windows installer (WiX, en-US and pt-PT, unsigned) built by `scripts/package-msi.ps1`; install, upgrade, downgrade refusal and uninstall verified.
- Ultra HDR v1 (JPEG_R) photos are optimized: the primary image is recompressed, the gain map kept byte-for-byte, the MPF index updated and the HDR rendition scored against the same threshold. MCP `get_capabilities` now reports `hdr_gain_map: ultra_hdr_v1` and `motion_photo: motion_photo_v1` (previously `inspect_only` for both). Candidate results gain an optional `hdr_score`.
- Desktop keyboard shortcuts (Ctrl+O, Ctrl+Shift+O, Ctrl+Enter, Ctrl+,, Esc); optimized queue rows are reachable with Tab and open the preview with Enter or Space.
- `scripts/package-portable.ps1` builds the unsigned Windows x64 portable ZIP with a CycloneDX 1.5 SBOM and SHA-256 checksum; the draft release workflow uses it.
- Desktop app accepts files and folders as command-line arguments and queues them.
- `SVELPIX_CONFIG_DIR` overrides the settings folder.
- CLI `--help` is localized (en, pt-PT) and follows `--language`.
- Motion Photo 1.0 files (JPEG with a Container directory and an appended MP4/QuickTime video) are optimized; the video is kept byte-for-byte and re-verified, and the `motion_payload` check reports it. Other motion layouts are still skipped with `UNSUPPORTED_MOTION_PHOTO` (ADR 0015).
- Desktop preview honors matrix/TRC ICC profiles (wide-gamut photos are converted to sRGB for display).
- `svelpix journal prune --older-than-days <n> --yes` deletes old backups of finished in-place replacements, only when they still match the recorded original.
- Quality scoring uses a streamed SSIMULACRA2 that gives bit-identical scores with about a fifth of the memory and runs faster: scored photos peak at about 32 B/px instead of ~170, so photos up to roughly 200 MP fit the default memory budget; the per-file reservation drops from 208 to 40 B/px (ADR 0013).
- In-place replacement in the CLI (`optimize --replace --yes`, `--no-backup`) with verified backups, a SQLite journal, crash recovery and `svelpix journal list|recover|restore`; results gain `replaced_original` and `backup_path` (ADR 0012).
- Quality scoring honors matrix/TRC ICC profiles (wide-gamut photos are scored in linear sRGB); unusable profiles skip lossy profiles with the new reason code `UNSUPPORTED_COLOR_PROFILE` (ADR 0011).
- Local history in SQLite (`history.sqlite3` next to the settings): one entry per processed file with fingerprints, results and validation, recorded by the app, CLI and MCP jobs; retention, privacy mode and `svelpix history stats|list|clear`. `--no-history` skips it for one run. The desktop Settings screen has a History section with the same options, totals, the newest entries and a two-step clear.
- Sources identical to an earlier output are skipped with the new reason code `ALREADY_OPTIMIZED`.
- `source_hash` and `output_hash` (BLAKE3) in result JSON.
- Working-memory budget per batch (default 8 GiB, `--memory-budget-mib`): each file reserves an estimate from its dimensions before decoding; files above the whole budget are skipped with `RESOURCE_LIMIT`.
- Benchmark runner `scripts/bench.ps1` and deterministic synthetic corpus generator `scripts/bench-corpus.py`.
- Desktop: before/after preview of an optimized file (click its row), upright from EXIF orientation, on a neutral surround.
- Source JPEG quality estimate from the luma quantization table (`estimated_quality` in inspection JSON, shown by `svelpix inspect`); the lossy search starts near it.

- Cargo workspace (`svelpix-container`, `svelpix-codecs`, `svelpix-core`,
  `svelpix-runtime`, `svelpix-i18n`, `svelpix-cli`, `svelpix-mcp`, `svelpix-desktop`)
  with a pinned toolchain (Rust 1.100.1).
- Central identity manifest (`branding.toml`) with a typed identity API, a
  provisional-name flag and a branding consistency check
  (`scripts/check-branding.ps1`).
- Bounds-checked JPEG marker inventory. It detects HDR gain maps (Ultra HDR,
  MPF, ISO 21496-1, Adobe, Apple), Motion Photos, trailing data and unsupported
  JPEG variants.
- Adaptive JPEG recompression: libjpeg-turbo decode, jpeg-encoder candidates,
  SSIMULACRA2 validation of each serialized candidate, quality search per
  profile and minimum-savings rules.
- Lossless JPEG transcoding (libjpeg-turbo transform: optimized Huffman and
  progressive) for the Lossless profile and as a candidate in every profile.
  It is accepted only when the decoded pixels are bit-identical.
- Regional fidelity check: lossy candidates must also pass on the smoothest
  and most detailed regions of the image.
- Byte-exact preservation of leading metadata segments (EXIF, ICC, XMP and
  others), with a strict skip when the layout cannot be preserved.
- Safe output writer: separate output folder, temporary file plus verification,
  no-clobber commit, collision renaming, containment checks, and a check that
  the source did not change during processing.
- Batch runtime: discovery without following links, bounded worker pool,
  pause, resume and cancel, structured per-file results.
- `svelpix` CLI: `inspect` and `optimize` (human text, JSON, JSON Lines),
  `--dry-run` and stable exit codes.
- Local MCP server over stdio (`svelpix mcp serve --stdio`): `get_capabilities`,
  `inspect_image`, `plan_optimization` (dry run), `optimize_images`,
  `get_job_status`, `get_job_results` (paged) and `cancel_job`. Read and write
  grants are denied by default, output stays non-destructive, and retries
  are protected by idempotency keys.
- GPUI desktop app: drag and drop, add files or folder, output-folder
  onboarding, profiles, auto-optimize, virtualized queue, pause, cancel and
  clear, live language and theme settings.
- Localization with Fluent: English and Português (Portugal), System language
  negotiation, locale-aware byte and percent formatting.
- Pseudo-locale `en-XA` for finding hard-coded or truncated strings.
- Settings persistence with schema versioning and recovery from damaged
  files (a damaged file is kept as `settings.invalid.toml`).
- Repository bootstrap: Apache-2.0 license, notices, community files, issue
  forms, CI, security and draft release workflows, documentation and ADRs.

### Fixed

- Desktop: the queue search and exclusion placeholders follow a language change (they kept the language the app started with).
- Desktop notices (such as "All settings were reset") no longer stay forever above the page: they show as a floating toast in the bottom-right corner, hide after 6 seconds and have a close button.
- Desktop comparison slider: the divider follows the image (it stays on the same image column through zoom and pan and never leaves the photo), zoomed images no longer jitter while the divider or a pan moves (clipping uses a content mask instead of a texel-rounded crop), and a mouse drag no longer draws a focus border. Maximize-while-comparing now posts the window change like GPUI does, so the window fills the screen and restores correctly.
- vivo camera photos whose MPF primary size is short by APP6 plus 448–528 bytes are recognized (the gap varies per shot; only 480–501 was accepted, which skipped most of these photos as `UNSUPPORTED_HDR_VARIANT`).
- Desktop queue rows now span the full width, so cells line up with the column headers.
