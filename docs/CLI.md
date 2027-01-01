# Command-line interface

The executable is `svelpix` (`svelpix.exe` on Windows), built from `svelpix-cli`.

```text
svelpix [--language <system|BCP47>] [-v] <COMMAND>

  inspect    Read-only inspection of format, HDR/motion signals and optimizability
  optimize   Optimize photos into a separate folder or replace originals with --replace
  export     Resized or converted copies into a separate folder
  validate   Compare an optimized candidate with its original
  benchmark  Measure savings, scores and speed without writing images
  watch      Optimize photos as they arrive in watched folders
  history    Local history
  journal    In-place replacement journal
  mcp        Local Model Context Protocol server (see MCP.md)
```

`-v, --verbose` (or the `SVELPIX_LOG` environment variable, for example
`SVELPIX_LOG=debug`) writes diagnostic events to stderr: discovery counts,
worker counts, per-file timings and decisions. They never contain file paths
or image metadata, and stdout (including JSON) is unaffected.

`--language` (`system`, a BCP 47 tag negotiated against the shipped languages,
or the pseudo-locale `en-XA`) changes human-readable output only. JSON output, reason codes and
exit codes are the same in every language. `--help` follows the same language
(descriptions and headings come from the catalogs); argument names,
`[OPTIONS]`, `[default: …]`, `[possible values: …]` and clap's own parse
errors stay in English.

## `svelpix inspect <PATHS>... [--json]`

Reads each file and reports format, dimensions, frame coding, HDR gain-map and
motion-photo detection, and whether it can be optimized. It never writes
anything.

```text
photo.jpg
  Format: JPEG (68.2 KiB)
  Dimensions: 640 × 480 (3 components, baseline)
  HDR gain map: no
  Motion photo: no
  Can optimize: yes
```

`--json` prints `{"schema_version":"1.0","command":"inspect","results":[...]}`.
Each result has `path` plus either `inspection` (the full typed inspection,
including the marker inventory summary and `capability`) or `error`.

## `svelpix optimize <PATHS>... [options]`

