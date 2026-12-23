#Requires -Version 7
<#
.SYNOPSIS
  Print the CHANGELOG.md section of one version (the GitHub release notes),
  with wrapped lines joined.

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
# GitHub shows every newline in release notes as a line break, so join the
# wrapped lines of each paragraph and list item. Code blocks, headings, quotes,
# tables and hard breaks (two trailing spaces or a backslash) stay as they are.
$lines = [System.Collections.Generic.List[string]]::new()
$inCode = $false
$canJoin = $false
foreach ($line in $notes -split '\r?\n') {
    $isFence = $line -match '^\s*(```|~~~)'
    $startsBlock = $line -match '^\s*([-*+]\s|\d+[.)]\s|#{1,6}\s|>|\||<)'
    if ($canJoin -and -not $isFence -and -not $startsBlock -and $line.Trim()) {
        $lines[$lines.Count - 1] += ' ' + $line.TrimStart()
    } else {
        $lines.Add($line)
    }
    if ($isFence) { $inCode = -not $inCode }
    $canJoin = -not $inCode -and -not $isFence -and $line.Trim() -and
        $line -notmatch '^\s*(#{1,6}\s|>|\||<)|(  |\\)$'
}
$lines -join "`n"
