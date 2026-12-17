#!/usr/bin/env bash
# One-time, per-clone agent setup. Project scope only; changes nothing global.
set -euo pipefail
cd "$(dirname "$0")/.."

# Installs the toolchain and components pinned in rust-toolchain.toml.
rustup show

# Claude Code plugins declared in .claude/settings.json.
claude plugin install rust-analyzer-lsp@claude-plugins-official --scope project
claude plugin install gpui-kit@gpui-kit --scope project
