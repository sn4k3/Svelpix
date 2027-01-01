#Requires -Version 7
<#
.SYNOPSIS
  Write the WinGet manifests (schema 1.12.0) for a published release.

.DESCRIPTION
  Reads the MSIs of a release from -InstallerDir (downloaded from the GitHub
  release, so the hashes match what users download), takes each file's
  SHA-256 and MSI ProductCode and UpgradeCode, and writes the three-file manifest
  (version, defaultLocale, installer) into
  <OutDir>/manifests/<first letter>/<Publisher>/<Name>/<version>/, the layout
  of microsoft/winget-pkgs. Installer URLs point at the GitHub release
  <repository_url>/releases/download/<Tag>/<file>, so the repository and the
  release must be public before the manifests are submitted.

  Identity (package id, publisher, author, name, URLs) comes from
  branding.toml; the release date and notes from the version's section in
  CHANGELOG.md. The descriptions and tags are written here: update them when the
  formats or features change. Nothing is submitted here: the winget workflow
  does that with wingetcreate.

.EXAMPLE
  ./scripts/winget-manifest.ps1 -Version 0.1.0 -InstallerDir $env:TEMP\release -OutDir $env:TEMP\winget
#>
param(
    [Parameter(Mandatory)] [string] $Version,
    # Release tag of the installers. Default: v<Version>.
    [string] $Tag,
    # Folder with <slug>-<version>-windows-<arch>.msi (x64 required, arm64 optional).
    [Parameter(Mandatory)] [string] $InstallerDir,
    [string] $OutDir = (Join-Path $PSScriptRoot '..' 'dist' 'winget')
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if (-not $Tag) { $Tag = "v$Version" }
if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw "WinGet needs a numeric x.y.z version, got '$Version'" }

