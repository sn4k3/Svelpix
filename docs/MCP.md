# Local MCP server

Svelpix includes a local [Model Context Protocol](https://modelcontextprotocol.io/)
server so AI agents can inspect and optimize photos on your machine without
the GUI. It runs the same engine, validation and output writer as the desktop
app and CLI. Design: [ADR 0006](adr/0006-mcp-rmcp-stdio.md) and
[ADR 0009](adr/0009-mcp-jobs.md).

What the agent's host sees: tool results (file paths inside your granted
folders, sizes, reason codes, scores, names of saved profiles) are visible to the MCP host and may be
handled under that host's own privacy policy. Image bytes and metadata values
are never returned.

## Starting it

```powershell
svelpix mcp serve --stdio --allow-read D:\Photos\Inbox --allow-write D:\Photos\Optimized
```

| Flag | Meaning |
| --- | --- |
| `--stdio` | Required; the only transport. No network port is opened. |
| `--allow-read DIR` | Folder the server may read (repeatable). |
| `--allow-read-all` | Accept any input path accessible to the process. Disabled by default. |
| `--allow-write DIR` | Folder for optimized copies (repeatable). Required for copies. |
| `--allow-replace` | Permit replacement of authorized inputs with verified backups. Disabled by default. |

Grants are fixed for the life of the process. To change them, restart the
server (most clients restart it when the configuration changes). Diagnostics
go to stderr; stdout carries only protocol messages. No GUI, GPU or internet
connection is needed.

## Client configuration

In the desktop app, open **Settings → Integrations → MCP** to choose read and
write folders and copy the configuration. Replace any remaining `<folder>`
placeholders. Copy the configuration into your client again after changing
the folders or permissions. The generator keeps those choices only while
the app is running.

**Allow reading any file** uses `--allow-read-all` in place of `--allow-read`.
**Allow replacing originals** adds `--allow-replace`. If you enable it and
leave the write folder blank, the generated configuration permits no copies.
Use both permissions together only for a client you trust.
On Windows, **Use the command name instead of the full path** writes
`svelpix.exe` as the command. It is available while the program's folder is
in your user PATH.

Common JSON format (use your real absolute paths):

```json
{
  "mcpServers": {
    "svelpix": {
      "command": "C:\\path\\to\\svelpix.exe",
      "args": ["mcp", "serve", "--stdio",
               "--allow-read", "D:\\Photos\\Inbox",
               "--allow-write", "D:\\Photos\\Optimized"]
    }
  }
}
```

Claude Code:

```powershell
claude mcp add svelpix -- C:\path\to\svelpix.exe mcp serve --stdio --allow-read D:\Photos\Inbox --allow-write D:\Photos\Optimized
```

