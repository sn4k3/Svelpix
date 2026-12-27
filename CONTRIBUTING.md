# Contributing

Thanks for your interest in Svelpix. This guide covers
setup, the development workflow and the rules that keep users' photos safe.

## Licensing of contributions

Svelpix is licensed under the [Apache License 2.0](LICENSE). There is no CLA.
Contributions follow the *inbound = outbound* rule of section 5 of the license:
unless you state otherwise, anything you submit is licensed under Apache-2.0.
Only submit work you have the right to license. Do not copy code, images or
assets from other projects unless their license allows it, and record them in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Setup

Prerequisites (verified on Windows 11 x64): `rustup`, Visual Studio 2022 Build
Tools (C++ workload), CMake and NASM. See [docs/BUILDING.md](docs/BUILDING.md).

```powershell
cargo build
cargo run -p svelpix-desktop          # desktop app
cargo run -p svelpix-cli -- --help    # CLI
```

On Windows, run `cargo build` first: `cargo run -p svelpix-desktop` alone does
not put `svelpix_shell.dll` (the Explorer menu) next to the app.

## Before you open a pull request

Run the same checks as CI:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
./scripts/check-branding.ps1
cargo deny check                    # if you changed dependencies
```

Workflow: create a branch from `main`, keep changes focused, fill in the pull
request template and link the issue if there is one. `main` accepts
changes through pull requests, and the `Spelling` and `CI result` checks must
pass.

## Coding standards

- Idiomatic Rust, small modules, documented invariants. `unsafe` is denied
  workspace-wide except in the modules [ADR 0017](docs/adr/0017-system-codecs-unsafe-exception.md)
  and [ADR 0019](docs/adr/0019-explorer-context-menu.md) list.
- No panics on untrusted input: parsers and codecs return errors.
- One engine for every interface. The core crates must not depend on the GUI,
  CLI or MCP crates.
- Record significant decisions as ADRs in [docs/adr/](docs/adr/).

## Safety rules (non-negotiable)

- Never modify an original file. All output goes through
  `svelpix_runtime::writer`.
- Any change to container parsing, metadata, HDR or motion handling needs
  regression tests, including the skip cases.
- When a file cannot be handled safely, skip it with a reason code. Never fall
  back silently to a weaker policy.

## Test images and HDR fixtures

- Do not commit private photographs. Tests generate their images in code (see
  [docs/TESTING.md](docs/TESTING.md)).
- A real device sample (for example an Ultra HDR photo) can be committed only
  if you own it or its license allows redistribution, it has no personal
  metadata, and its provenance is recorded in `tests/fixtures/README.md`.
- Keep private samples in `tests/private/`, which Git ignores.

## Localization

User-visible strings live in Fluent catalogs under
`crates/svelpix-i18n/locales/<locale>/`. Add every new key to **all** shipped
locales and refer to the product name as `{ $app }`, never as a literal. See
[docs/LOCALIZATION.md](docs/LOCALIZATION.md) to add a language.

## Security issues

Do not report vulnerabilities in public issues. See [SECURITY.md](SECURITY.md).

## Agent setup

This repository ships project-scoped configuration for Claude Code and Codex:

| File | Purpose |
| --- | --- |
| `rust-toolchain.toml` | Rust toolchain plus `rust-analyzer`, `clippy`, `rustfmt` |
| `AGENTS.md` / `CLAUDE.md` | Shared agent instructions (`CLAUDE.md` imports `AGENTS.md`) |
| `.claude/settings.json` | Claude Code plugins: `rust-analyzer-lsp`, `gpui-kit` |
| `.mcp.json` | `rustdoc` MCP server for Claude Code |
| `.codex/config.toml` | `rustdoc` MCP server for Codex |
| `.claude/skills/`, `.agents/skills/` | Skills for Claude Code and Codex |

Prerequisites: `rustup`, Node.js (`npx`), the Claude Code CLI (`claude`) and/or the Codex CLI (`codex`).

### 1. Run the setup script once per clone

```powershell
# Windows (PowerShell 7)
./scripts/setup-agents.ps1
```

```bash
# macOS / Linux / Git Bash
./scripts/setup-agents.sh
```

The script runs `rustup show`, which installs the pinned toolchain components. It also installs the two Claude Code plugins at project scope. It changes nothing in your global configuration.

### 2. Trust the project

- **Claude Code:** start `claude` in the repository root and accept the folder trust prompt. In the first session, approve the `rustdoc` server from `.mcp.json` when asked (or later via `/mcp`). Confirm with `claude plugin list` and `claude mcp list`.
- **Codex:** Codex only loads `.codex/config.toml` for trusted projects. Start `codex` in the repository root and choose to trust the folder when prompted. Confirm with `codex mcp list`.

Per-user overrides go in `.claude/settings.local.json`, which is git-ignored.
