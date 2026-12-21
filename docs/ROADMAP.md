# Roadmap

Gates follow the private master specification (v1.7, section 18; not in the repository). A box is
ticked only with evidence: a command that was run and its result, or a
recorded manual check. Version 0.1.0 shipped on 2026-12-18 and includes
Gates A to C. Version 1.0.0 (prepared 2026-12-21, not yet published) adds
multi-format optimization, HEIC through the system codecs and format
conversion. Last updated: 2026-12-21.

## 1.0.0 release evidence (local, Windows 11 x64, Rust 1.100.1, 2026-12-21)

| Command | Result |
| --- | --- |
| `cargo test --workspace` | pass (1 live GitHub test ignored by default) |
| `cargo clippy --workspace --all-targets -- -D warnings` | pass |
| `cargo fmt --all -- --check` | pass |
| `cargo deny check` | advisories ok, bans ok, licenses ok, sources ok |
| `./scripts/check-branding.ps1 -RequirePublicRelease` | ok |
| GitHub workflows on `db3d8c7` | CI (Windows x64, Linux x64/ARM64, macOS ARM64), Security and CodeQL pass; the informational macOS step that requires HEIC through ImageIO passes on the hosted macOS 15 runner |

Not yet for 1.0.0: a hand check of Convert, the multi-format queue and
previews in the running app; a release workflow run for 1.0.0; real
iPhone, Pixel and Samsung HEIC files.

## Gate A: Foundation and working JPEG vertical slice (internal alpha)

Status: **implemented, with the open items listed below.**

- [x] Repository and build environment inspected; GPUI, codec and license
      closure verified; ADRs 0001–0007 recorded.
- [x] Branding manifest, typed identity API, naming status, docs/BRANDING.md,
      rename consistency test (synthetic second name) and CI check.
- [x] Workspace, official Apache-2.0 LICENSE, all Gate A community and
      repository files, an English README (the pt-PT README was dropped by owner decision on 2026-12-16), initial CI. Test fixtures
      are generated in code.
- [x] Source inventory, bounds-checked JPEG marker parsing, detection of
      HDR, motion and auxiliary structures, `svelpix inspect`.
- [x] Baseline JPEG decode/encode, separate-output writer, strict skip policy.
- [x] GPUI shell: native drop, add files/folder, queue, optimize, real results
      from the same engine as the CLI.
- [x] Built and tested on the primary platform (Windows 11 x64).
- [x] Fluent localization service, `en` and `pt-PT` catalogs (now 12 locales), System
      language detection, System/Light/Dark theme model, persistent live
      settings.
- [x] Machine-readable result and error contracts (`schema_version` 1.0,
      stable reason codes); headless MCP stdio feasibility with the official
      SDK, read-only tools only.

### Evidence (local, Windows 11 x64, Rust 1.100.1, 2026-12-13)

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | pass |
| `cargo clippy --workspace --all-targets -- -D warnings` | pass |
| `cargo test --workspace` | pass (2026-12-17): 242 tests (cli 2 + 8 integration, codecs 22, container 35, core 53, desktop 23, i18n 14 over 12 locales, mcp 12, runtime 45 + 9 integration, update 14 + 5 integration; 1 live GitHub test ignored by default), including the in-place fault-injection matrix, metric bit-identity, ICC-scoring, localized-help, the Gate B lossless, regional-check, MCP job, pseudo-locale, quantization-estimate, history, memory-budget, preview, key-binding, Ultra HDR, ISO 21496-1, HDR Motion Photo, MicroVideo, export/validate, resize-rule, adaptive custom profile and queue-view, update-selection, checksum and install-script tests |
| `cargo deny check` | advisories ok, bans ok, licenses ok, sources ok |
| `./scripts/check-branding.ps1` | ok, also with `-RequirePublicRelease` (2026-12-17) |
| GitHub workflows | CI (Windows, Linux x64/ARM64, macOS), Security, CodeQL, the release build and WinGet pass on GitHub (2026-12-18) |
| Markdown relative links | all resolve (script check) |
| Desktop app manual launch | window opened, followed the system dark theme, rendered pt-PT automatically, onboarding shown |
| Desktop GUI batch | folder argument + `SVELPIX_CONFIG_DIR`: 2 JPEGs optimized into mirrored output, originals' SHA-256 unchanged, queue alignment bug found and fixed |
| CLI manual run | `inspect` and `optimize` (en and pt-PT output), collision rename verified in a temp folder |

### Gate A open items