| Option | Meaning |
| --- | --- |
| `-o, --output <DIR>` | Output folder. Required unless `--dry-run` or `--replace`. The input layout is mirrored under it, starting with each input folder's name. |
| `--profile <P>` | `lossless` (pixel-exact only), `maximum-quality`, `balanced` (default), `high-compression`, `maximum-compression`, `web-sharing`, or the name of a [saved profile](#saved-profiles). |
| `--recursive` / `--no-recursive` | Recurse into subfolders (default: recursive). Links and junctions are never followed. |
| `--dry-run` | Run the full search in memory; write nothing. Status `would_optimize`. |
| `--no-clobber-fail` | If the output name exists, fail with `OUTPUT_COLLISION` instead of adding ` (1)` before the source extension. Either way, an existing file with exactly the same bytes is reused: the file is skipped with `IDENTICAL_OUTPUT_EXISTS` and `output_path` points to it. |
| `--json` | One JSON document at the end with `summary` and `results`. |
| `--jsonl` | One JSON line per file (`"type":"result"`) as files finish, then a summary line (`"command":"summary"`). |
| `--workers <N>` | Upper bound on worker threads; `0` = set by `--resource-mode`. |
| `--resource-mode <M>` | `quiet` (a quarter of the logical CPUs, 1 to 2), `balanced` (default: half, 1 to 8) or `maximum` (all, up to 16). |
| `-q, --quiet` | Print only the summary. |
| `--memory-budget-mib <MIB>` | Working memory all workers may reserve at once (default 8192). Large photos run with fewer files in parallel; a photo needing more than the whole budget is skipped with `RESOURCE_LIMIT`. See [BENCHMARKS.md](BENCHMARKS.md). |
| `--exclude <PATTERN>` | Skip discovered files matching the pattern (repeatable, at most 256 characters each). `*` matches within a name, `**` across folders, `?` one character; matching is case-insensitive. A pattern without `/` matches the file name; with `/` it matches the path below the added folder (for example `Raw/**`). Files named explicitly are never excluded. |
| `--strip-metadata` | Remove private metadata such as EXIF location, camera and date details, XMP, IPTC and comments where supported. Colour profiles and display orientation are preserved. JPEG, PNG, WebP, AVIF, JPEG XL and HEIC keep non-default orientation in one-tag EXIF. TIFF keeps the Orientation tag. JPEG keeps the required HDR gain-map or Motion Photo structure. C2PA credentials still need `--unsigned-copies`/`--unsigned-in-place`. |
| `--strip-location` | Remove only where the photo was taken: EXIF GPS, the coordinate and place fields of XMP and IPTC, and the location of a Motion Photo's video. Other metadata is kept. A file whose location cannot be removed is skipped. Captions, keywords and maker notes are not interpreted. |
| `--max-size <SIZE>` | Largest copy to write, such as `500KB`, `2MB`, `1.5MiB` or a number of bytes (KB and MB are decimal). A copy that is still larger is encoded at a lower quality until it fits, below the profile's score if necessary but never under 50. Its dimensions stay the same. A file that cannot fit is skipped with `SIZE_LIMIT_NOT_MET`. Applies to every profile, so a `lossless` run can write a lossy copy. Conflicts with `--replace`. |
| `--name <PATTERN>` | Suffix for the copies, such as `--name -web`, or their whole name when it has `{name}` or `{phone_name}`, such as `--name "{date}_{name}"`. Both can use `{date}`, `{time}`, `{year}`, `{month}`, `{day}`, `{hour}`, `{minute}`, `{second}`, `{width}`, `{height}`, `{size}`, `{folder}`, `{profile}`, `{quality}`, `{score}`, `{format}`, `{original_format}`, `{camera}`, `{lens}`, `{iso}`, `{aperture}` and `{focal}` ([meanings](USER_GUIDE.md#naming-copies)). The extension is added; folders are not allowed. Conflicts with `--replace`. |
| `--disable-format <FORMAT>` | Skip sources with the specified format before checking the container or codec support. All switches default to on. Repeat with any of `jpeg`, `png`, `webp`, `avif`, `heif`, `jxl`, `tiff`, `gif`, `bmp`, `svg`, `ico`, `icns`, `tga`, `qoi` or `pnm`. Also available on `inspect`, `watch`, `validate`, `export`, and `benchmark`. |
| `--no-comment` | Leave out the "Optimized by" comment (application, version and profile) that JPEG, PNG and GIF89a copies otherwise carry. |
| `--include-externally-optimized` | JPEG only. Also process photos that another optimizer marked with its signature comment (`Optimized by JPEGmini`, `Compressed by jpeg-recompress`). By default they are skipped with `OPTIMIZED_BY_OTHER_TOOL`. |
| `--reoptimize-copies` | Reprocess copies already made by Svelpix when the profile compresses more, HDR or metadata can be removed, or the resize rules change their dimensions. Starts from the original when it is still next to the copy or where the history recorded it. Off by default. |
| `--keep-debug-data` | JPEG only. Keep recognized camera debug data (Qualcomm `QTI Debug Metadata`) byte for byte. By default it is removed and all other metadata is kept byte for byte (results add the `debug_data_removed` check). Ignored with `--strip-metadata`. Debug records that a verified camera layout depends on are always kept. |
| `--discard-hdr` | Drop supported gain maps from Ultra HDR JPEG and Apple HEIC copies. JPEG export can then resize the SDR image. HDR Motion Photos are skipped with `UNSUPPORTED_OPERATION`. Results add the `hdr_discarded` check. |
| `--min-savings-percent <P>` / `--min-savings-kib <K>` | For every optimized format, keep a result only when it saves at least this much (defaults 1 % and 0 KiB, any size); otherwise `INSUFFICIENT_SAVINGS`. |
| `--png-level <N>` | oxipng optimization level, 0–6 (default 2). Also available on `watch` and `benchmark`. |
| `--avif-speed <N>` | rav1e speed, 0–10 (default 8). Lower is slower. Also available on `watch` and `benchmark`. |
| `--jxl-effort <N>` | libjxl effort, 1–10 (default 9 for lossless, 7 for lossy). Also available on `watch` and `benchmark`. |
| `--csv <FILE>` | Also write one CSV row per file (see [CSV report](#csv-report)). |
| `--no-history` | Do not read or write the local history for this run (no history-based `ALREADY_OPTIMIZED` skips, nothing recorded; optimization comments still count). |
| `--unsigned-copies` | Omit [C2PA Content Credentials](COMPATIBILITY.md#content-credentials) from separate copies for this run. Without it, signed files are skipped. Off by default. Works with `--dry-run` and conflicts with `--replace`. |
| `--unsigned-in-place` | With `--replace`: also omit those credentials from the replaced originals. Off by default. The signed file then survives only in the backup (none with `--no-backup`). |
| `--replace` | Replace the originals in place instead of writing copies ([ADR 0012](adr/0012-in-place-replacement.md), [FILE_SAFETY.md](FILE_SAFETY.md)). Requires `--yes` (exit code 2 otherwise); cannot be combined with `--output`. Read-only, hard-linked and network-share files and results that are not strictly smaller are skipped. Unfinished replacements from an earlier crash are settled first. |
| `--no-backup` | With `--replace`: keep no verified backup of each original (default: backups in the settings folder under `backups`). |
| `--yes` | Confirms `--replace` for this run. |

Inspection always reports the strict decision. A file with a Content
Credential (C2PA signature) returns `CONTENT_CREDENTIALS` unless optimization
explicitly allows unsigned copies. The validation report for an affected copy
includes `content_credentials_omitted` and `retained_metadata_byte_exact`. The
app neither authenticates the signature nor signs the new image.

<a id="saved-profiles"></a>`--profile` on `optimize`, `validate`, `benchmark` and `watch` also takes the
name of a custom profile saved in the desktop app, written exactly, including
case (`--profile "My web"`). A built-in name wins over a saved profile of the
same name. Profiles are read from the settings folder of the current user, or
from `SVELPIX_CONFIG_DIR` when it is set. An unknown name ends the run with
exit code 2 and lists the available names. JSON output reports a saved profile
as `custom`; `{profile}` in `--name` gives its name.

Human output example:

```text
D:\in\a.jpg: optimized 68.2 KiB → 35.2 KiB (−48.4%)
D:\in\sub\b.jpg: skipped: Savings would be too small to be worth it. [INSUFFICIENT_SAVINGS]
2 files processed: 1 optimized, 1 skipped, 0 failed.
Saved 33.0 KiB of 68.2 KiB (48.4%).
```

Folders are scanned for image extensions (`jpg`, `jpeg`, `jpe`, `jfif`, `png`, `apng`,
`webp`, `avif`, `heic`, `heif`, `jxl`, `tif`, `tiff`, `gif`, `dng`, `bmp`, `dib`,
`svg`, `svgz`, `ico`, `icns`, `tga`, `qoi`, `ppm`, `pgm`, `pbm`, `pnm`, `pam`).
The file content determines the format. TGA, QOI and Netpbm inputs are
converted only; optimization skips them with `UNSUPPORTED_FORMAT`. SVG, SVGZ,
ICO, ICNS and multi-page TIFF are optimized
([what each keeps](COMPATIBILITY.md#formats-and-operations)). BMP inputs can be inspected and converted. Optimization skips them with `UNSUPPORTED_FORMAT`. PNG, APNG, supported GIF, TIFF and VP8L WebP
produce lossless copies with the source extension. VP8 WebP uses the profile's
JPEG score threshold and search budget with exact alpha. Supported static AVIF
uses the same threshold and budget with rav1e speed 8 by default. AVIF decodes
on one thread per job and encodes images from about 0.5 megapixels in up to 16
tiles in parallel, on threads all jobs share (4:2:2 sources are not tiled). The
file does not depend on the number of threads. JPEG XL uses exact modular encoding or scored
VarDCT distance search with exact alpha. Lossless skips WebP without VP8L,
AVIF, lossy JPEG XL and HEIC. Files with a C2PA credential require `--unsigned-copies`.
HEIC uses the system codecs: WIC with Microsoft's HEIF and HEVC Store extensions on Windows, ImageIO on macOS, and libheif with its libde265 and x265 plugins on Linux.
It scores supported stills and tile grids as composed images. Use `--discard-hdr`
to allow dropping a supported Apple gain map. The original SDR base is scored.
In-place replacement works for supported inputs. Resized copies keep the
source format (see [COMPATIBILITY.md](COMPATIBILITY.md#resizing) for supported inputs).
Disabled formats report
`FORMAT_DISABLED`. Enabled HEIC reports `CODEC_UNAVAILABLE` when the system
codecs it needs are missing or do not work: the Store extensions on Windows,
ImageIO on macOS, or libheif and its plugins on Linux. On Windows, a HEIC codec
that stops answering, which can happen when memory runs out, fails the file with
`CODEC_NOT_RESPONDING`; the other files go on. The wait for reading is two
minutes without progress, plus five seconds for every megapixel. Writing reports
no progress, so its whole time is limited: five minutes, plus fifteen seconds
for every megapixel.

`optimize` keeps each frame rectangle, delay and loop count in APNG and
animated WebP. APNG is always lossless. For animated WebP, Lossless keeps
VP8 frames as stored. Scored profiles check every displayed canvas and
require exact alpha. Animation copies that still exceed `--max-size` are skipped.

### Result fields (`schema_version` "1.0")

Per file: `job_id`, `source_path`, `output_path`, `status`
(`optimized` | `would_optimize` | `exported` | `would_export` | `skipped` |
`failed` | `cancelled`),
`reason` (stable code, see [COMPATIBILITY.md](COMPATIBILITY.md)), `detail`,
`format`, `original_bytes`, `output_bytes`, `saved_bytes`, `hdr_detected`,
`motion_detected`, `method` (`lossless_transcode`, `reencode`, or
`lossless_reencode`, `webp_reencode`, `avif_reencode` or `jxl_reencode`), `score`
(SSIMULACRA2; `null` for lossless), `quality` (re-encodes only), `progressive`,
`candidates_evaluated`, `validation`, `duration_ms`, `source_hash` and
`output_hash` (BLAKE3, hex; the output hash is present for optimized and
would-optimize files). With `--replace`: `replaced_original` (`true`;
`output_path` is then the source path) and `backup_path` (when a backup was
kept); both are omitted otherwise. Successful and dry-run exports add
`output_format` (for example, `"webp"`) alongside `export_size` (`[width, height]`).
`format` remains the source format. `output_format` is omitted when unavailable.
A batch that falls back from resizing to optimization (desktop resize rules)
adds `not_resized` with the export's reason code. With `--reoptimize-copies`,
`compressed_from` names the original used in place of the copy at
`source_path`; the sizes and `source_hash` stay those of the copy.

Summary: `discovered`, `processed`, `optimized`, `skipped`, `failed`,
`cancelled`, `hdr_detected`, `motion_detected`, `original_bytes`,
`output_bytes`, `saved_bytes` and `duration_ms`.

Field names and status/reason strings are a stable contract; adding fields is
not a breaking change.

### CSV report

`--csv <FILE>` (on `optimize`, `export`, `benchmark` and `watch`) writes a
UTF-8 file with a header row and the columns `job_id`, `source_path`,
`output_path`, `status`, `reason`, `format`, `original_bytes`,
`output_bytes`, `saved_bytes`, `method`, `quality`, `score`, `hdr_detected`,
`motion_detected`, `replaced_original`, `duration_ms` and `detail`. Cells
that a spreadsheet would read as a formula (starting with `=`, `+`, `-`, `@`,
tab or carriage return) are prefixed with `'`. The file is written through a
temporary file and renamed, never appended.

## `svelpix export <PATHS>... -o <DIR> [options]`

Writes resized or converted copies for sharing. Without `--format`, export
keeps the source format and defaults to the web preset. With `--format`,
conversion defaults to the original dimensions.

| Option | Meaning |
| --- | --- |
| `--preset <P>` | `web` (fits 2560 px, score ≥ 80), `email` (1600 px, ≥ 70), `original-size` (no resize, ≥ 90) or `custom` (≥ 90, set the bounds yourself). |
| `--max-width <PX>` / `--max-height <PX>` | Override the preset's bounds (`0` = unlimited). Never upscales; the aspect ratio is kept unless `--aspect` crops it. |
| `--resize <ID>` | Built-in rules: `web` (long edge 2560), `email` (1600), `full-hd` (box 1920×1080), `uhd-4k` (3840×2160), `max-12mp`, `square` (1:1, 1080), `portrait-4-5` (4:5, 1080×1350, fixed), `wallpaper-16-9` (16:9, 3840×2160, fixed) or `print-3-2` (3:2). Replaces the preset's bounds; `--max-width`/`--max-height` still apply. |
| `--long-edge <PX>` | Maximum length of the longest side. |
| `--max-megapixels <MP>` | Maximum pixel count, such as `12`. |
| `--aspect <W:H>` | Centre-crop to a ratio such as `1:1`, `4:5` or `16:9` before resizing. |
| `--fixed-orientation` | Apply `--aspect` and the box as given. By default both turn with the photo (4:5 becomes 5:4 for a landscape photo). |
| `--min-score <S>` | Minimum SSIMULACRA2 score of the encode against the resized image (50–100). The highest-compression quality that reaches it is chosen; if even quality 95 does not, the file is skipped with `QUALITY_THRESHOLD_NOT_MET`. A picture with a side under 16 pixels must also keep its colours pixel by pixel ([Tiny pictures](COMPATIBILITY.md#tiny-pictures)). |
| `--format <F>` | Convert to `jpeg`, `png`, `webp`, `avif`, `jxl`, `heic`, `gif`, `tiff`, `bmp`, `ico` or `icns`. Use `auto` to keep the smallest accepted copy, excluding TIFF, BMP, ICO, ICNS and the source format. TIFF copies use `.tif`. HEIC requires a working system encoder and decoder; on Windows a copy with a side under 8 pixels is skipped with `IMAGE_TOO_SMALL`. |
| `--lossless` | Require exact decoded pixels with PNG, WebP, JPEG XL, TIFF, BMP, ICO or ICNS. PNG, TIFF, BMP, ICO and ICNS always use lossless coding. BMP rounds 16-bit samples to 8 bits per channel. For still images, `auto` tries PNG, WebP and JPEG XL in lossless mode. GIF is also available for exact animation conversion. |
| `--max-size <SIZE>` | Largest copy to write, as for `optimize`. The quality drops below `--min-score` if necessary, never under 50. Lossless copies over the limit are skipped with `SIZE_LIMIT_NOT_MET`. |
| `--background <#RRGGBB>` | Replace transparency with this colour (the `#` may be left out; quote it in shells that treat `#` as a comment). Needs `--format`. Sources in the target format without transparency still skip with `CONVERSION_SAME_FORMAT`. |
| `--drop-unknown-metadata` | Remove unrecognised data (private JPEG application segments, such as camera data, unknown GIF application extensions, WebP chunks and JPEG XL boxes) instead of skipping the file with `UNKNOWN_AUXILIARY_DATA`. Data after the image still skips. Needs `--format`. Results add the `unknown_metadata_dropped` check. |
| `--name <PATTERN>` | Suffix or whole name of the copies, as for `optimize`. |
| `--dry-run`, `--json`, `--jsonl`, `--no-recursive` and the batch options above | As for `optimize`. |

Rules work in the displayed orientation (EXIF rotation included): crop
first, then the smallest of the box, long edge and megapixel limits. Example:
`svelpix export Trip -o Trip-insta --resize portrait-4-5`.

To convert a folder to lossless WebP at its original dimensions, run
`svelpix export Trip -o Trip-webp --format webp --lossless`. Conversion
skips sources already in the target format (`CONVERSION_SAME_FORMAT`).
JPEG requires opaque pixels (`CONVERSION_ALPHA_UNSUPPORTED`) unless
`--background` fills the transparency. AVIF keeps
transparency made of exact 8-bit values. ICO copies hold the sizes from 256 to
16 pixels that the source is large enough for, and ICNS copies (macOS icons)
those from 1024 to 16. Both need `--strip-metadata` for sources with EXIF or XMP. SVG sources are drawn at the size the resize options
give, which may be larger than the document. With no size option they are drawn
at their own size, except for icons, where they are drawn at 256 pixels on the
long edge for ICO and 1024 for ICNS, so the icon gets every size:
`svelpix export logo.svg -o icons --format icns`. Animated GIF, WebP and APNG convert
between one another at the original size. Select `--format png` for a
pixel-exact `.png` animation. Auto tries the other two formats. For lossy
WebP, it tries APNG only if GIF produced no copy. Use `--min-score` to set the SSIMULACRA2
threshold for lossy conversions. GIF keeps at most 256 colours: an image with that few is converted exactly,
otherwise its single palette encoding must reach the score. GIF transparency
is fully on or off, so partly transparent sources skip with
`CONVERSION_ALPHA_UNSUPPORTED`. GIF keeps XMP but has no EXIF or colour
profile: sources with EXIF skip with `UNSUPPORTED_METADATA_LAYOUT` unless
`--strip-metadata` is set, and an opaque image with a wide-gamut profile is
rendered to sRGB.

APNG conversion rounds cumulative delays to 1 ms for WebP and 10 ms for
GIF. A 16-bit APNG needs reversible 8-bit samples with `--lossless`.
Hidden default images, unrepresentable loop counts and animation resizing
are skipped with `UNSUPPORTED_OPERATION`.

Status `exported` (or `would_export` with `--dry-run`); human output shows
the new dimensions. HDR gain-map photos, motion photos, files with unknown
trailing data and files whose metadata cannot stay ahead of the image are
skipped: their auxiliary data cannot survive a resize. Metadata is kept;
a JPEG COM segment or PNG Comment chunk records conversions unless
`--no-comment` is set. The summary adds `exported`,
`exported_original_bytes` and `exported_output_bytes`.

## `svelpix validate <ORIGINAL> <CANDIDATE> [--profile P] [--unsigned-copies] [--json]`

Independently checks a candidate (for example, a file optimized by another
tool or an earlier version) against its original, read-only, with the same
checks the optimizer runs before writing: supported original, container
re-parse, byte-exact metadata, full-resolution decode, pixel-exact
comparison, SSIMULACRA2 (global and regional), HDR gain map and HDR
rendition, Motion Photo video and minimum savings. Each check is `passed`,
`failed`, `not_applicable` or `not_evaluated` (could not run; never counted
as passed). Butteraugli is reported as an informational secondary metric and
never decides the result. Exit code 3 when validation fails.

A copy may lack the original's recognized camera debug data, which optimizing
removes by default.
Pass `--strip-metadata` when validating a copy optimized with metadata stripping.
Validation checks the expected removals and retained orientation and colour data.
PNG validation also checks full-depth samples.
TIFF validation compares decoded samples and retained tags. WebP checks RGBA
for VP8L and quality scores plus exact alpha for VP8. AVIF checks its retained
items, properties, sample format, colour signalling and perceptual quality.
JPEG XL checks retained boxes and colour profile, then full-depth samples for
modular images or quality and exact alpha for VarDCT.
GIF validation checks the inputs to each composited frame, frame timing and looping.

## `svelpix benchmark <PATHS>... -o <DIR> [--profile P]`

Runs the full optimization search in memory (a dry run) and writes
`benchmark.json` (engine versions, settings, summary, throughput and every
result) and `benchmark.csv` to the output folder. Images are never written.
See [BENCHMARKS.md](BENCHMARKS.md).

## `svelpix watch <FOLDERS>... -o <DIR> [options]`

Watches folders and optimizes images into the output folder as they arrive.
It uses the same image extensions and format support as `optimize`. A file is
processed once it has stayed unchanged for `--settle-ms` (default 2000) and can
be opened. Temporary names used by cameras and sync tools (`.tmp`,
`.part`, `.partial`, `.download` and `.crdownload` endings, names starting
with `~$` or `.`) are ignored, and the
output folder itself is never watched. `--initial-scan` also processes files
already present. Sources already in the local history are skipped.
`--stop-after-secs` ends the run (otherwise it runs until Ctrl+C); `--jsonl`
prints one result line per file. Originals are never replaced in watch mode.

## `svelpix history <stats|list|clear>`

Local history (see [PRIVACY.md](PRIVACY.md) and
[ADR 0010](adr/0010-local-history.md)). Real runs of `optimize`, the desktop
app and MCP jobs record one entry per file when history is enabled; dry runs
are not recorded. A source whose content matches an output recorded as
written is skipped with `ALREADY_OPTIMIZED`. So is a JPEG, PNG or GIF whose
optimization comment records a profile at least as strong as the requested
one (a custom profile: the same settings), with or without history.

| Command | Output |
| --- | --- |
| `history stats [--json]` | Totals: entries, optimized, skipped, failed, cancelled, original/output/saved bytes of optimized files, first and last timestamps (Unix seconds). JSON: `{"schema_version", "command": "history_stats", "stats": {...}}`. |
| `history list [--limit N] [--json]` | Newest entries first (default 20, at most 10000). Human output: UTC time, status, path (or a short fingerprint in privacy mode), and the reason code or sizes. JSON: `command` `history_list` with `entries`. |
| `history clear` | Deletes every entry and compacts the database. |

## `svelpix journal <list|recover|restore>`

The in-place replacement journal (`journal.sqlite3` next to the settings).

| Command | Output |
| --- | --- |
| `journal list [--limit N] [--json]` | Newest entries first: number, UTC time, state (`committed` is shown as *replaced*; `needs_attention` needs a look), file and backup. JSON: `command` `journal_list` with `entries` (`id`, `created_at`, `updated_at`, `source_path`, `source_hash`, `output_hash`, `temp_path`, `backup_path`, `state`, `detail`). |
| `journal recover` | Settles replacements interrupted by a crash or power loss and lists them. |
| `journal restore <id>` | Puts the verified backup of a replaced file back. Refused if the file changed after it was replaced, or if there was no backup. Exit code 1 on refusal. |
| `journal prune --older-than-days <n> --yes [--json]` | Deletes backups of replacements that finished (replaced or restored) at least `n` days ago, after settling interrupted ones. A backup whose content no longer matches the recorded original is kept and listed. Exit code 2 without `--yes`. JSON: `{schema_version, command: "journal_prune", report: {removed, freed_bytes, missing, kept}}`. |

## `svelpix update [--check] [--yes] [--prerelease]`

Checks the project's GitHub releases for a newer version (the only command
that uses the network; see [PRIVACY.md](PRIVACY.md)).

| Option | Meaning |
| --- | --- |
| `--check` | Only report whether a newer version exists and where. |
| `--yes` | Download and install it. Without `--yes` (and without `--check`) the command reports the update and how to install it, and changes nothing. |
| `--prerelease` | Consider pre-releases too. |

The package matching this installation (MSI, portable ZIP, AppImage,
`.deb`, `.rpm`, Arch package or macOS app) is downloaded, checked against
the SHA-256 checksum published with the release and installed the same way
as in the app (see the [user guide](USER_GUIDE.md#updates)). An installation
that cannot be updated in place (built from source, `cargo install`) only
gets the release link. Windows installs finish after the command exits.
Exit code 1 if the check, download, verification or install fails.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Completed. Skipped files are not errors. |
| 1 | At least one file failed (read/write error, decode error and so on). |
| 2 | Usage error (bad arguments, missing `--output`, invalid exclusion pattern). |
| 3 | `validate`: the candidate did not pass validation. |
