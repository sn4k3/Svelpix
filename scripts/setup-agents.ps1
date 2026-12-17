# One-time, per-clone agent setup. Project scope only; changes nothing global.
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

function Invoke-Checked {
    param([string]$Exe, [string[]]$Arguments)
    & $Exe @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Exe $($Arguments -join ' ') failed with exit code $LASTEXITCODE" }
}

# Installs the toolchain and components pinned in rust-toolchain.toml.
Invoke-Checked rustup @('show')

# Claude Code plugins declared in .claude/settings.json.
Invoke-Checked claude @('plugin', 'install', 'rust-analyzer-lsp@claude-plugins-official', '--scope', 'project')
Invoke-Checked claude @('plugin', 'install', 'gpui-kit@gpui-kit', '--scope', 'project')
