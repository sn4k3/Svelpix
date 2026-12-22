# ADR 0012: Transactional in-place replacement

Status: Accepted (Gate B), CLI only, explicit opt-in

## Context

Writing copies to a separate folder ([ADR 0007](0007-output-safety.md))
stays the default. The specification also asks for in-place replacement for
users who want it, with backups, a journal, crash recovery and
fault-injection tests **before** it is enabled. It must never delete the only
valid copy of an original, must avoid delete-then-rename, must refuse where
atomicity or rollback cannot be guaranteed, and must skip hard-linked
sources. MCP must never replace originals.

## Decision

- `svelpix_runtime::replace` implements the protocol. A SQLite journal
  (`journal.sqlite3` next to the settings, separate from the history so
  clearing history never affects recovery; WAL, `synchronous = FULL`) records
  each operation before anything is written: `prepared` → `backed_up` →
  `staged` → `committing` → `committed`, or `rolled_back`,
  `needs_attention`, `restored`.
- Checks before journaling: regular file, not read-only, exactly one hard
  link (`winapi-util` on Windows, `nlink` elsewhere), not on a network share
  (UNC after resolving), and output strictly smaller than the original.
  Refusals are skips with `UNSUPPORTED_OPERATION` or `INSUFFICIENT_SAVINGS`.
- Backup (on by default): the original is copied into
  `<settings folder>/backups/<entry>/<name>`, flushed and verified against
  the hash of the bytes that were optimized. Keeping backups out of the photo
  folders means later scans never pick them up. If the backup fails, nothing
  else happens.
- The output is staged in a temporary file in the source folder (same
  volume), flushed, re-read and verified, and given the original's
  modification and creation times. The caller's pre-commit check (source
  unchanged, not cancelled) runs, then `std::fs::rename` replaces the
  original (`MoveFileExW` with `MOVEFILE_REPLACE_EXISTING` on Windows,
  `rename(2)` plus a directory `fsync` on Unix). The file under the original
  name is re-read and must hash to the validated output.
- Settling (inline after errors, and by `recover` at the start of every
  in-place run and from `svelpix journal recover`) decides from the disk: the
  file under the original name hashes to the output (committed), to the
  original (rolled back; the now redundant backup is deleted), or to neither
  (`needs_attention` if the rename may have happened; every file is kept). A
  backup is deleted only when the original is verified intact under its own
  name. Temporary files are deleted only when recorded in the journal and
  carrying the `.svelpix-tmp-` prefix.
- `svelpix journal restore <id>` puts a verified backup back through the same
  staged rename, only while the file still holds the output that replaced it.
- Exposed only in the CLI: `optimize --replace --yes [--no-backup]`. The
  desktop app and MCP server do not offer it (MCP never will by default).

`ReplaceFileW` was investigated: it would carry over ACLs, alternate data
streams and other attributes, but it is only reachable through `unsafe` FFI
(the workspace denies `unsafe`) and its documented failure modes include
states where the original was moved aside under a backup name, which would
need its own recovery path. The rename keeps the protocol simple and
recoverable; the attribute loss is documented instead.

## Consequences

- Replaced files keep their content-relevant metadata (the JPEG metadata
  prefix is byte-identical) and their modification/creation times, but not
  explicit (non-inherited) ACLs or alternate data streams; the read-only
  attribute is never touched because read-only files are refused.
- The filesystem type is not detected (no safe std API). On FAT/exFAT the
  rename is not guaranteed atomic; the verified backup is the protection
  there, so keeping backups on is strongly recommended.
- Backups are kept until the user deletes them or runs
  `svelpix journal prune --older-than-days <n> --yes`, which deletes only
  backups of committed or restored entries that still hash to the recorded
  original (it settles unfinished entries first). Desktop users may set
  `backup_retention_days`; zero (the default) keeps backups forever. A
  positive value prunes at startup and after in-place batches using the same
  checks. Incomplete and recovery-pending entries remain untouched, and
  failures are logged without stopping the app or batch. Importing a
  settings file never turns retention on (it resets to zero).
