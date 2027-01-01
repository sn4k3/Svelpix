cli-result-optimized = optimized { $before } → { $after } (−{ $percent })
cli-result-would-optimize = would optimize { $before } → { $after } (−{ $percent })
cli-result-skipped = skipped: { $reason }
cli-result-failed = failed: { $reason }
cli-result-cancelled = cancelled
cli-summary =
    { $processed ->
        [one] { $processed } file processed
       *[other] { $processed } files processed
    }: { $optimized } optimized, { $skipped } skipped, { $failed } failed.
cli-saved = Saved { $saved } of { $original } ({ $percent }).
cli-would-save = Would save { $saved } of { $original } ({ $percent }).
cli-output-required = An output folder is required (use --output), unless --dry-run is given.
cli-inspect-format = Format
cli-inspect-dimensions = Dimensions
cli-inspect-hdr = HDR gain map
cli-inspect-motion = Motion photo
cli-inspect-optimizable = Can optimize
cli-yes = yes
cli-no = no
cli-inspect-components = { $count ->
        [one] { $count } component
       *[other] { $count } components
    }
jpeg-coding-baseline = baseline
jpeg-coding-extended-sequential = extended sequential
jpeg-coding-progressive = progressive
jpeg-coding-lossless = lossless
jpeg-coding-hierarchical = hierarchical
jpeg-coding-arithmetic-sequential = arithmetic sequential
jpeg-coding-arithmetic-progressive = arithmetic progressive
jpeg-coding-arithmetic-lossless = arithmetic lossless
cli-inspect-quality = Source quality (estimate)
cli-inspect-quality-exact = { $quality } (standard tables)
cli-inspect-quality-approx = about { $quality } (custom tables)
cli-history-unavailable = Local history is unavailable: { $error }
cli-history-empty = The local history is empty.
cli-history-stats = { $entries ->
        [one] { $entries } entry
       *[other] { $entries } entries
    }: { $optimized } optimized, { $skipped } skipped, { $failed } failed. Saved { $saved } of { $original }.
cli-history-cleared = { $count ->
        [one] { $count } history entry deleted.
       *[other] { $count } history entries deleted.
    }
history-status-optimized = optimized
history-status-converted = converted
history-status-resized = resized
history-status-skipped = skipped
history-status-failed = failed
history-status-cancelled = cancelled

## Command-line help (`--help`). Argument names, `[OPTIONS]`, `[default: …]`
## and `[possible values: …]` are clap syntax and stay as they are.
cli-help-heading-usage = Usage:
cli-help-heading-arguments = Arguments
cli-help-heading-options = Options
cli-help-heading-commands = Commands
cli-help-value-command = COMMAND
cli-help-flag-help = Print help
cli-help-flag-version = Print version
cli-help-subcommand-help = Print this message or the help of the given subcommand(s)
cli-help-arg-language = UI language for human-readable output: `system` or a BCP 47 tag (e.g. `pt-PT`).
cli-help-inspect = Read-only inspection of format, HDR/motion signals and optimizability.
cli-help-inspect-arg-paths = Files to inspect.
cli-help-inspect-arg-json = Print versioned JSON.
cli-help-optimize = Optimize photos into a separate folder or replace originals with --replace.
cli-help-optimize-arg-paths = Files and/or folders.
cli-help-optimize-arg-output = Output folder (required unless --dry-run or --replace). Relative folder layout is preserved.
cli-help-optimize-arg-profile = Optimization profile: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing, or the name of a profile saved in the app.
cli-help-optimize-arg-recursive = Recurse into folders (default).
cli-help-optimize-arg-no_recursive = Do not recurse into subfolders.
cli-help-optimize-arg-dry_run = Evaluate candidates in memory; write nothing.
cli-help-optimize-arg-no_clobber_fail = Fail instead of renaming when an output file already exists.
cli-help-optimize-arg-json = Print one versioned JSON document at the end.
cli-help-optimize-arg-jsonl = Stream JSON Lines: one result per file, then a summary line.
cli-help-optimize-arg-workers = Worker threads (0 = automatic).
cli-help-optimize-arg-quiet = Print only the summary.
cli-help-optimize-arg-no_history = Do not read or write the local history for this run.
cli-help-optimize-arg-max_size = Largest copy to write, such as 500KB or 2MB. Copies that are still larger are encoded at a lower quality until they fit. Incompatible with --replace.
cli-help-optimize-arg-name = Suffix for the copies, such as -web, or their whole name when it has {"{name}"}. Also {"{phone_name}"} (IMG_20260714_183005) {"{date}"} {"{time}"} {"{year}"} {"{month}"} {"{day}"} {"{hour}"} {"{minute}"} {"{second}"} {"{width}"} {"{height}"} {"{size}"} {"{folder}"} {"{profile}"} {"{quality}"} {"{score}"} {"{format}"} {"{original_format}"} {"{camera}"} {"{lens}"} {"{iso}"} {"{aperture}"} {"{focal}"}. The extension is added.
cli-help-optimize-arg-unsigned_copies = Create unsigned copies by omitting supported C2PA Content Credentials (signatures). Incompatible with --replace.
cli-help-optimize-arg-unsigned_in_place = With --replace: omit supported C2PA Content Credentials (signatures) from the replaced originals. Only a backup keeps the signed file.
cli-help-optimize-arg-memory_budget_mib = Working memory all workers may use at once, in MiB (default 8192). Large photos then run with fewer files in parallel; a photo needing more than the whole budget is skipped with RESOURCE_LIMIT.
cli-help-history = Local optimization history (statistics, recent entries, purge).
cli-help-history-stats = Totals over the whole local history.
cli-help-history-stats-arg-json = Print versioned JSON.
cli-help-history-list = Most recent entries, newest first.
cli-help-history-list-arg-limit = Number of entries (at most 10000).
cli-help-history-list-arg-json = Print versioned JSON.
cli-help-history-clear = Delete every history entry.
cli-help-mcp = Local Model Context Protocol server.
cli-help-mcp-serve = Serve MCP over stdio. Access is denied by default.
cli-help-mcp-serve-arg-allow_read_all = Allow reading from any input path.
cli-help-mcp-serve-arg-allow_replace = Allow explicit replacement of authorized inputs with a backup.
cli-help-mcp-serve-arg-stdio = Use the stdio transport (required; no network listener exists).
cli-help-mcp-serve-arg-allow_read = Folder the server may read from (repeatable). Default: none (deny all).
cli-help-mcp-serve-arg-allow_write = Folder optimized copies may be written into (repeatable). Default: none.

