# Architecture

Svelpix is a Cargo workspace with one engine and three thin interfaces. Why it is
split this way is recorded in [ADR 0001](adr/0001-workspace-architecture.md).

```mermaid
flowchart TD
  desktop[svelpix-desktop GPUI] --> runtime
  cli[svelpix-cli] --> runtime
  cli --> mcp
  mcp[svelpix-mcp stdio] --> runtime
  runtime[svelpix-runtime] --> core
  desktop --> i18n[svelpix-i18n]
  cli --> i18n
  desktop --> update[svelpix-update]
  desktop --> shell[svelpix-shell]
  cli --> update
  update --> core
  core[svelpix-core] --> container[svelpix-container]
  core --> codecs[svelpix-codecs]
  codecs --> syscodec[svelpix-syscodec]
```

## Crates

| Crate | Responsibility |
| --- | --- |
| `svelpix-container` | Bounds-checked JPEG marker inventory (segments, frame, scans, entropy data, trailing bytes). Detects HDR, motion and unknown auxiliary data. Verifies the Motion Photo 1.0 layout. Splices new codestreams after the original metadata prefix (keeping a verified motion video after EOI) and verifies the splice. No codecs, no I/O. |
| `svelpix-codecs` | Format-specific parsing, decoding and encoding (including the guard every SVG passes before its renderer), SSIMULACRA2 references and synthetic test images. |
| `svelpix-syscodec` | Safe in-memory access to the system HEIC codecs: WIC on Windows, ImageIO on macOS, libheif loaded at run time on Linux. |
| `svelpix-core` | Identity from `branding.toml`, `Profile` and `OptimizationPolicy`, `inspect` (format sniffing, capability decision with a `ReasonCode`) `optimize` (adaptive search) and `details` (the full report of the Inspect window; display only, not a contract). Pure functions over byte slices. |
| `svelpix-runtime` | `discover` (no link following, depth limit, output-folder exclusion), `run_batch` (bounded workers, events, pause/cancel, shared working-memory budget reserved per file before decoding), `write_output` (the only writer), settings storage, local history (SQLite, `history`; fingerprints and results, used to skip earlier outputs). |
| `svelpix-i18n` | Fluent catalogs, `Localizer`, language negotiation, byte/percent formatting. |
| `svelpix-shell` | Windows Explorer menu ([0019](adr/0019-explorer-context-menu.md)): a DLL that shows the menu the desktop app saved and starts the app with the selection. No image code. |
| `svelpix-update` | Update check against GitHub releases (ureq + rustls with the OS certificate verifier), asset selection per installation kind and architecture, streamed download with a mandatory SHA-256 check, and installation (MSI, portable ZIP with rollback, AppImage, deb/rpm/pacman via `pkexec`, macOS bundle swap). The only crate that uses the network. |
| `svelpix-cli` | `svelpix` binary: `inspect`, `optimize`, `history`, `journal`, `update`, `mcp serve`. |
| `svelpix-mcp` | rmcp stdio server: deny-by-default read, write and replace grants, inspection and dry-run planning, and optimization jobs (status, paged results, cancel). |
| `svelpix-desktop` | GPUI app: window, queue model, before/after preview, statistics, history, settings and About. The batch runs on a dedicated thread, and the UI drains events every 120 ms. |

## Format dispatch