- `FileResult` gained `replaced_original` and `backup_path` (additive JSON
  fields, omitted when unused).

## Verification

- Unit tests (`svelpix-runtime::replace`): successful replacement with a
  verified backup, preserved modification time and a working restore (only
  once); refusals for same-size output, read-only and hard-linked files with
  nothing journaled; pre-commit cancel rolls back and removes the backup and
  temporary file; a source changed meanwhile keeps the backup of what was
  optimized; a backup failure stops before anything is replaced; a locked
  original (Windows share mode) fails without damage; an indeterminate commit
  keeps every copy.
- Fault matrix (SAFE-01, SAFE-02): an injected I/O error and an injected
  crash at each of five steps (after prepare, after backup, after staging,
  before rename, after rename), with and without backups (18 cases). After
  each, the file under the original name is the original or the validated
  output, a valid original exists, recovery settles the journal (committed
  only after the rename, rolled back otherwise), no temporary file is left,
  and a second recovery finds nothing.
- CLI integration test: `--replace` without `--yes` exits 2 and changes
  nothing; with `--yes` the file is replaced, the result reports
  `replaced_original` and a backup whose bytes equal the original,
  `journal list --json` shows `committed`, and `journal restore` brings the
  original back byte for byte (a second restore is refused).
- Manual run (Windows 11, NTFS, 2026-12-13): pt-PT output, refusal without
  `--yes`, replacement 116 KiB → 29.6 KiB with a backup, rerun skipped with
  `ALREADY_OPTIMIZED`, restore verified by SHA-256.
- Not tested on FAT/exFAT, network shares or with real power loss.

## Independent review (2026-12-14)

At the owner's request, a separate model (Codex, read-only, static review)
reviewed the design and code. Each finding was checked against the code
before acting on it.

Fixed, each with a regression test:

- **Concurrent runs.** A second `--replace` run started recovery, which could
  settle the first run's operation in flight and delete the backup it was
  about to rely on. `Journal::open` now holds an exclusive lock file
  (`journal.lock`) for the journal's lifetime, so replacement, recovery,
  restore and prune never run in two processes at once. The second process
  gets a clear "another in-place replacement or journal command is running"
  error.
- **Backup ownership.** Backups now go to a fresh folder per operation
  (`<id>-<random>`), created exclusively, and the copy uses `create_new`. A
  recreated journal that reuses ids can no longer overwrite an earlier
  backup. Rollback deletes a recorded backup only when it still hashes to
  the original. The journal and `SVELPIX_CONFIG_DIR` paths are made absolute,
  so recorded paths never depend on the working directory.
- **Prune.** A backup is deleted only while the photo still holds what the
  operation left there (the output, or the original after a restore). A
  photo deleted, edited or damaged later keeps its backup.
- **Backup store as a source.** An in-place run never discovers files in the
  journal folder (backups, journal, settings), even with `--no-backup`.
- **Link roots.** In an in-place run, a root that is itself a symbolic link
  or junction is no longer resolved, so it is reported as a skipped link
  instead of replacing the files it points to.
- **Restore.** The staged original is verified before the rename. The photo
  is checked again right before overwriting. A restore interrupted after
  the rename completes on the next attempt instead of being refused.
- **Backup durability.** On Unix the backup folder entries are synced
  (`sync_dir` is a no-op on Windows; see below).

Accepted and documented, not changed:

- A check-to-rename gap remains between the last source hash check and the
  rename (both for replacement and restore). The window is now a single
  hash and rename. Closing it fully needs OS-level write locks on a file
  that is about to be renamed over, which std does not offer.
- ACLs and alternate data streams are not carried over, and restore also
  writes only the main stream (see Consequences).
- Directory entries are not flushed on Windows (no safe std API). NTFS
  journals its metadata; FAT/exFAT remain the unprotected case, so backups
  should stay on there.
- After a non-committing failure, recovery deletes a temporary file that
  holds only output bytes. The original and its backup are kept, so nothing
  irreplaceable is lost.
