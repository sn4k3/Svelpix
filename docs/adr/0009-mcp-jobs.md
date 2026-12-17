# ADR 0009: MCP optimization jobs

Status: Accepted (Gate B)

## Context

Agents need to optimize folders, not just inspect files. Writes must use the
same engine, validation and writer as the GUI and CLI. They must stay
non-destructive, and they must not let a model widen its own access.

## Decision

- Optimization runs as **jobs** inside the server process: one
  `svelpix_runtime::run_batch` per job on a dedicated thread, with the same
  `BatchControl` (cancel) and `write_output` (no-clobber, verified) as the
  other interfaces.
- `optimize_images` needs a launch-time `--allow-write` grant for the output
  folder; inputs need `--allow-read`. Output folders that do not exist yet are
  resolved through their deepest existing ancestor, and the remaining
  components must be plain names.
- No destructive tool exists. Collisions always use rename (`" (n)"`).
- `plan_optimization` is a real dry run (candidates built and validated in
  memory), so planned savings are measured, not estimated.
- Submissions wait up to `wait_seconds` (≤ 120) and then return the job state.
  Status and paged results are queried by an opaque random ID (BLAKE3 over a
  counter, time, process ID and an address; 80 bits shown).
- Jobs are scoped to the server process, which equals one client connection.
  There is no cross-process job store, so cross-client access is impossible
  by construction. When the connection ends, jobs are cancelled and joined;
  nothing is resumed.
- Idempotency keys are scoped to the process, and the fingerprint is the
  serialized request.
- Limits: 64 paths per request, 10,000 discovered files per job, 2 running
  jobs, 32 retained jobs, 200 results per page.

## Consequences

- Concurrent writers (two servers, or the GUI and MCP) can target the same
  folder safely: the no-clobber commit makes the second writer take a
  ` (n)` name. There are no cross-process reservations or a shared journal
  yet; both arrive with in-place replacement.
- MCP progress notifications are not sent; clients poll `get_job_status`.
- Time stamps are ISO 8601 UTC with second precision, formatted without a date
  library.
