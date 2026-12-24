# ADR 0002: GPUI distribution: gpui-kit 1.1.0, pinned

Status: Accepted (Gate A)

## Context

GPUI is the required UI foundation. It is pre-1.0 and comes in several
distributions: the crates in the Zed repository, `gpui-kit`, and forks. The
repository rule (AGENTS.md) is to use exactly one distribution, pinned. The
license closure must stay permissive: GPUI crates are Apache-2.0, but the Zed
application itself is GPL and must not be pulled in.

## Decision

Use `gpui-kit = "=1.1.0"` as the only GPUI dependency. It re-exports
`gpui` 0.3.0 and `gpui_platform` 0.3.0 (the Zed GPUI crates on crates.io),
`gpui-base` 1.1.0 and `gpui-component` 1.1.0 widgets (buttons, switches,
tooltips, theme). Upgraded from 0.13.0 on 2026-12-16 with no source changes;
the checks below were re-run against 1.0.0. Upgraded to 1.1.0 on 2026-12-24,
also with no source changes: lints, tests and `cargo deny` were re-run on
Windows; the manual window check was not.

Verified at adoption:

- `cargo deny check licenses` passes with the policy in `deny.toml`. Every
  `gpui-*` crate is Apache-2.0, and no Zed application crate is in the graph.
- APIs used were checked against the pinned version's docs: `application()`,
  `open_window`, `ExternalPaths` drag and drop, `prompt_for_paths`,
  `observe_window_appearance`, `uniform_list` and `Theme::change`.
- The desktop app builds and runs on Windows 11 x64. A window opened with the
  system theme and locale (manual check, see [TESTING.md](../TESTING.md)).

## Consequences

- Dependabot ignores `gpui-kit`. Upgrades need a manual API and license review.
- `gpui-kit` brings a large transitive graph (wgpu, accesskit, text stacks).
  Linux system libraries are needed to build the desktop crate on Linux; CI
  excludes it there for now.
- If gpui-kit becomes unsuitable, the alternative is a pinned revision of the
  Zed GPUI crates, adopted through a new ADR.