The shared engine sniffs the source and checks format switches and resource
limits. It dispatches to the same-format optimizer, validates the candidate,
and applies the common minimum savings rule. The runtime verifies and writes
accepted outputs through `write_output`. See [Compatibility](COMPATIBILITY.md#format-capabilities)
for the available paths.

## JPEG optimization pipeline

1. Read the file and sniff the format from its signature.
2. Inspect the container: parse markers, classify segments, and look for HDR or
   motion signals, trailing data and unsupported variants. Unsafe or
   unsupported files stop here with a reason code.
3. Decode with libjpeg-turbo and check that the decoded size matches the frame
   header. Build the SSIMULACRA2 reference from the decoded original.
4. Lossless candidates: libjpeg-turbo's transform rebuilds the entropy coding
   (optimized Huffman, then progressive) with all markers dropped. Each one is
   spliced and decoded, and is accepted only if its pixels are bit-identical
   to the decoded original. The Lossless profile stops here.
5. Lossy search. Encode candidates with the source's chroma subsampling, at
   qualities from 40 to 98. The first one depends on the profile and is no more
   than 5 above the source quality estimated from its luma quantization table
   (best fit to IJG-scaled Annex K tables, `svelpix_container::quant`). The
   scores seen so far then pick each next quality (`svelpix_core::search`)
   until a passing quality sits next to a failing one. The estimates only order
   the search; they never accept a candidate. If a candidate fails and is
   already no smaller than the lossless result, the search stops: only higher
   qualities could pass, and they are larger. Otherwise a progressive variant
   is tried at the chosen quality. The number of candidates is capped per
   profile. Conversions, resized exports and scored WebP, AVIF, JPEG XL and
   HEIC use the same search but try the highest quality first, except that
   conversions to AVIF and JPEG XL and their scored optimization start at the
   usual answer for the target score (at 95 and above, still the highest
   quality). Scored AVIF and JPEG XL also stop with `INSUFFICIENT_SAVINGS` once
   a failed candidate already misses the minimum savings.
   Every candidate is spliced after the original metadata prefix, parsed
   again, decoded again and scored at full resolution. If the global score
   passes, the candidate is also scored on up to six fixed 256×256 regions
   (the three smoothest and three most detailed tiles of the source, chosen
   once per file). The worst region must score at least the threshold minus
   10 (`svelpix_core::regions`). Images smaller than 512×512 skip this check.
6. Keep the smallest accepted candidate (lossless or lossy), and apply the
   minimum savings rule (≥ 1% and, when set, a minimum in bytes; by default any size; always strictly smaller).
7. Write through `write_output` (see [FILE_SAFETY.md](FILE_SAFETY.md)), after a
   pre-commit check that the source has not changed.

Scores compare the candidate with the **decoded original**, not with a
pristine image. Re-encoding cannot recover detail the original JPEG already
lost.

## Concurrency

`run_batch` uses one discovery thread and N worker threads (`std::thread::scope`)
connected by a bounded channel (256 entries), which gives backpressure on huge
folders. Pause is checked before each file starts. Cancel is checked between files
and between candidates, and once more just before an output is committed. The desktop queue is a `uniform_list` (virtualized), keyed by
`(batch, job_id)`.

The primary desktop window runs one folder watcher per enabled folder, each on
a worker thread with its own queue, separate from Optimize and Convert.
`watch::FolderScope` decides which images belong to which folder, and a change
restarts only the watchers whose scope changed. Batches of one folder take
turns when the app is free. Each snapshots that folder's settings, and on
Windows takes the Explorer job lock before processing. The watcher and CLI share history filtering and batch execution
in `svelpix-runtime::watch`. Watched copies use the same verified writer.

The tray icon uses `tray-icon` on Windows and macOS and `ksni` on Linux, which
talks to the desktop over D-Bus and needs no system package. The window is
hidden only while the system confirms that the icon is there. Windows and macOS
hide the native window. Linux has no way to do that through GPUI, so the window
closes while the view stays alive, and a new window opens with the same view.

The desktop format comparison holds one source snapshot and calls
`svelpix-runtime::compare_formats` for several targets at once, up to the
workers of a batch and one shared memory budget. It shares the settings and
export path of a Convert batch. The view caches up to 128 MiB of
encoded copies and decodes only the preview being shown. Manual and watched
batches wait until the comparison is closed and its jobs have stopped.

## Identity

`branding.toml` is compiled into `svelpix-core` with `include_str!` and
validated when first used. Window titles, CLI version and help text, MCP
server info and the `$app` localization variable come from it. See
[BRANDING.md](BRANDING.md).