## In-place replacement and its journal.
cli-help-optimize-arg-replace = Replace the originals in place (requires --yes). A verified backup of each original is kept unless --no-backup is given.
cli-help-optimize-arg-no_backup = With --replace: keep no backups of the originals.
cli-help-optimize-arg-yes = Confirm --replace for this run.
cli-help-journal = In-place replacement journal: list, recover, restore, prune backups.
cli-help-journal-list = Most recent in-place replacements, newest first.
cli-help-journal-list-arg-limit = Number of entries.
cli-help-journal-list-arg-json = Print versioned JSON.
cli-help-journal-recover = Settle replacements interrupted by a crash or power loss.
cli-help-journal-restore = Put the backed-up original of a replacement back.
cli-help-journal-restore-arg-id = Journal entry number (see `journal list`).
cli-help-journal-prune = Delete backups of finished replacements older than a number of days.
cli-help-journal-prune-arg-older_than_days = Minimum age in days (0 = all finished replacements).
cli-help-journal-prune-arg-yes = Confirm deleting backups.
cli-help-journal-prune-arg-json = Print versioned JSON.
cli-replace-needs-yes = --replace changes your original files. Add --yes to confirm (backups stay on unless you also pass --no-backup), or use --output to write copies instead.
cli-replace-unavailable = In-place replacement is unavailable: { $error }
cli-result-replaced = replaced in place { $before } → { $after } (−{ $percent })
cli-result-backup = backup: { $path }
cli-journal-recovered =
    { $count ->
        [one] Settled { $count } interrupted replacement.
       *[other] Settled { $count } interrupted replacements.
    }
cli-journal-empty = No in-place replacements recorded.
cli-journal-nothing-to-recover = Nothing to recover.
cli-journal-restored = Restored entry #{ $id }: { $path }
cli-journal-restore-failed = Could not restore: { $error }
cli-journal-prune-needs-yes = Pruning deletes backups of replaced originals permanently. Add --yes to confirm.
cli-journal-pruned =
    { $count ->
        [one] Deleted { $count } backup ({ $size }).
       *[other] Deleted { $count } backups ({ $size }).
    }
cli-journal-prune-kept =
    { $count ->
        [one] Kept { $count } backup that no longer matches its original: { $ids }
       *[other] Kept { $count } backups that no longer match their originals: { $ids }
    }
journal-state-prepared = prepared
journal-state-backed-up = backed up
journal-state-staged = staged
journal-state-committing = committing
journal-state-committed = replaced
journal-state-rolled-back = rolled back
journal-state-needs-attention = NEEDS ATTENTION
journal-state-restored = restored