- GUI drag and drop and file dialogs: manual pass done by the owner on
  2026-12-14, no problems reported (`docs/TESTING.md`). Live theme/language
  switching and the keyboard shortcuts still have no recorded manual pass.
- CLI `--help` is localized (descriptions and headings); clap's parse errors
  and syntax tokens such as `[default: …]` are still English.

## Gate B: Adaptive JPEG and safe batch workflow (internal beta)

- [x] Lossless coefficient optimization (libjpeg-turbo transform with
      optimized Huffman and progressive) as the Lossless profile and as a
      candidate in every profile. Pixel-exact invariant
      ([ADR 0008](adr/0008-lossless-transcode.md)); tests and measurements in
      TESTING.md and BENCHMARKS.md.
- [x] Source quantization estimate (IJG best fit of the luma DQT) shown by
      `inspect` and used to start the lossy ladder; selections unchanged on
      the measured files (BENCHMARKS.md).
- [x] Jpegli evaluated against `jpeg-encoder` at matched SSIMULACRA2 on the
      synthetic corpus: no consistent gain (−20 % to +119 %), 16 s per 12 MP
      encode, and the `jpegli` 0.1.0 binding has Windows link, CRT and
      panic-unwinding problems. Not adopted ([ADR 0014](adr/0014-jpegli-evaluation.md)).
- [ ] Re-evaluate Jpegli (as an extra candidate family) on a real-photo
      corpus, with a binding that fits the static CRT and returns errors.
- [x] Regional check: worst of up to 6 representative tiles (smoothest and
      most detailed) within 10 points of the profile threshold.
- [ ] Profile and regional-margin calibration on a provenance-tracked corpus
      with blinded visual comparisons (needs a corpus; see owner-side items).
- [x] Color: ICC-aware scoring for matrix/TRC profiles (sRGB, Display P3,
      Adobe RGB, ProPhoto, Rec. 2020, gray), `UNSUPPORTED_COLOR_PROFILE` for
      the rest ([ADR 0011](adr/0011-icc-aware-scoring.md)). Not yet: LUT-based
      RGB profiles, wide-gamut threshold calibration. The desktop preview is
      ICC-converted (matrix/TRC; unit-tested, not yet checked visually).
- [x] Before/after SDR preview in the desktop app: click an optimized row;
      original and written copy are decoded off the UI thread at full resolution,
      oriented using EXIF and shown on a neutral surround with synchronized
      zoom, pan and 1:1 display. Matrix/TRC ICC profiles are converted to sRGB.
- [x] Keyboard access in the desktop app: shortcuts (Ctrl+O, Ctrl+Shift+O,
      Ctrl+Enter, Ctrl+,, Esc), optimized rows reachable with Tab and opened with
      Enter/Space, with an accessible role and label. Startup verified and binding parsing unit-tested;
      the keys themselves are not yet exercised in a manual or screen-reader pass.
- [x] In-place replacement with backups, journal, crash recovery and
      fault-injection tests (SAFE-01, SAFE-02), explicit opt-in in the CLI and the desktop app
      ([ADR 0012](adr/0012-in-place-replacement.md)). Independent review
      (Codex, static) done 2026-12-14; its seven confirmed findings fixed with
      regression tests. Not yet: FAT/exFAT and network-drive tests, real power-loss tests,
      automatic backup retention (manual `journal prune` exists).
- [x] Local history (SQLite), deduplication of earlier outputs
      (`ALREADY_OPTIMIZED`), statistics and `svelpix history` reporting, with
      retention, privacy mode and purge
      ([ADR 0010](adr/0010-local-history.md)).
- [x] Reproducible benchmark runner (`scripts/bench.ps1`) and deterministic
      synthetic corpus generator (`scripts/bench-corpus.py`); results in
      BENCHMARKS.md.
- [x] Per-file working-memory reservation from header dimensions with a
      shared batch budget.
- [x] Lower metric memory: streamed, bit-identical SSIMULACRA2 (31–33 B/px
      measured at 12–100 MP, down from ~170; scored photos up to roughly
      200 MP fit the default budget) ([ADR 0013](adr/0013-streamed-metric.md)).
      Not yet: a measured 200 MP photograph.
- [x] History in the desktop app: on/off, privacy mode, retention, totals,
      the 12 newest entries and a two-step clear. Not yet: search, paging or
      local-time display (times are shown in UTC).