function Get-TomlString([string] $Path, [string] $Section, [string] $Key) {
    $current = ''
    foreach ($line in Get-Content -LiteralPath $Path) {
        $t = $line.Trim()
        if ($t -match '^\[([^\]]+)\]$') { $current = $Matches[1]; continue }
        if ($current -eq $Section -and $t -match "^$([regex]::Escape($Key))\s*=\s*`"(.*)`"") { return $Matches[1] }
    }
    throw "${Path}: missing $Section.$Key"
}

function Get-MsiProperty([string] $Path, [string] $Name) {
    $installer = New-Object -ComObject WindowsInstaller.Installer
    $db = $installer.OpenDatabase($Path, 0)
    $view = $db.OpenView("SELECT Value FROM Property WHERE Property='$Name'")
    try {
        $null = $view.Execute()
        $record = $view.Fetch()
        if (-not $record) { throw "${Path}: no $Name property" }
        $value = [string] $record.StringData(1)
    }
    finally {
        $null = $view.Close()
        $null = [Runtime.InteropServices.Marshal]::ReleaseComObject($view)
        $null = [Runtime.InteropServices.Marshal]::ReleaseComObject($db)
    }
    return $value
}

# YAML scalar in single quotes (no escapes other than doubled quotes).
function Q([string] $s) { "'" + $s.Replace("'", "''") + "'" }

$branding = Join-Path $root 'branding.toml'
$id = Get-TomlString $branding 'distribution' 'winget_id'
$slug = Get-TomlString $branding 'identity' 'slug'
$name = Get-TomlString $branding 'identity' 'display_name'
$publisher = Get-TomlString $branding 'distribution' 'publisher'
$repo = (Get-TomlString $branding 'distribution' 'repository_url').TrimEnd('/')
if ($id -notmatch '^[^.\s]+(\.[^.\s]+)+$') { throw "invalid winget_id '$id'" }
$author = Get-TomlString $branding 'distribution' 'author'

# Release date and summary: the heading of this version in CHANGELOG.md and the
# paragraph under it.
$changelog = Get-Content -LiteralPath (Join-Path $root 'CHANGELOG.md') -Raw
$heading = "(?m)^## \[$([regex]::Escape($Version))\] - (\d{4}-\d{2}-\d{2})\s*\n((?:(?!##).*\n)+)"
if ($changelog -notmatch $heading) { throw "CHANGELOG.md: no dated section for $Version" }
$releaseDate = $Matches[1]
$releaseNotes = ($Matches[2] -replace '\s+', ' ').Trim()
if (-not $releaseNotes) { throw "CHANGELOG.md: no summary paragraph for $Version" }

$installers = foreach ($arch in 'x64', 'arm64') {
    $file = "$slug-$Version-windows-$arch.msi"
    $path = Join-Path $InstallerDir $file
    if (-not (Test-Path -LiteralPath $path)) {
        if ($arch -eq 'x64') { throw "missing $path" }
        continue
    }
    $path = (Resolve-Path -LiteralPath $path).Path
    $msiVersion = Get-MsiProperty $path 'ProductVersion'
    if ($msiVersion -ne $Version) { throw "${file}: ProductVersion $msiVersion, expected $Version" }
    [ordered]@{
        Architecture = $arch
        Url          = "$repo/releases/download/$Tag/$file"
        Sha256       = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToUpperInvariant()
        ProductCode  = Get-MsiProperty $path 'ProductCode'
        UpgradeCode  = Get-MsiProperty $path 'UpgradeCode'
    }
}

$parts = $id.Split('.')
$dir = Join-Path $OutDir 'manifests' $parts[0].Substring(0, 1).ToLowerInvariant() @parts $Version
New-Item -ItemType Directory -Force $dir | Out-Null
$schema = '1.12.0'
$header = "# Created by scripts/winget-manifest.ps1`n# yaml-language-server: `$schema=https://aka.ms/winget-manifest"

$versionYaml = @"
$header.version.$schema.schema.json
PackageIdentifier: $id
PackageVersion: $Version
DefaultLocale: en-US
ManifestType: version
ManifestVersion: $schema
"@

$localeYaml = @"
$header.defaultLocale.$schema.schema.json
PackageIdentifier: $id
PackageVersion: $Version
PackageLocale: en-US
Publisher: $(Q $publisher)
PublisherUrl: $($repo -replace '/[^/]+$')
PublisherSupportUrl: $repo/issues
PrivacyUrl: $repo/blob/main/docs/PRIVACY.md
Author: $(Q $author)
PackageName: $(Q $name)
PackageUrl: $repo
License: Apache-2.0
LicenseUrl: $repo/blob/$Tag/LICENSE
Copyright: $(Q "Copyright $publisher")
ShortDescription: 'Offline image optimizer and converter: smaller files, the same picture, originals untouched. Desktop app, CLI and MCP server.'
Description: |-
  $name is an open-source, offline image optimizer and converter. Drop images or folders onto it to make them smaller or to convert them to another format. Originals are not modified unless you choose to replace them: copies are saved next to each image or in a folder you choose.

  It optimizes JPEG, PNG, APNG, GIF, WebP, TIFF, AVIF, JPEG XL, SVG, ICO, ICNS and, with the system codecs, HEIC. It converts those, BMP, TGA, QOI and Netpbm to JPEG, PNG, WebP, AVIF, JPEG XL, HEIC, GIF, TIFF, BMP, ICO or ICNS.

  - Lossless paths preserve every pixel. Lossy profiles measure perceptual quality (SSIMULACRA2) before accepting a smaller file.
  - Supported Ultra HDR JPEGs and motion photos keep their gain map and video. Unsupported variants are skipped, with the reason shown.
  - Desktop app, command line tool and a local MCP server for AI agents.
  - Format comparison, watched folders, tray icon, File Explorer right-click menu, local history and backups.
  - 12 languages. No account and no telemetry. The only network request of the desktop app is an update check you can turn off.
Moniker: $slug
Tags:
- avif
- compression
- gif
- hdr
- heic
- ico
- image-converter
- image-optimizer
- jpeg
- jpeg-xl
- lossless-compression
- mcp-server
- png
- svg
- tiff
- webp
ReleaseNotes: |-
  $releaseNotes
ReleaseNotesUrl: $repo/releases/tag/$Tag
InstallationNotes: Open a new terminal to use the $slug command.
Documentations:
- DocumentLabel: User guide
  DocumentUrl: $repo/blob/$Tag/docs/USER_GUIDE.md
- DocumentLabel: Command line
  DocumentUrl: $repo/blob/$Tag/docs/CLI.md
- DocumentLabel: MCP server
  DocumentUrl: $repo/blob/$Tag/docs/MCP.md
ManifestType: defaultLocale
ManifestVersion: $schema
"@

$installerYaml = @"
$header.installer.$schema.schema.json
PackageIdentifier: $id
PackageVersion: $Version
InstallerType: wix
Scope: user
InstallModes:
- silent
- silentWithProgress
UpgradeBehavior: install
Commands:
- $slug
ReleaseDate: $releaseDate
InstallationMetadata:
  DefaultInstallLocation: '%LocalAppData%\Programs\$slug'
Installers:
$(($installers | ForEach-Object {
@"
- Architecture: $($_.Architecture)
  InstallerUrl: $($_.Url)
  InstallerSha256: $($_.Sha256)
  ProductCode: $(Q $_.ProductCode)
  AppsAndFeaturesEntries:
  - UpgradeCode: $(Q $_.UpgradeCode)
"@
}) -join "`n")
ManifestType: installer
ManifestVersion: $schema
"@

$files = @{
    "$id.yaml"                  = $versionYaml
    "$id.locale.en-US.yaml"     = $localeYaml
    "$id.installer.yaml"        = $installerYaml
}
foreach ($f in $files.GetEnumerator()) {
    [IO.File]::WriteAllText((Join-Path $dir $f.Key), ($f.Value -replace "`r`n", "`n") + "`n")
}
Write-Host "winget manifests: $dir ($(@($installers).Count) installer(s): $(($installers | ForEach-Object Architecture) -join ', '))"
# For the workflow: the folder to submit.
if ($env:GITHUB_OUTPUT) { "manifest_dir=$dir" | Out-File -Append -Encoding utf8 $env:GITHUB_OUTPUT }