## Diagnostics, export, validation, benchmark and watch folders.
cli-help-arg-verbose = Diagnostic messages on stderr (no paths or image metadata).
cli-help-common-arg-workers = Maximum worker threads (0 = set by --resource-mode).
cli-help-common-arg-disable_format = Skip sources in this format. May be repeated.
cli-help-validate-arg-strip_metadata = Verify that removable metadata was stripped and display orientation and the colour profile were preserved.
cli-help-common-arg-resource_mode = Worker scheduling: quiet (fewer workers), balanced or maximum (all processors).
cli-help-common-arg-memory_budget_mib = Working memory all workers may use at once, in MiB (default 8192).
cli-help-common-arg-exclude = Skip files matching a pattern (repeatable). Use *, ** and ?; a pattern containing / matches the path below the added folder.
cli-help-common-arg-min_savings_percent = Minimum savings in percent for a file to be kept (default 1).
cli-help-common-arg-min_savings_kib = Minimum savings in KiB for a file to be kept (default 0).
cli-help-common-arg-csv = Also write a CSV report of every file to this path.
cli-help-common-arg-quiet = Print only the summary.
cli-help-export = Write resized or converted copies into a separate folder.
cli-help-export-arg-paths = Files and/or folders.
cli-help-export-arg-output = Output folder (required). Relative folder layout is preserved.
cli-help-export-arg-preset = Export preset: web (2560 px), email (1600 px), original-size or custom.
cli-help-export-arg-format = Convert to JPEG, PNG, WebP, AVIF, JPEG XL, HEIC, GIF, TIFF, BMP, ICO or ICNS. Use auto to keep the smallest copy, excluding TIFF, BMP, ICO and ICNS. Omit this option to keep the source format. SVG files are drawn at the requested size, which may be larger than the document. With no size set, a Windows icon is drawn at 256 pixels on its long side and a macOS icon at 1024.
cli-help-export-arg-lossless = Require lossless conversion. Available for PNG, WebP, JPEG XL, TIFF, BMP, ICO and ICNS. For still images, with auto, only PNG, WebP and JPEG XL are tried. Exact animated GIF output is also available.
cli-help-export-arg-max_width = Maximum width in pixels (0 = unlimited). Never upscales.
cli-help-export-arg-max_height = Maximum height in pixels (0 = unlimited). Never upscales.
cli-help-export-arg-min_score = Minimum SSIMULACRA2 score of the encode against the resized image (50–100).
cli-help-export-arg-no_recursive = Do not recurse into subfolders.
cli-help-export-arg-max_size = Largest copy to write, such as 500KB or 2MB. The quality is lowered until the copy fits; the pixel size is not.
cli-help-export-arg-name = Suffix for the copies, such as -web, or their whole name when it has {"{name}"}. Also {"{phone_name}"} (IMG_20260714_183005) {"{date}"} {"{time}"} {"{year}"} {"{month}"} {"{day}"} {"{hour}"} {"{minute}"} {"{second}"} {"{width}"} {"{height}"} {"{size}"} {"{folder}"} {"{profile}"} {"{quality}"} {"{score}"} {"{format}"} {"{original_format}"} {"{camera}"} {"{lens}"} {"{iso}"} {"{aperture}"} {"{focal}"}. The extension is added.
cli-help-export-arg-dry_run = Evaluate in memory; write nothing.
cli-help-export-arg-json = Print one versioned JSON document at the end.
cli-help-export-arg-jsonl = Stream JSON Lines: one result per file, then a summary line.
cli-help-validate = Compare an optimized candidate with its original under a profile. Exit code 3 when validation fails.
cli-help-validate-arg-original = Original file.
cli-help-validate-arg-candidate = Candidate to compare with the original.
cli-help-validate-arg-profile = Profile whose thresholds apply: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing, or the name of a profile saved in the app.
cli-help-validate-arg-unsigned_copies = Accept a candidate without the original’s C2PA Content Credential (signature).
cli-help-validate-arg-json = Print versioned JSON.
cli-help-benchmark = Measure savings, scores and speed on a set of photos without writing images.
cli-help-benchmark-arg-paths = Folders or files to measure (never modified).
cli-help-benchmark-arg-output = Folder for benchmark.json and benchmark.csv.
cli-help-benchmark-arg-profile = Profile to measure: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing, or the name of a profile saved in the app.
cli-help-watch = Optimize photos as they arrive in watched folders, into a separate output folder.
cli-help-watch-arg-paths = Folders to watch.
cli-help-watch-arg-output = Output folder for optimized copies (originals are never replaced).
cli-help-watch-arg-profile = Optimization profile: lossless, maximum-quality, balanced, high-compression, maximum-compression, web-sharing, or the name of a profile saved in the app.
cli-help-watch-arg-no_recursive = Do not watch subfolders.
cli-help-watch-arg-settle_ms = Milliseconds a file must stay unchanged before it is optimized.
cli-help-watch-arg-initial_scan = Also optimize photos already in the folders when watching starts.
cli-help-watch-arg-stop_after_secs = Stop after this many seconds (0 = until interrupted).
cli-help-watch-arg-jsonl = Print JSON Lines (one result per file).
cli-result-exported = exported { $before } → { $after } ({ $width } × { $height })
cli-result-would-export = would export { $before } → { $after } ({ $width } × { $height })
cli-export-summary =
    { $processed ->
        [one] { $processed } file processed
       *[other] { $processed } files processed
    }: { $exported } exported, { $skipped } skipped, { $failed } failed. Exported { $output } from { $original }.
