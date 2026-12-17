# ADR 0006: MCP server: official Rust SDK, stdio only, deny by default

Status: Accepted (Gate A, read-only scope)

## Context

Agents should be able to use the engine locally. The server runs with the
user's file-system rights, so a misconfigured agent must not be able to read
or write arbitrary paths. Gate A only has to prove transport feasibility and
must not expose unvalidated operations.

## Decision

- Use the official Rust MCP SDK, `rmcp` 3.13 (features `server`, `macros`
  and `transport-io`), and serve over **stdio only**. No network
  listener exists in the build.
- The headless server lives in `svelpix-mcp` and is started by
  `svelpix mcp serve --stdio`. It has no GUI or GPU dependency.
- Read access is denied unless granted with `--allow-read DIR` (repeatable).
  Grants and requested paths are canonicalized; relative paths resolve against
  the first grant; a request is allowed only if its canonical path is inside a
  canonical grant. This blocks `..` and link escapes.
- Tools in Gate A: `get_capabilities` and `inspect_image`, both annotated
  read-only. Inputs use `deny_unknown_fields`. `inspect_image` returns presence
  flags and structure, never pixel data or metadata contents.
- `--allow-write` grants output folders for the job tools added in Gate B
  ([ADR 0009](0009-mcp-jobs.md)).

## Evidence

The `svelpix-cli` integration test drives a real stdio session against the built
binary: `initialize` (protocol version 2025-06-18), `tools/list` (2 tools),
`tools/call inspect_image` with structured content, a `PATH_NOT_ALLOWED` denial
for an escaping path, and a clean exit on EOF.

## Consequences

- Optimization through MCP (jobs, cancellation, shared writer) is Gate B work
  and needs its own permission checks and tests.
- Server identity (name and title) comes from the identity manifest. Tool
  names are invariant contracts.
