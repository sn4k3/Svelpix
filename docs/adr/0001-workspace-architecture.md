# ADR 0001: Workspace layout: one engine, thin interfaces

Status: Accepted (Gate A)

## Context

The desktop app, the CLI and the MCP server must give the same results for the
same input and policy (acceptance test CLI-01). Container parsing and output
writing are where user data is at risk, so that logic must exist only once.

## Decision

A Cargo workspace (edition 2024, resolver 3) with these crates:

- `svelpix-container`: pure byte-level JPEG inventory and metadata splice. No
  codecs, no I/O.
- `svelpix-codecs`: decode, encode and metric behind small typed functions, so
  backends can be replaced (see ADR 0003).
- `svelpix-core`: identity, policy, inspection, capability decision, adaptive
  search and stable reason codes. Works on byte slices and does no file I/O.
- `svelpix-runtime`: file-system work: discovery, batch scheduling, the single
  output writer and settings storage.
- `svelpix-i18n`: catalogs and formatting. It does not depend on the engine.
- `svelpix-cli`, `svelpix-mcp`, `svelpix-desktop`: interfaces only.

Workspace lints deny `unsafe_code` and warn on `unwrap_used`.

## Consequences

- Engine tests run without a GPU or window system; Linux CI builds every crate
  except the desktop app.
- The interfaces cannot diverge on decisions. The CLI and desktop app both call
  `svelpix_runtime::run_batch`; the MCP server calls `svelpix_core::inspect`.
- Crate names start with the slug, so a rename means a migration (see
  [BRANDING.md](../BRANDING.md)).