- [x] MCP optimization tools with write grants, jobs, paged results,
      cancellation, idempotency keys and the shared writer
      ([ADR 0009](adr/0009-mcp-jobs.md)). Progress notifications are sent
      when a call carries a progress token (2026-12-16; not yet exercised by
      a test or a real client). Not yet: MCP Inspector / real-client
      verification, cross-process reservations.
- [x] MCP `validate_image` and `export_images` (typed schemas, read/write
      grants, `confirm_transform`), with unit tests and the stdio test
      listing 9 tools (2026-12-16).
- [x] Pseudo-locale `en-XA` with a catalog-wide test; translation checks run
      in CI through `cargo test` (key parity, variables, `$app`).
- [x] CJK layout check (Windows 11, 1116×799, 2026-12-14): main window in
      `ja` and `zh-Hans` (light), `ja` dark theme, `ja` Settings screen, and a
      `zh-Hans` queue with long Chinese, Latin and Japanese file names. Glyphs
      render, nothing overflows, long names end with an ellipsis.
- [ ] CJK not yet: a native-speaker review of the catalogs, the preview and
      results screens, other window sizes and display scaling.

## Gate C: HDR, Motion Photos, native integrations (public v1)

Shipped in 0.1.0. The open items below continue after it, and claims stay
limited to the tested files.

- [x] Ultra HDR v1 gain-map preservation: primary re-encoded, gain map
      byte-exact (BLAKE3 in the report), MPF retargeted and re-parsed, HDR
      rendition scored at full boost with a PQ proxy, independent Python/Pillow
      check of the output ([ADR 0016](adr/0016-ultra-hdr-gain-maps.md)).
      ISO 21496-1 metadata read and an MPF index after the tables moved;
      libultrahdr v2.0.2 output optimized and re-read/decoded by
      `ultrahdr_app` (2026-12-14). No real device samples yet.
- [ ] Gain maps not yet: real device samples, HDR proxy calibration
      (including alternate-colour-space maps), Apple's auxiliary gain-map
      image (undocumented; still skipped). RGB maps with per-channel ISO
      parameters are supported.
- [x] Motion Photo 1.0 preservation with byte-exact, re-verified video
      (strict layout; other variants skipped)
      ([ADR 0015](adr/0015-motion-photos.md)).
- [x] Ultra HDR motion photos (directory Primary, GainMap, MotionPhoto; gain
      map and video kept byte-exact and both re-parsed) and strict MicroVideo
      v1, on synthetic fixtures only (container and core tests, 2026-12-16).
      Not yet: real device samples, Samsung and other vendor trailers.