These snippets follow each client's documented format but have **not been
tested** with a specific client yet (see [Verification](#verification)).

## Safety model

- Every input is canonicalized and requires a read grant or `--allow-read-all`.
  Every copy destination must lie inside a write grant. A folder that does
  not exist yet is checked through its deepest existing parent, and the
  remaining parts must be plain names (no `..`). Inside folders, links and
  junctions are never followed.
- Copy mode preserves originals and adds a ` (n)` suffix on collisions.
- Combining both new flags allows a client to request replacement of **any
  accessible, eligible input**. Prefer scoped read grants for replacement.
- Gain-map photos outside the verified Ultra HDR layout (hdrgm XMP and/or
  ISO 21496-1), motion photos outside the verified Motion Photo 1.0 layout
  (alone or after an Ultra HDR gain map) or the strict MicroVideo v1 layout,
  and other unsupported variants are skipped with a reason code, exactly as
  in the GUI and CLI.
- `export_images` is a separate, explicit transformation: it requires
  `confirm_transform: true`, writes only inside a write grant, never in
  place, and refuses motion photos, and HDR gain maps unless the request sets
  `discard_hdr`.
- Tool arguments cannot widen access. The server marks `optimize_images` as
  potentially destructive when replacement is enabled and checks every request.
- Limits: 64 input paths per request, 10,000 files per job (then the job stops
  with `stop_reason: RESOURCE_LIMIT`), 2 running jobs per server, 32 finished
  jobs kept, result pages of at most 200.
- Local history: when history is enabled in the settings, jobs skip sources
  that are byte-identical to an output recorded earlier (`ALREADY_OPTIMIZED`;
  JPEG, PNG and GIF copies are also recognized by their optimization comment)
  and record what they wrote, in the same database as the app and CLI
  ([ADR 0010](adr/0010-local-history.md)). Dry runs are not recorded. No tool
  reads or returns history, so one client cannot see another's entries
  through the server. History problems never fail a job.

## Tools

For a format-by-format summary, see [Compatibility](COMPATIBILITY.md#format-capabilities).

Names, fields and enum values are stable contracts (`schema_version` "1.0").
Unknown input fields are rejected.

| Tool | Kind | Purpose |
| --- | --- | --- |
| `get_capabilities` | read-only | Reports same-format support for JPEG, PNG, GIF, WebP, classic TIFF, supported static AVIF and supported static JPEG XL. PNG and WebP include animations. HEIF support is set by the runtime encode/decode probe of the system codec (WIC on Windows, ImageIO on macOS, libheif on Linux). BMP is inspectable and can be converted, with same-format optimization disabled. Each format entry includes `can_disable`, including JPEG. In the JPEG entry, `hdr_gain_map` is `ultra_hdr_v1` and `motion_photo` is `motion_photo_v1`. Also reports profiles, limits, engine and metric IDs, tool names and grant counts, and the names of saved custom profiles. |
| `inspect_image` | read-only | One file: format, dimensions, coding, HDR/motion detection, metadata presence flags, `optimizable` and reason. |
| `plan_optimization` | read-only | Dry run: real candidate search in memory, nothing written. Returns a job. |
| `optimize_images` | writes | Create copies or explicitly replace authorized inputs. Returns a job. |
| `validate_image` | read-only | Compare a candidate with its original under a profile; per-check results. |
| `export_images` | writes | Resized or converted copies into a write grant. Requires `confirm_transform`. Returns a job. |
| `get_job_status` | read-only | State and totals of a job. |
| `get_job_results` | read-only | Paged per-file results. |
| `cancel_job` | control | Request cancellation. |

### `inspect_image`

Input: `{ "path": "<absolute, or relative to the first read grant>" }`. It
returns `schema_version`, `format`, `file_bytes`, `width`, `height`,
`components`, `coding`, `estimated_quality` (best-fit IJG quality of the
luma quantization table; an estimate), `standard_quant_tables` (the table is
exactly IJG-scaled), `hdr_detected`, `motion_detected`, `optimizable`,
`reason`, `detail`, and `metadata` (presence flags for EXIF, XMP, ICC and
IPTC, plus the EXIF orientation value).

### `plan_optimization`

`plan_optimization`, `optimize_images`, `validate_image` and `export_images`
accept the optional `disabled_formats` array. Allowed values are `jpeg`, `png`,
`webp`, `avif`, `heif`, `jxl`, `tiff`, `gif`, `bmp`, `svg`, `ico`, `icns`, `tga`, `qoi` and
`pnm`. A disabled source
reports `FORMAT_DISABLED` before container validation or codec availability is checked. An omitted or
empty array leaves all formats enabled. PNG, GIF, TIFF and VP8L WebP produce
same-format lossless copies. VP8 WebP uses the selected profile's JPEG score
threshold and candidate budget. Supported AVIF also uses scored profiles and keeps its
transparency. ICO, ICNS and multi-page TIFF are optimized losslessly, SVG with exact
or, in scored profiles, slightly rounded numbers, and TGA, QOI and Netpbm are
conversion sources only. For `plan_optimization` and `optimize_images`, `png_level` (0–6),
`avif_speed` (0–10) and `jxl_effort` (1–10) are optional integers. Omit them to
use level 2, speed 8 and effort 9 for lossless or 7 for lossy JPEG XL.

The lossless profile skips VP8, AVIF, lossy JPEG XL and HEIC. Supported HEIC stills and grids use the scored profiles. `discard_hdr` can remove a supported Apple gain map and its linked HDR metadata. HEIC requires the system codecs (Microsoft's HEIF and HEVC Store extensions on Windows, ImageIO on macOS, libheif with its HEVC plugins on Linux) and reports `CODEC_UNAVAILABLE` when the system backend is unavailable. On Windows, a system codec that stops answering fails the file with `CODEC_NOT_RESPONDING`. Export and in-place replacement work for every
enabled format.

```json
{ "paths": ["Trip"], "recursive": true, "profile": "balanced", "disabled_formats": ["jpeg", "gif"], "wait_seconds": 30 }
```

`profile`: `lossless`, `maximum_quality`, `balanced` (default),
`high_compression`, `maximum_compression`, `web_sharing`, or the name of a
[saved profile](#saved-profiles). `strip_metadata` and `discard_hdr` work as in
[`optimize_images`](#optimize_images); give a plan the values of the run that
follows it. Results have status `would_optimize` or `skipped`, with
**measured** sizes and scores (the real candidates are built and validated;
nothing is estimated).

<a id="saved-profiles"></a>
#### Saved profiles

Wherever a request takes `profile` (`plan_optimization`, `optimize_images` and
`validate_image`), it also accepts the name of a custom profile the user saved
in the desktop app, written exactly, including case. A built-in ID wins over a
saved profile of the same name. `get_capabilities` lists the saved profiles
under `custom_profiles` (`id` is the name to pass). The settings are read on
each such request, so profiles saved while the server runs are seen. An unknown
name is an invalid-params error that lists the available names. A job run with
a saved profile reports `profile: "custom"`; `{profile}` in `name_pattern`
gives its name.

### `optimize_images`

```json
{
  "paths": ["Trip", "single.jpg"],
  "output_dir": "Trip-optimized",
  "profile": "balanced",
  "recursive": true,
  "wait_seconds": 30,
  "idempotency_key": "trip-2026-12-13"
}
```

Check `get_capabilities` for `allow_read_all` and `allow_replace`. With
`--allow-replace`, a request such as
`{"paths":["Trip/a.jpg"],"replace_originals":true}` replaces the source
after verification and backup. Omit `output_dir` for replacement. No
`--allow-write` grant is needed for this operation. Results indicate
`replaced_original`. Use `svelpix journal list` and `svelpix journal restore`
to locate and restore backups. After an interrupted replacement run
`svelpix journal recover` locally before requesting another replacement.
The default is to create copies.

- Relative `paths` resolve against the first read grant (or the working
  directory with unrestricted reads and no read roots). A relative
  `output_dir` resolves against the first write grant. Each input folder's
  name is kept under `output_dir` (`Trip-optimized/Trip/...`).
- `wait_seconds` (0–120, default 30): small requests return the finished job;
  larger ones return `state: "running"` to poll.
- `optimization_comment` (default `true`): add the "Optimized by" comment
  (application, version and profile) to JPEG, PNG and GIF89a copies, so they
  can be recognized as already optimized. Set `false` to leave it out.
- `max_bytes` (optional): largest copy to write. A copy that is still larger
  is encoded at a lower quality until it fits, below the profile's score if
  necessary but never under 50, and never with fewer pixels. A file that
  cannot fit is skipped with `SIZE_LIMIT_NOT_MET`. A `lossless` job can
  therefore write a lossy copy.
- `reoptimize_copies` (default `false`): reprocess earlier copies when the
  profile compresses more or there is HDR or metadata to remove. When the
  original of a copy is recorded in the history, unchanged and inside an
  allowed read root, compression starts from it and the result names it in
  `compressed_from`.
- `strip_metadata` (default `false`): remove metadata (EXIF, XMP, IPTC and
  comments, where supported). The ICC profile, display orientation and any HDR
  gain-map or Motion Photo structure are kept.
- `discard_hdr` (default `false`): drop supported gain maps from Ultra HDR JPEG
  and Apple HEIC photos and keep the SDR image. HDR Motion Photos are skipped
  with `UNSUPPORTED_OPERATION`.
- `strip_location` (default `false`): remove where the photo was taken (EXIF
  GPS and the place fields of XMP and IPTC) and keep the other metadata. A
  file whose location cannot be removed is skipped.
- `name_pattern` (optional, 1–128 characters): a suffix for the copies, such
  as `-web`, or their whole name when it has `{name}` or `{phone_name}`. Both
  can use `{date}`, `{time}`, `{year}`, `{month}`, `{day}`, `{hour}`,
  `{minute}`, `{second}`, `{width}`, `{height}`, `{size}`,
  `{folder}`, `{profile}`, `{quality}`, `{score}`, `{format}`,
  `{original_format}`, `{camera}`, `{lens}`, `{iso}`, `{aperture}` and `{focal}`
  ([meanings](USER_GUIDE.md#naming-copies)). A folder or an unknown
  placeholder is an invalid-params error.
- `max_bytes` and `name_pattern` apply to copies and are refused with
  `replace_originals`.
- `idempotency_key` (optional, 1–128 characters): retrying with the same key
  and the same arguments returns the existing job instead of starting another;
  the same key with different arguments is rejected.

### `validate_image`

Set `strip_metadata` to `true` when the copy was optimized with metadata
stripping. Validation checks the expected removals and retained colour profile
and display orientation. PNG, GIF, TIFF and VP8L use exact lossless validation.
VP8 validation checks quality and exact alpha. AVIF checks quality, sample
format, colour signalling and retained items and properties. HEIC checks the same container invariants and measures SSIMULACRA2 on the composed image. Strip keeps ICC and non-default EXIF orientation. JPEG XL checks
retained boxes, ICC, and full-depth samples or scored quality and exact alpha.

```json
{ "original": "Trip/a.jpg", "candidate": "Trip-optimized/Trip/a.jpg", "profile": "balanced" }
```

Both paths need read grants. It returns `passed`, `reason` (a stable code
when it failed), `profile`, sizes and `saved_bytes`, `score`, `threshold`,
`worst_region_score`, `hdr_score`, `pixel_exact`, `hdr_detected`,
`motion_detected`, `metric`/`metric_version`, `secondary_metric`
(Butteraugli distance, informational only: `{id, version, value}`) and
`checks` (each `passed`, `failed`, `not_applicable` or `not_evaluated`; a
check that could not run is never reported as passed). Nothing is written.

### `export_images`

```json
{
  "paths": ["Trip"],
  "output_dir": "Trip-web",
  "confirm_transform": true,
  "preset": "web",
  "format": "webp",
  "lossless": true,
  "max_width": null,
  "max_height": null,
  "min_score": null,
  "resize": null,
  "long_edge": null,
  "max_megapixels": null,
  "aspect": null,
  "fixed_orientation": false,
  "recursive": true,
  "dry_run": false,
  "wait_seconds": 30
}
```

`preset`: `web` (fits 2560 px, minimum score 80), `email` (1600 px, 70),
`original_size` (90) or `custom` (90); `max_width`, `max_height` and
`min_score` (50–100) override the preset. Optional resize rules: `resize`
(`web`, `email`, `full_hd`, `uhd_4k`, `max_12mp`, `square`, `portrait_4_5`,
`wallpaper_16_9` or `print_3_2`; replaces the preset's box), `long_edge`
(pixels), `max_megapixels`, `aspect` (`"W:H"`, centre crop) and
`fixed_orientation` (apply the ratio and box as given instead of turning
them with each photo). An unknown `resize` id or a malformed `aspect` is an
invalid-params error. Images are never upscaled.

`max_bytes`, `strip_metadata`, `discard_hdr`, `strip_location` and
`name_pattern` work as in [`optimize_images`](#optimize_images). A lossless
copy over `max_bytes` is skipped with `SIZE_LIMIT_NOT_MET`.

Two options apply to conversions only (another `format`, `convert: true` or
`lossless: true`) and are refused otherwise. Both default to off:

- `background`: a colour written `#RRGGBB` (the `#` may be left out) that
  replaces transparency.
- `drop_unknown_metadata`: remove unrecognised data (private JPEG application
  segments, such as camera data, unknown GIF application extensions, WebP
  chunks and JPEG XL boxes) instead of skipping the file with
  `UNKNOWN_AUXILIARY_DATA`. Data after the image still skips. Results add the
  `unknown_metadata_dropped` check.

`format` accepts `jpeg`, `png`, `webp`, `avif`, `jxl`, `heic`, `gif`, `tiff`, `bmp`, `ico`,
`icns` and `auto`. Check `get_capabilities` for HEIC availability. `auto` converts each
image to supported formats other than TIFF, BMP, ICO, ICNS and its own format and writes only the smallest
accepted copy; formats that cannot keep its transparency, metadata or score
are left out. For still images with `lossless: true`, Auto tries PNG, WebP and JPEG XL.
The result's validation adds an `auto_format` check listing each format's
size or skip reason, and `output_format` gives the chosen one. The legacy
default `jpeg` retains source-format export unless `convert: true` is set.
Choosing another format enables conversion directly. With no preset or resize
rules, a conversion keeps the original dimensions. `lossless: true` requires
exact decoded pixels and is supported for PNG, WebP, JPEG XL, TIFF, BMP, ICO and
ICNS. PNG, TIFF, BMP, ICO and ICNS always use lossless coding. TIFF writes `.tif` copies with 8- or 16-bit
grayscale or RGB, optional alpha, and supported ICC, EXIF, GPS and XMP.
BMP writes 8-bit RGB with optional alpha and embeds non-sRGB ICC profiles.
It rounds 16-bit samples to 8 bits per channel and requires metadata removal
on inputs with EXIF or XMP.
JPEG requires opaque pixels; AVIF keeps transparency made of exact 8-bit
values. ICO and ICNS copies need metadata removal for sources with EXIF or XMP. SVG
sources are drawn at the requested size, which may be larger than the
document.
HEIC uses scored 8-bit RGB output and skips sources carrying alpha.
Conversion skips same-format inputs with `CONVERSION_SAME_FORMAT` and
transparency the selected encoder cannot carry with
`CONVERSION_ALPHA_UNSUPPORTED` unless `background` fills it. Animated GIF, WebP and APNG convert between
one another at their original size. The `png` target writes pixel-exact
`.png` animations. Auto considers the other two formats. From lossy WebP,
Auto tries APNG only if GIF produced no copy. Lossless also accepts GIF
when its animation canvases remain exact.
Optimize and validate support APNG and animated WebP in their own formats.
They preserve animation controls and keep APNG and VP8L samples exact.
Scored WebP trials check every displayed canvas and require exact alpha.
Export reports the cumulative timing rounding from APNG to WebP or GIF.
APNG sources with a hidden default image and animation resizing are
skipped with `UNSUPPORTED_OPERATION`.
GIF keeps at most 256 colours: an image with that few is converted exactly,
otherwise its single palette encoding must reach the score. GIF transparency
is fully on or off, so partly transparent sources skip with
`CONVERSION_ALPHA_UNSUPPORTED`. GIF keeps XMP but has no EXIF or colour
profile: sources with EXIF skip with `UNSUPPORTED_METADATA_LAYOUT` unless
metadata removal is on, and an opaque image with a wide-gamut profile is
rendered to sRGB.

Results have status `exported` (or `would_export`)
and `export_size: [width, height]`; the summary adds `exported` and
`exported_output_bytes`. `get_capabilities` lists the export formats and
presets under `exports`, with `lossless` and `alpha` flags per target.

### Progress notifications

When a `tools/call` request for `plan_optimization`, `optimize_images` or
`export_images` carries `_meta.progressToken`, the server sends
`notifications/progress` about every 250 ms while it waits (up to
`wait_seconds`). Updates include `progress` (files finished) and a short
`message`. If the job completes while the request is waiting, the final
notification includes `total` (the number of files discovered). Poll
`get_job_status` to follow jobs that outlive the call.

### Job status (returned by the submit tools and `get_job_status`)

```json
{
  "schema_version": "1.0",
  "job_id": "job_3f2a9c0d1e4b5a6c7d8e",
  "state": "completed",
  "dry_run": false,
  "profile": "balanced",
  "metric": "ssimulacra2",
  "metric_version": "ssimulacra2-rs 0.5.1",
  "stop_reason": null,
  "summary": {
    "discovered": 2, "processed": 2, "optimized": 2, "skipped": 0, "failed": 0,
    "cancelled": 0, "hdr_detected": 0, "motion_detected": 0,
    "original_bytes": 0, "output_bytes": 0, "saved_bytes": 0, "savings_ratio": 0.0
  },
  "results_available": 2,
  "created_at": "2026-12-13T10:00:00Z",
  "finished_at": "2026-12-13T10:00:01Z",
  "elapsed_ms": 1200
}
```

(Illustrative shape; numbers are placeholders, not measurements.)

`state`: `running`, `cancelling`, `completed` or `cancelled`. Job IDs are
opaque and random, and valid only in the server process that created them.
Jobs do not survive the server: when the client disconnects, running jobs are
cancelled and the server waits for them to stop. Nothing is resumed later.

### `get_job_results`

```json
{ "job_id": "job_…", "limit": 50, "cursor": null }
```

It returns `results` (completion order) and `next_cursor`. While the job is
running, a cursor is always returned so you can continue later. Each result
has `source_path`, `output_path` (only for written files), `status`
(`optimized` / `would_optimize` / `exported` / `would_export` / `skipped` /
`failed` / `cancelled`), `export_size` (exports only),
`reason`, `detail`, `original_bytes`, `output_bytes`, `saved_bytes`,
`hdr_detected`, `motion_detected`, `method` (`lossless_transcode` / `lossless_reencode` / `webp_reencode` / `avif_reencode` / `jxl_reencode` /
`reencode`), `score`, `quality`, `progressive`, `candidates_evaluated`,
`validation` (`passed` / `failed`), `checks` (each with `id` and `status`:
`passed`, `failed`, `not_applicable` or `not_evaluated`) and `duration_ms`.

Expected skips (`INSUFFICIENT_SAVINGS`, `UNSUPPORTED_HDR_VARIANT`, …) are
`skipped`, not `failed`. See [COMPATIBILITY.md](COMPATIBILITY.md) for all
codes.

### `cancel_job`

It returns `cancelling` until the job has stopped (or the terminal state if it
had already finished). Files in progress stop at a safe point; outputs already
written are complete and are kept.

## Errors

- Path outside the grants, or no grant configured: JSON-RPC `invalid_params`
  whose message starts with `PATH_NOT_ALLOWED`, with `data.reason`.
- Too many running jobs: `RESOURCE_LIMIT`.
- Bad arguments (empty or too many `paths`, `wait_seconds` > 120, unknown
  fields, idempotency conflict, bad cursor, unknown `job_id`):
  `invalid_params`.

## Verification

- `cargo test -p svelpix-mcp`: authorization (no grant, `..`, absolute paths
  outside grants, output that is a file), an end-to-end optimization of a
  nested folder with paged results, outputs contained in the write grant,
  originals unchanged, idempotent retry, conflicting key, a dry run that
  writes nothing, `export_images` (confirmation required, invalid scores
  refused, output contained in the grant, PNG conversion, resized dimensions,
  original unchanged) and `validate_image` (savings failure, read-grant
  enforcement, secondary metric present).
- `cargo test -p svelpix-cli --test cli`: the real binary over stdio:
  `initialize` (protocol 2025-06-18), `tools/list` (9 tools and their
  annotations), `inspect_image`, `optimize_images` to completion, and denials
  for read and write escapes.

The MCP integration test checks progress notifications using an in-process
rmcp client. MCP Inspector, specific agent clients (MCP-05) and packaged
builds still need verification.
