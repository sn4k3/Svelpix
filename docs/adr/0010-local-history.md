# ADR 0010: Local history in SQLite

Status: Accepted (Gate B)

## Context

The specification asks for local history (fingerprints, paths, codec and
profile revisions, metrics, timestamps, validation evidence, skip reasons)
with retention, privacy mode and purge, and for protection against
"endlessly recompressing" outputs. The desktop app, the CLI and the MCP
server are separate processes that may run at the same time, so the store
needs a safe concurrency model. It must never hold image contents and must
not be required for optimization to work.

## Decision

- Store history in SQLite (`rusqlite` 0.44 with the bundled SQLite 3.55.0
  amalgamation, statically linked) at `history.sqlite3` next to
  `settings.toml` (`%APPDATA%\svelpix\` or `SVELPIX_CONFIG_DIR`).
- One table, `files`, one row per processed file. Schema version in
  `PRAGMA user_version` (currently 1). A database with a newer version is
  refused, not modified.
- The nullable `format` and `output_format` columns store source and export
  target format IDs. They are added in place under schema version 1 so older
  clients can still open the database. Existing exports get an output format
  where the output filename suffix identifies it unambiguously. Rows without
  sufficient path information retain a null output format.
- Concurrency: SQLite's own locking, WAL journal mode when available and a
  5 s busy timeout. Each batch writes its rows in one transaction after the
  batch ends.
- Dry runs are not recorded. Privacy mode stores fingerprints and results but
  no paths and no detail text (details can contain paths).
- Deduplication: before a batch, the BLAKE3 hashes of every output recorded as
  written are loaded. A source whose hash matches is skipped with the new
  reason code `ALREADY_OPTIMIZED`. The match is on content, never on file
  name or on an estimated quality.
- History is advisory. If it cannot be opened or written, the batch runs
  anyway and the problem is reported (stderr in the CLI, a notice in the
  app, ignored in MCP jobs).
- Settings gain `[history] enabled = true, privacy_mode = false,
  retention_days = 365` (`0` keeps entries forever). Pruning runs after each
  recorded batch. `svelpix history clear` deletes every entry and compacts the
  file. The schema version of the settings file is unchanged: missing keys
  take their defaults.

## Alternatives considered

- JSON Lines file: simple, but concurrent appends from several processes are
  not safe without extra locking, and pruning means rewriting the file.
- One database per interface: avoids sharing but defeats deduplication across
  the app, CLI and MCP.

## Consequences

- One more C dependency (SQLite, public domain) compiled with the platform C
  compiler, as libjpeg-turbo already is. `cargo deny check` passes.
- History is not the operation journal needed for in-place replacement. That
  journal will be a separate store so clearing history cannot affect crash
  recovery.
- Only outputs written by this app after this change are recognized. Outputs
  of other tools, or of runs with history turned off, are optimized normally
  (and usually skipped for insufficient savings).

## Verification

- Unit tests (`svelpix-runtime/src/history.rs`): recording, dry-run exclusion,
  statistics, known outputs, privacy mode, retention pruning, clear,
  persistence across reopen, refusal of a newer schema.
- Integration test (`svelpix-runtime/tests/batch.rs`): an output fed back in is
  skipped with `ALREADY_OPTIMIZED`.
- CLI test (`svelpix-cli/tests/cli.rs`): dedupe across two runs, `--no-history`,
  `history stats --json`, `history list`, `history clear`. All CLI tests use
  an isolated `SVELPIX_CONFIG_DIR`.
