#Requires -Version 7.0
<#
.SYNOPSIS
    Validates that repository identity stays consistent with branding.toml.

.DESCRIPTION
    Checks:
      * branding.toml has the required identity fields.
      * Every workspace crate is named "<slug>-*" (Cargo names cannot change at runtime).
      * The CLI binary is named after the slug.
      * Localization catalogs never hard-code the display name (they must use { $app }).
      * Localization message IDs never contain the display name or slug.
    With -RequirePublicRelease, also fails unless the identity is final and cleared.
    The release workflow uses that switch to block publication.

.EXAMPLE
    ./scripts/check-branding.ps1
    ./scripts/check-branding.ps1 -RequirePublicRelease
#>
[CmdletBinding()]
param(
    [switch] $RequirePublicRelease
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$failures = [System.Collections.Generic.List[string]]::new()

function Get-TomlValue([string[]] $Lines, [string] $Section, [string] $Key) {
    $current = ''
    foreach ($line in $Lines) {
        $trimmed = $line.Trim()
        if ($trimmed -match '^\[\[?([^\[\]]+)\]\]?$') { $current = $Matches[1]; continue }
        if ($current -ne $Section) { continue }
        if ($trimmed -match "^$([regex]::Escape($Key))\s*=\s*(.+?)\s*(#.*)?$") {
            $raw = $Matches[1]
            if ($raw -match '^"(.*)"$') { return $Matches[1] }
            return $raw
        }
    }
    return $null
}

$manifest = Get-Content -LiteralPath (Join-Path $root 'branding.toml')
$displayName = Get-TomlValue $manifest 'identity' 'display_name'
$slug = Get-TomlValue $manifest 'identity' 'slug'
$provisional = Get-TomlValue $manifest 'identity' 'provisional'
$cleared = Get-TomlValue $manifest 'identity' 'public_name_cleared'

foreach ($pair in @(@('display_name', $displayName), @('slug', $slug),
                    @('provisional', $provisional), @('public_name_cleared', $cleared))) {
    if ([string]::IsNullOrWhiteSpace($pair[1])) { $failures.Add("branding.toml: missing identity.$($pair[0])") }
}
if ($slug -and $slug -notmatch '^[a-z][a-z0-9-]*$') {
    $failures.Add("branding.toml: slug '$slug' must be lowercase ASCII")
}

if ($slug) {
    # Cargo package names
    Get-ChildItem -LiteralPath (Join-Path $root 'crates') -Directory | ForEach-Object {
        $cargo = Join-Path $_.FullName 'Cargo.toml'
        if (-not (Test-Path -LiteralPath $cargo)) { return }
        $name = Get-TomlValue (Get-Content -LiteralPath $cargo) 'package' 'name'
        if ($name -notlike "$slug-*") { $failures.Add("$($_.Name)/Cargo.toml: package '$name' must start with '$slug-'") }
    }

    # CLI binary name
    $cliCargo = Get-Content -LiteralPath (Join-Path $root "crates/$slug-cli/Cargo.toml") -ErrorAction SilentlyContinue
    $binName = if ($cliCargo) { Get-TomlValue $cliCargo 'bin' 'name' }
    if ($binName -ne $slug) { $failures.Add("CLI binary name '$binName' must equal slug '$slug'") }
}

if ($displayName) {
    $locales = Join-Path $root "crates/$slug-i18n/locales"
    Get-ChildItem -LiteralPath $locales -Recurse -Filter '*.ftl' | ForEach-Object {
        $rel = [System.IO.Path]::GetRelativePath($root, $_.FullName)
        $n = 0
        foreach ($line in Get-Content -LiteralPath $_.FullName) {
            $n++
            if ($line.TrimStart().StartsWith('#')) { continue }
            if ($line -cmatch "\b$([regex]::Escape($displayName))\b") {
                $failures.Add("${rel}:${n}: literal display name; use { `$app } instead")
            }
            if ($line -match '^([A-Za-z0-9_-]+)\s*=' -and $Matches[1] -match [regex]::Escape($slug)) {
                $failures.Add("${rel}:${n}: message ID '$($Matches[1])' contains the slug")
            }
        }
    }
}

# Standalone install/uninstall scripts are fetched on their own, so they carry
# copies of the identity; they must match the manifest.
$repositoryUrl = Get-TomlValue $manifest 'distribution' 'repository_url'
$expected = @{
    Repository = if ($repositoryUrl -match '^https://github\.com/([^/]+/[^/]+?)/?$') { $Matches[1] } else { $null }
    ApplicationName = $displayName
    ApplicationSlug = $slug
    WinGetPackageId = Get-TomlValue $manifest 'distribution' 'winget_id'
    ApplicationId = Get-TomlValue $manifest 'distribution' 'app_id'
}
foreach ($script in 'install.ps1', 'uninstall.ps1', 'install.sh', 'uninstall.sh') {
    $file = Join-Path $root "scripts/$script"
    if (-not (Test-Path -LiteralPath $file)) { $failures.Add("scripts/${script}: missing"); continue }
    $text = Get-Content -Raw -LiteralPath $file
    foreach ($key in $expected.Keys) {
        # PowerShell: $Key = 'value'; shell: KEY='value' (snake case).
        $shellKey = ($key -creplace '(?<=[a-z])(?=[A-Z])', '_').ToUpperInvariant()
        $pattern = "(?m)^\s*(\`$$key\s*=|$shellKey=)\s*'([^']*)'"
        foreach ($m in [regex]::Matches($text, $pattern)) {
            if ($m.Groups[2].Value -cne $expected[$key]) {
                $failures.Add("scripts/${script}: $key is '$($m.Groups[2].Value)', branding.toml says '$($expected[$key])'")
            }
        }
    }
}
if ($RequirePublicRelease) {
    if ($provisional -ne 'false') { $failures.Add('Public release blocked: identity.provisional is not false (owner must approve the final name).') }
    if ($cleared -ne 'true') { $failures.Add('Public release blocked: identity.public_name_cleared is not true (naming clearance not verified).') }
}

if ($failures.Count -gt 0) {
    $failures | ForEach-Object { Write-Host "error: $_" }
    exit 1
}
Write-Host "branding: ok (display_name='$displayName', slug='$slug', provisional=$provisional, public_name_cleared=$cleared)"
