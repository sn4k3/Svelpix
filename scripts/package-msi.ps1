#Requires -Version 7
<#
.SYNOPSIS
  Build the unsigned per-user Windows installer (MSI).

.DESCRIPTION
  Stages the portable bundle with scripts/package-portable.ps1 (unless
  -StageDir is given), then builds installer/windows/Package.wxs with WiX
  (the `wix` .NET tool, v4 or later) into one MSI for every language: the
  installer has no dialogs, and the app picks its own language at run time.
  Writes <slug>-<version>-windows-<arch>.msi and a .sha256 file
  into -OutDir (-Arch x64 or arm64).

  Names and identifiers come from branding.toml and Cargo.toml. Nothing is
  signed and nothing is published. See docs/RELEASING.md.

.EXAMPLE
  ./scripts/package-msi.ps1 -OutDir $env:TEMP\svelpix-dist
#>
param(
    [string] $OutDir = (Join-Path $PSScriptRoot '..' 'dist'),
    [ValidateSet('x64', 'arm64')]
    [string] $Arch = 'x64',
    # An already staged portable folder (from package-portable.ps1, same -Arch).
    [string] $StageDir,
    # Version override for upgrade tests (numeric x.y.z only).
    [string] $Version,
    [string] $Wix = 'wix',
    # Passed to package-portable.ps1: run the release-mode tests before the build.
    [switch] $Test
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path

function Get-TomlString([string] $Path, [string] $Section, [string] $Key) {
    $current = ''
    foreach ($line in Get-Content -LiteralPath $Path) {
        $t = $line.Trim()
        if ($t -match '^\[([^\]]+)\]$') { $current = $Matches[1]; continue }
        if ($current -eq $Section -and $t -match "^$([regex]::Escape($Key))\s*=\s*`"(.*)`"") { return $Matches[1] }
    }
    throw "${Path}: missing $Section.$Key"
}

$branding = Join-Path $root 'branding.toml'
$slug = Get-TomlString $branding 'identity' 'slug'
$displayName = Get-TomlString $branding 'identity' 'display_name'
$label = Get-TomlString $branding 'identity' 'product_label'
$upgradeCode = Get-TomlString $branding 'distribution' 'installer_upgrade_code'
$cargoVersion = Get-TomlString (Join-Path $root 'Cargo.toml') 'workspace.package' 'version'
if (-not $Version) { $Version = $cargoVersion }
if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw "MSI needs a numeric x.y.z version, got '$Version'" }
if ($upgradeCode -notmatch '^[0-9A-Fa-f]{8}(-[0-9A-Fa-f]{4}){3}-[0-9A-Fa-f]{12}$') { throw 'invalid installer_upgrade_code' }
# The installer publisher comes from branding.toml [distribution] publisher;
# without one, the product name is shown instead.
$manufacturer = try { Get-TomlString $branding 'distribution' 'publisher' } catch { $displayName }
# Homepage and support links in Installed apps.
$homepage = Get-TomlString $branding 'distribution' 'repository_url'
if ($homepage -notmatch '^https://[^\s"]+$') { throw 'invalid repository_url' }

New-Item -ItemType Directory -Force $OutDir | Out-Null
$OutDir = (Resolve-Path $OutDir).Path
if (-not $StageDir) {
    & (Join-Path $PSScriptRoot 'package-portable.ps1') -OutDir $OutDir -Arch $Arch -Test:$Test
    $StageDir = Join-Path $OutDir "$slug-$cargoVersion-windows-$Arch"
}
$StageDir = (Resolve-Path $StageDir).Path

# Stable component GUIDs: UUID v5 (RFC 9562) in the upgrade-code namespace,
# keyed by slug and component id because the registry key paths contain the slug.
function New-UuidV5([string] $Namespace, [string] $Name) {
    $ns = [Guid]::Parse($Namespace).ToByteArray()
    # .NET stores the first three fields little-endian; RFC order is big-endian.
    [Array]::Reverse($ns, 0, 4); [Array]::Reverse($ns, 4, 2); [Array]::Reverse($ns, 6, 2)
    $bytes = $ns + [Text.Encoding]::UTF8.GetBytes($Name)
    $h = [Security.Cryptography.SHA1]::HashData([byte[]] $bytes)[0..15]
    $h[6] = ($h[6] -band 0x0F) -bor 0x50
    $h[8] = ($h[8] -band 0x3F) -bor 0x80
    [Array]::Reverse($h, 0, 4); [Array]::Reverse($h, 4, 2); [Array]::Reverse($h, 6, 2)
    ([Guid]::new([byte[]] $h)).ToString().ToUpperInvariant()
}
$componentGuids = foreach ($id in 'DesktopApp', 'Cli', 'Documents', 'StartMenuShortcut', 'UserPath', 'InstallerKey', 'ExplorerExtension', 'ExplorerMenuDefault') {
    '-d'; "Guid$id=$(New-UuidV5 $upgradeCode "component:${slug}:$id")"
}

$wxs = Join-Path $root 'installer/windows/Package.wxs'
$msi = Join-Path $OutDir "$slug-$Version-windows-$Arch.msi"
& $Wix build $wxs -arch $Arch -culture en-US `
    -loc (Join-Path $root 'installer/windows/en-US.wxl') `
    -d "DisplayName=$displayName" -d "Manufacturer=$manufacturer" -d "ProductLabel=$label" `
    -d "Slug=$slug" -d "Version=$Version" -d "UpgradeCode=$upgradeCode" -d "SourceDir=$StageDir" -d "Homepage=$homepage" @componentGuids `
    -o $msi
if ($LASTEXITCODE -ne 0) { throw "wix build failed ($LASTEXITCODE)" }
$hash = (Get-FileHash $msi -Algorithm SHA256).Hash.ToLower()
[IO.File]::WriteAllText("$msi.sha256", "$hash  $(Split-Path -Leaf $msi)`n")
Write-Host "msi: $msi ($([math]::Round((Get-Item $msi).Length / 1MB, 1)) MiB) sha256 $hash"
Remove-Item -LiteralPath ([IO.Path]::ChangeExtension($msi, '.wixpdb')) -ErrorAction SilentlyContinue
