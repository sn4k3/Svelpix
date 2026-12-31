# File safety

The design is recorded in [ADR 0007](adr/0007-output-safety.md).

## Guarantees in this build

- **By default originals are never opened for writing**, moved, renamed or
  deleted. Replacement requires explicit opt-in as described below.
- Copies go only into the output folder you choose, mirroring the input
  layout, or next to each source with a name suffix (desktop default,
  `photo-svelpix.jpg`). Paths are validated so nothing can be written outside
  the destination. Files whose name already ends with the suffix are not
  discovered, so copies are never optimized again. A name of your own cannot
  contain folders; copies named with placeholders are recognized only by the
  history or their optimization comment.
- **No overwrites.** If `photo.jpg` already exists in the output folder, the
  new file is `photo (1).jpg`. The CLI's `--no-clobber-fail` makes this a
  failure instead.
- **Watched folders write copies by default.** The app resolves the dedicated
  output folder, refuses a destination that equals or contains a watched
  folder, and excludes the destination from monitoring. **Replace originals**
  is a separate opt-in for each folder, off by default and never taken from
  Optimize or an imported file. It uses the replacement described below, with
  a verified backup unless you turn that off. Results and restored originals
  are recognized by the journal, so they are never processed again, and
  backups are never used as input.
- **Atomic and verified.** Each output is written to a temporary file in the
  destination folder, flushed to disk, read back and compared before it gets
  its final name. A file under its final name is always complete.
- **Changed sources are not committed.** If the original changes while it is
  being optimized (size, modification time or content hash), the result is
  discarded with `SOURCE_CHANGED`.
- **Links are not followed.** Symbolic links, junctions and shortcuts found
  inside folders are skipped. The output folder is excluded from discovery,
  even if it is inside an input folder.
- **Unsafe variants are skipped.** HDR gain maps other than verified Ultra HDR
  files (whose gain map is kept byte-for-byte; only two MPF index fields
  are updated to its new position, and an MPF segment found after the image
  tables is moved unchanged in front of them), motion photos other than
  verified Motion Photo 1.0 files (whose video is kept byte-for-byte), unknown
  trailing data, unusual metadata layouts and unsupported JPEG variants are
  never re-encoded.

## Recovery

- After a crash or power loss, the output folder may contain `.svelpix-tmp-*`
  files. They are incomplete and safe to delete.
- Settings that cannot be read are replaced by defaults. The damaged file is
  kept as `settings.invalid.toml` when possible.

Optimized JPEGs include a verified COM marker with the application name,
engine version and profile ID. Custom profiles include their parameters.
Optimized PNGs carry the same text in a `Comment` text chunk before `IEND`, and
optimized GIF89a files in a comment extension before the trailer (GIF87a has
no extensions, so those copies have none). Existing comments are retained
unless metadata is stripped. The marker counts towards the output size.
It can be turned off with **Add optimization comment** in Settings,
`--no-comment` in the CLI or `optimization_comment: false` in MCP.

## In-place replacement (explicit)

`svelpix optimize <folder> --replace --yes` replaces originals instead of
writing copies. The design is in [ADR 0012](adr/0012-in-place-replacement.md).

- Refused (skipped) for read-only files, files with several hard links, files
  on network shares, and when the result would not be strictly smaller.
- **Backups are on by default.** Each original is copied to
  `%APPDATA%\svelpix\backups\<entry>-<random>\<name>` (or under
  `SVELPIX_CONFIG_DIR`), always into a new folder, and verified before
  anything is replaced. `--no-backup` turns this off. That folder is never
  searched for photos in an in-place run.
- Only one in-place run or journal command runs at a time; a second one is
  refused with a clear message instead of interfering.
- Every step is recorded in a journal (`journal.sqlite3` next to the
  settings) before it happens. The new file is staged next to the original,
  verified, given the original's modification and creation times, and then
  renamed over it in one step. The result is read back and checked.
- After a crash or power loss, the next `--replace` run (or
  `svelpix journal recover`) settles unfinished entries by checking the
  files: replaced, rolled back, or **needs attention** (nothing is deleted,
  the backup path is shown). A backup is removed only when the original is
  verified intact under its own name.
- `svelpix journal restore <entry>` puts a backup back, but only while the
  file still holds the optimized version. **Restore original** in the app's
  History tab does the same, after a question naming the file. Both check the
  contents, not which file it is: an identical copy of the optimized picture
  moved to that path is accepted, and nothing unique is lost. A save by another
  program that lands between the last check and the rename is replaced.
- `svelpix journal prune --older-than-days <n> --yes` deletes backups of
  replacements that finished at least that many days ago. It settles
  interrupted entries first, never touches unfinished, rolled-back or
  needs-attention entries, and keeps any backup whose content no longer
  matches the recorded original or whose photo was deleted, edited or
  damaged since (that backup may be the last good copy).
- Limitations: explicit (non-inherited) file permissions and alternate data
  streams of the original are not carried over; the filesystem type is not
  detected, so on FAT/exFAT drives the final rename is not guaranteed atomic
  and the backup is your protection. Backups are kept until you delete them
  or prune them.
- Fault injection covers an I/O error and a crash at each step, with and
  without backups, plus a locked file, a changed source and a failed backup
  (SAFE-01, SAFE-02; see [TESTING.md](TESTING.md)). Real power loss and
  FAT/exFAT or network drives have not been tested.
- The desktop remembers replacement mode, backup mode and automatic
  replacement across restarts. Automatic replacement is a separate opt-in from
  automatic copies, and it switches off each time you enter replacement mode or
  change backup mode. Entering replacement mode starts with verified folder
  backups. Users can explicitly choose to recycle the verified backup after
  commit or to skip backups.
  MCP requires both `--allow-replace` and `replace_originals: true` and always
  retains verified backups. Both interfaces skip signed originals.

## Backups

Keep your usual backups. A backup also protects you from disk failure and
from mistakes in other tools.