cli-export-format-unsupported = Export to { $format } is not available in this version.
cli-exclude-invalid = Exclusion patterns must not be empty and must have at most 256 characters.
cli-csv-failed = The CSV report could not be written: { $error }
cli-validate-read-failed = The files could not be read: { $error }
cli-validate-passed = Validation passed.
cli-validate-failed = Validation failed: { $reason }
cli-validate-secondary = Secondary metric (informational) { $metric }: { $value }
cli-check-passed = { "[" }passed]
cli-check-failed = { "[" }FAILED]
cli-check-not-applicable = { "[" }n/a]
cli-check-not-evaluated = { "[" }not evaluated]
cli-benchmark-done =
    { $count ->
        [one] Measured { $count } file
       *[other] Measured { $count } files
    }: would save { $saved } of { $original }, { $rate } files per minute. Report: { $path }
cli-watch-started =
    { $count ->
        [one] Watching { $count } folder. Optimized copies go to { $output }. Press Ctrl+C to stop.
       *[other] Watching { $count } folders. Optimized copies go to { $output }. Press Ctrl+C to stop.
    }

cli-help-export-arg-resize = Built-in resize rules: web, email, full-hd, uhd-4k, max-12mp, square, portrait-4-5, wallpaper-16-9 or print-3-2. Replaces the preset size; --max-width and --max-height still apply.
cli-help-export-arg-long_edge = Maximum length of the longest side in pixels. Never upscales.
cli-help-export-arg-max_megapixels = Maximum pixel count in megapixels, such as 12. Never upscales.
cli-help-export-arg-aspect = Centre-crop to an aspect ratio such as 1:1, 4:5 or 16:9.
cli-help-export-arg-fixed_orientation = Apply --aspect and the size box as given instead of turning them with the photo.
cli-help-common-arg-strip_metadata = Remove metadata from outputs (EXIF, XMP, IPTC, comments). The ICC profile, orientation and HDR gain-map or Motion Photo structure are kept.
cli-help-common-arg-strip_location = Remove only where the photo was taken (GPS and place fields). Files whose location cannot be removed are skipped.
cli-help-common-arg-keep_debug_data = Keep camera debug data (such as Qualcomm debug records), which is removed by default; ignored with --strip-metadata. ({ settings-jpeg-only })
cli-help-common-arg-reoptimize_copies = Optimize earlier { $app } copies again when stronger compression, HDR removal, metadata removal or resizing can change them. Off by default.
cli-help-common-arg-include_externally_optimized = Also process photos that another optimizer (JPEGmini, jpeg-recompress) already compressed; they are skipped by default. ({ settings-jpeg-only })
cli-help-common-arg-no_comment = Do not add the optimization comment ({ $app }, version and profile) to JPEG, PNG and GIF copies.
cli-help-common-arg-discard_hdr = Drop supported gain maps from Ultra HDR JPEG and Apple HEIC copies. HDR Motion Photos are skipped.

## update

cli-help-update = Check for a newer release and install it.
cli-help-update-arg-check = Only check; do not download or install.
cli-help-update-arg-yes = Download and install without asking.
cli-help-update-arg-prerelease = Include prerelease versions.
cli-update-up-to-date = { $app } { $version } is the latest version.
cli-update-available = { $app } { $version } is available (installed: { $current }). Release page: { $url }
cli-update-needs-yes = Add --yes to download, verify and install it.
cli-update-downloading = Downloading { $name } ({ $size })…
cli-update-after-exit = The installer starts when this command exits.
cli-update-installed = Installed { $app } { $version }.
cli-update-failed = Update failed: { $error }

cli-help-common-arg-png_level = PNG · Optimization level (0–6, Default 2)
cli-help-common-arg-avif_speed = AVIF · Encoder speed (0–10, Default 8)
cli-help-common-arg-jxl_effort = JPEG XL · Encoder effort (1–10). { settings-jxl-effort-hint }

cli-help-export-arg-background = Replace transparency with this colour, written #RRGGBB. Requires --format.
cli-help-export-arg-drop_unknown_metadata = Drop unrecognised data, such as private camera segments, instead of skipping the file. Data after the image still skips. Requires --format.
cli-profile-unknown = Unknown profile “{ $name }”. Available profiles: { $ids }.
