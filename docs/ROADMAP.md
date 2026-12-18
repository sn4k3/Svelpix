# Roadmap

Gates follow the private master specification (v1.7, section 18; not in the repository). A box is
ticked only with evidence: a command that was run and its result, or a
recorded manual check. Last updated: 2026-12-13.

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
| GitHub YAML (8 files) | parses (PyYAML); **not** checked with actionlint, and workflows have **not run on GitHub** (no remote) |
| Markdown relative links | all resolve (script check) |
| Desktop app manual launch | window opened, followed the system dark theme, rendered pt-PT automatically, onboarding shown |
| Desktop GUI batch | folder argument + `SVELPIX_CONFIG_DIR`: 2 JPEGs optimized into mirrored output, originals' SHA-256 unchanged, queue alignment bug found and fixed |
| CLI manual run | `inspect` and `optimize` (en and pt-PT output), collision rename verified in a temp folder |

### Gate A open items

- GUI drag and drop and file dialogs: manual pass done by the owner on
  2026-12-14, no problems reported (`docs/TESTING.md`). Live theme/language
  switching and the keyboard shortcuts still have no recorded manual pass.
- CI workflows have never run (owner decision 2026-12-14: leave the work
  uncommitted for now). NASM installation on GitHub runners and the
  native Linux and macOS jobs are untested on hosted runners.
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
      with blinded visual comparisons (needs a corpus; see launch blockers).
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

Accepted by the owner for 0.1.0 (2026-12-17). The open items below are not
release blockers; they continue after 0.1.0, and claims stay limited to the
tested files.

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
      the extracted copy). Used by the release workflow, which has not run.
- [x] Per-user WiX MSI (en-US, pt-PT): built with WiX 7.0.1, ICE validation
      clean (only the expected per-user ICE91 warnings); silent install,
      upgrade 0.1.0 → 0.1.1, refused downgrade and uninstall verified on the
      development machine, 2026-12-14 ([RELEASING](RELEASING.md)).
- [ ] Installer not yet: a check of the interactive (non-silent) UI.
      Shipped unsigned by owner decision (2026-12-17).

## Specification v1.7 additions (2026-12-16)

Built and covered by automated tests; none was checked by hand in the GUI
unless stated.

- [x] CLI `export` (web/email/original-size/custom presets, JPEG only,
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
- [ ] Not yet: AVIF/JPEG XL/WebP export (refused with a reason), a fuzzing
      campaign with recorded results, benchmark numbers from the new runner.

## Gates D and E

Shell integration, more input formats (PNG, AVIF, JPEG XL, WebP, HEIC), other
platforms, and hardening. See the specification.

## Launch blockers (owner-side, not engineering)

These need the owner. Nothing here has been done or claimed:

1. **Name**: done (2026-12-17). Svelpix is adopted and the owner accepted the
   clearance (`public_name_cleared = true`).
2. **Publisher / copyright holder**: done (2026-12-17). PTRTECH, in NOTICE,
   `branding.toml`, the installer, the Windows file properties and About.
3. **Security reporting route**: done (2026-12-17). GitHub private
   vulnerability reporting, with an email fallback, in SECURITY.md.
4. **Code of Conduct enforcement contact**: done (2026-12-17), by email.
5. **Support channel**: done (2026-12-18). GitHub Discussions
   (<https://github.com/sn4k3/Svelpix/discussions>), linked from SUPPORT.md and
   the issue chooser.
6. **Remote repository, branch protection, required checks, release
   environment**: the repository `sn4k3/Svelpix` holds the code and is
   public since 2026-12-18, when 0.1.0 was published. The protected `release` environment
   (required reviewer, `v*` tags, `WINGET_TOKEN`) exists (2026-12-17). Branch
   protection and required checks: not yet.
7. **Code signing**: releases ship unsigned (owner decision, 2026-12-17);
   artifacts are labeled `unsigned`.
8. **Real HDR and Motion Photo device samples** with redistribution rights.
