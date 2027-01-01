# AGENTS.md

Instructions for coding agents (Codex, Claude Code) working in this repository.

## Commands

- Check: `cargo check`
- Lint: `cargo clippy --workspace --all-targets -- -D warnings`
- Format check: `cargo fmt --all -- --check`
- Test: `cargo test --workspace`
- Branding: `./scripts/check-branding.ps1` (PowerShell 7)
- Licenses/advisories: `cargo deny check`

Native builds need CMake and NASM on `PATH`. Windows builds also need LLVM `clang-cl`, `libclang` and Ninja for bundled libjxl. Put the MSVC linker ahead of GNU linker tools on `PATH`.

## Running a built program

- Every run of `svelpix`, `svelpix mcp serve` or `svelpix-desktop` from a build, by an agent or a script, sets `SVELPIX_CONFIG_DIR` to a scratch folder. It moves settings, history, backup records, backups and the desktop queue, and gives the app an instance of its own instead of handing files to the one already running.
- It does not move the Explorer menu, the sign-in entry, the user `PATH` or the installation an update changes: leave those alone.

## GPUI rules

- Never mix GPUI distributions (official `gpui`, `gpui-kit`, forks such as `gpui-ce` or `gpui-box`). Use exactly one, with a pinned version.
- GPUI is pre-1.0 and its API changes between releases. Look up the documentation for the pinned version through the `rustdoc` MCP server instead of relying on memory.
- This workspace uses `gpui-kit = "=1.1.0"` only (see `docs/adr/0002-gpui-distribution.md`).

## Architecture

| Crate | Role | May depend on |
| --- | --- | --- |
| `svelpix-container` | JPEG marker inventory, HDR/motion signals, metadata splice | — |
| `svelpix-codecs` | Image decoding, encoding and SSIMULACRA2 | syscodec |
| `svelpix-syscodec` | Safe, in-memory access to operating-system codecs | — |
| `svelpix-core` | Identity, policy, inspection, adaptive search, reason codes | container, codecs |
| `svelpix-runtime` | Discovery, batch, writer, settings | core, codecs |
| `svelpix-i18n` | Fluent catalogs, negotiation, formatting | — (product name passed in) |
| `svelpix-update` | GitHub release check, verified download, install per package kind | core |
| `svelpix-shell` | Windows Explorer menu (the DLL Explorer loads, its data types and registration) and the taskbar button | — |
| `svelpix-cli` / `svelpix-mcp` / `svelpix-desktop` | Interfaces | everything above |

Core crates never depend on GUI, CLI or MCP crates. All interfaces call the same engine.

## Safety invariants

- Never modify, move or delete an original. Every write goes through `svelpix_runtime::writer::write_output` (temporary file in the destination, verify, no-clobber commit).
- Unsupported or unsafe input (HDR gain map, motion photo, unknown trailing data, unusual metadata layout, unsupported JPEG variant) is skipped with a `ReasonCode`. Never add a silent fallback that weakens this.
- Changes to container parsing, metadata or skip rules need regression tests.
- No panics on untrusted input; `unsafe` is denied outside the system codec modules in `svelpix-syscodec` (WIC on Windows, ImageIO on macOS, libheif on Linux), the libwebp animation encoder module in `svelpix-codecs` (`lossless::animation::libwebp`), the CPU dispatch of its metric (`metric::kernels`) and the COM and window modules of `svelpix-shell` (`extension`, `registration`, `taskbar`). Every unsafe block there needs a safety comment ([ADR 0017](docs/adr/0017-system-codecs-unsafe-exception.md), [ADR 0019](docs/adr/0019-explorer-context-menu.md), [ADR 0026](docs/adr/0026-taskbar-button.md)).

## Contracts (stable, independent of branding and language)

- `ReasonCode` strings (`SCREAMING_SNAKE_CASE`), JSON field names and `RESULT_SCHEMA_VERSION` are machine contracts. Changing them is a breaking change.
- MCP tool names (`get_capabilities`, `inspect_image`, `plan_optimization`, `optimize_images`, `validate_image`, `export_images`, `get_job_status`, `get_job_results`, `cancel_job`) and schemas are contracts. New tools need typed schemas, permission checks, docs (`docs/MCP.md`) and tests.
- Settings schema: `SETTINGS_SCHEMA_VERSION`, storage key `svelpix` (not the display name).

## Localization

- Every user-visible string uses a Fluent key in **all** shipped locales (`en`, `pt-PT`, `pt-BR`, `es`, `fr`, `de`, `it`, `nl`, `ja`, `ko`, `zh-Hans`, `zh-Hant`) under `crates/svelpix-i18n/locales/`.
- Use `{ $app }` for the product name. Never put the display name in a message or a key.
- Localized output never changes numbers, decisions or machine-readable fields.

## Identity

Product name, slug and tagline come from `branding.toml` via `svelpix_core::identity`. Do not hard-code them. The project name is adopted and cleared by the owner. Do not register, publish or claim names, domains or packages.

## Working rules

- Do not commit, push, publish or upgrade dependencies unless asked.
- Scratch files and images go in a temp folder, never in the repository.
- Report test results as they are; never claim an unverified pass.