- [x] Real device samples, first set: 26 vivo X200 Ultra photos (25 Ultra
      HDR, 22 of them with C2PA, 1 panorama), 2026-12-14
      ([COMPATIBILITY](COMPATIBILITY.md#tested-devices)).
- [ ] Real device samples not yet: vivo Motion Photos, Pixel, Samsung and
      iPhone files, other vivo firmware. Claims stay limited to the tested files.
- [x] Portable build and SBOM: `scripts/package-portable.ps1` stages the
      unsigned ZIP with a CycloneDX 1.5 SBOM (501 components) and SHA-256;
      verified locally 2026-12-13 (12.9 MiB ZIP, `svelpix --version` runs from
      the extracted copy). The release workflow built the 0.1.0 packages with it.
- [x] Per-user WiX MSI (en-US, pt-PT): built with WiX 7.0.1, ICE validation
      clean (only the expected per-user ICE91 warnings); silent install,
      upgrade 0.1.0 → 0.1.1, refused downgrade and uninstall verified on the
      development machine, 2026-12-14 ([RELEASING](RELEASING.md)).
- [ ] Installer not yet: a check of the interactive (non-silent) UI.
      Shipped unsigned by owner decision (2026-12-17).

## Specification v1.7 additions (2026-12-16)

Built and covered by automated tests; none was checked by hand in the GUI
unless stated.

- [x] CLI `export` (web/email/original-size/custom presets, source format,
      HDR/motion refused), `validate` (exit code 3), `benchmark`
      (`benchmark.json` + `.csv`), `watch` (settle time, temporary names,
      history dedup), `--exclude`, `--min-savings-*`, `--resource-mode`,
      `--csv`, `--verbose`/`SVELPIX_LOG` (CLI integration test for export,
      validate and benchmark; runtime unit tests for watch, CSV and
      exclusions).
- [x] Desktop: queue search, filter, sort, multi-selection with retry,
      remove and show in folder; interface size 75–200% (Ctrl+= / - / 0);
      high contrast and reduced motion (System/On/Off); resource mode, worker
      limit, minimum savings and exclusions; persistent queue; settings
      import/export and resets; MCP configuration page. Builds and unit tests
      pass; **not yet looked at in the running app**.
- [x] Locales `nl`, `ko`, `zh-Hant` (12 in total), machine-checked for key
      and variable parity; not reviewed by native speakers.
- [x] Engineering: `tracing` diagnostics, Butteraugli as an informational
      secondary metric, cargo-fuzz targets (`fuzz/`, type-checked on stable,
      not yet run under libFuzzer), Criterion benches (`cargo bench -p
      svelpix-core`, smoke-run in `--test` mode).
- [x] AVIF, JPEG XL and WebP export, through format conversion (see
      [Format conversion](#format-conversion) below).
- [ ] Not yet: a fuzzing campaign with recorded results, benchmark numbers
      from the new runner.

## Gates D and E

### Multi-format support, phase 1

Implemented with automated regression tests for format selection, settings
compatibility, PNG and GIF preservation, and CLI and MCP integration. The
desktop queue and comparison use a still preview for PNG and the first GIF
frame. This phase has yet to be checked by hand in the GUI.

### Phase 2 — static WebP and single-image TIFF

Implemented with automated fixtures for exact VP8L, scored VP8, TIFF strips
and tiles, metadata relocation and refusal cases. Desktop previews have not
been checked by hand. Animated WebP, multi-page TIFF, BigTIFF and RAW remain
outside this phase.

### Phase 3a — static AVIF

Supported SDR AVIF still images use av1oxide decode and rav1e encode at speed 8
with one codec thread per job for both decode and encode. The resource mode
limits concurrent jobs. The search uses the profile’s candidate budget and
stops if the highest-quality candidate fails the score. Alpha, sequences, derived images and HDR are skipped.

Verification uses generated fixtures. No GUI checks by hand or real camera
samples were used for this phase.

### Phase 3d — static JPEG XL

Supported still images use jxl-oxide decoding and bundled libjxl encoding.
An exclusive, cancellable guard serializes JPEG XL codec calls. The encoder
uses a machine-sized pool inside that guard, including in Quiet mode.
Automated tests use encoder-generated fixtures. The GUI has yet to be checked
by hand and real camera samples have yet to be tested.

### Phase 4b — Windows HEIC

The Windows backend uses WIC and relies on Microsoft's Store extensions for
HEIF and HEVC. It supports scored copies of compatible still images and grids.
Automated coverage uses WIC-generated fixtures. The GUI has not been checked by
hand, and no real iPhone camera samples were used.

### Phase 4c — HEIC on macOS and Linux

The same safe HEIF layer runs on macOS through ImageIO and on Linux through
the installed libheif, loaded at run time with its libde265 and x265 plugins.
No HEVC codec ships with the application. The Linux backend is covered by the
HEIF tests in a Debian container with libheif. The macOS backend passes the
HEIC tests on GitHub's hosted macOS 15 Apple Silicon runner (informational CI
step, 2026-12-21); it has not run on a physical Mac or on real iPhone files.

Future work includes shell integration and hardening.

### Format conversion

Built for 1.0.0 ([ADR 0018](adr/0018-format-conversion.md)): a Convert tool
in the app, `--format` and `--lossless` in the CLI, and `convert` and
`lossless` in MCP `export_images`. Targets are JPEG, PNG, GIF, WebP, AVIF,
JPEG XL, HEIC (when the system codecs pass the availability probe) and
**Auto (smallest)**. Every copy goes through the verified no-clobber writer;
same-format and unsupported-transparency sources skip with
`CONVERSION_SAME_FORMAT` and `CONVERSION_ALPHA_UNSUPPORTED`. Covered by core,
CLI and MCP tests on generated fixtures.

- [ ] Not yet: a hand check of the Convert screen, its previews and queue
      import in the running app, and conversions of real camera files.

### Phase 5 — multi-format interface

The file picker and folder discovery share their extension list. Format settings
expose PNG level, AVIF speed and JPEG XL effort without changing the defaults.
The guides and help distinguish shared controls from JPEG-only operations.

## Owner-side items

Open:

1. **Branch protection and required checks** on `main`.
2. **Real HDR and Motion Photo device samples** with redistribution rights,
   and a provenance-tracked corpus of real photographs.

Settled for 0.1.0: name and clearance, publisher (PTRTECH), security and Code
of Conduct contacts, support channel (GitHub Discussions), public repository
with a protected `release` environment, and unsigned releases (see
[RELEASING](RELEASING.md)).
