# Roadmap

Gates follow the private master specification (v1.7, section 18; not in the
repository). An item is done only with evidence: a command that was run and
its result, or a recorded manual check. Version 0.1.0 shipped on 2026-12-18
with Gates A to C. Version 1.0.0 (prepared 2026-12-21, not yet published)
adds multi-format optimization, HEIC through the system codecs and format
conversion. Earlier evidence tables are in the Git history of this file.
Last updated: 2026-12-21.

## 1.0.0 release evidence (local, Windows 11 x64, Rust 1.100.1, 2026-12-21)

| Command | Result |
| --- | --- |
| `cargo test --workspace` | pass (1 live GitHub test ignored by default) |
| `cargo clippy --workspace --all-targets -- -D warnings` | pass |
| `cargo fmt --all -- --check` | pass |
| `cargo deny check` | advisories ok, bans ok, licenses ok, sources ok |
| `./scripts/check-branding.ps1 -RequirePublicRelease` | ok |
| GitHub workflows on `db3d8c7` | CI (Windows x64, Linux x64/ARM64, macOS ARM64), Security and CodeQL pass; the informational macOS step that requires HEIC through ImageIO passes on the hosted macOS 15 runner |

## Shipped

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

## Open items

### Checks by hand in the running app

- Convert: the screen, its previews and queue import.
- The multi-format queue and comparison (PNG, GIF first frame, WebP, TIFF,
  AVIF, JPEG XL, HEIC previews).
- The v1.7 desktop additions: search, filter, sort, multi-selection,
  interface size, high contrast, reduced motion, resource settings,
  persistent queue, settings import/export, MCP page.
- Live theme and language switching, and the keyboard shortcuts (no manual
  or screen-reader pass yet).
- The ICC-converted preview (unit-tested only).
- CJK: other window sizes, display scaling, preview and results screens.
- The interactive (non-silent) MSI installer, and the install scripts against
  a published release.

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
- A measured 200 MP photograph.
- Re-evaluate Jpegli on a real-photo corpus, with a binding that fits the
  static CRT and returns errors.

### Platforms and robustness

- HEIC on a physical Mac (only the hosted macOS 15 runner so far).
- In-place replacement on FAT/exFAT and network drives, real power-loss
  tests, automatic backup retention (manual `journal prune` exists).
- MCP: MCP Inspector or real-client verification, progress notifications
  exercised by a test or client, cross-process reservations.
- A fuzzing campaign under libFuzzer with recorded results.
- Benchmark numbers from the new runner.

### Product

- History: search, paging and local-time display (times are in UTC).
- CLI: clap's parse errors and syntax tokens such as `[default: …]` are
  still English.
- Native-speaker review of the catalogs (especially `nl`, `ko`, `zh-Hant`
  and CJK).
- Shell integration.
- Animated WebP, multi-page TIFF, BigTIFF, AVIF with alpha or HDR, and RAW
  stay out of scope for now.

## Owner-side items

Open:

1. **Branch protection and required checks** on `main`.
2. **Real HDR and Motion Photo device samples** with redistribution rights,
   and a provenance-tracked corpus of real photographs.

Settled for 0.1.0: name and clearance, publisher (PTRTECH), security and Code
of Conduct contacts, support channel (GitHub Discussions), public repository
with a protected `release` environment, and unsigned releases (see
[RELEASING](RELEASING.md)).
