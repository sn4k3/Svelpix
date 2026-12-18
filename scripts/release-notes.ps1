#Requires -Version 7
<#
.SYNOPSIS
  Print the CHANGELOG.md section of one version (the GitHub release notes).

.EXAMPLE
  ./scripts/release-notes.ps1 -Version 0.1.0 > notes.md
#>
param(
    [Parameter(Mandatory)]
    [string] $Version
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$changelog = Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot '..' 'CHANGELOG.md')
# From "## [x.y.z] - date" to the next version heading or the link references.
$pattern = "(?s)\n## \[$([regex]::Escape($Version))\][^\n]*\n(.*?)(?=\n## \[|\n\[[^\]]+\]: |\z)"
$notes = [regex]::Match($changelog, $pattern).Groups[1].Value.Trim()
if (-not $notes) { throw "CHANGELOG.md has no section for $Version" }
$notes
