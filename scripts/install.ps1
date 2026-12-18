#Requires -Version 5.1
<#
.SYNOPSIS
    Installs Svelpix on Windows from GitHub releases (or WinGet).
.DESCRIPTION
    Without options, installs the latest release: through WinGet when the
    package is available, otherwise by downloading the per-user MSI for this
    architecture (x64 or ARM64). Every download is checked against the
    SHA-256 file published with the release before it is used.

    Works when saved and run, and when piped from the web:
      irm https://raw.githubusercontent.com/sn4k3/Svelpix/main/scripts/install.ps1 | iex
      & ([scriptblock]::Create((irm https://raw.githubusercontent.com/sn4k3/Svelpix/main/scripts/install.ps1))) -Version 0.1.0

    The identity constants below must match branding.toml
    (scripts/check-branding.ps1 checks them).
.EXAMPLE
    .\install.ps1
    .\install.ps1 -Version 0.1.0
    .\install.ps1 -Portable -Path D:\Apps
    .\install.ps1 -List
    .\install.ps1 -ListChangelog -ChangelogLimit 5
#>
[CmdletBinding()]
param(
    [Parameter(Position = 0)]
    [string] $Command = 'install',

    [Parameter(Position = 1)]
    [Alias('v')]
    [string] $Version = 'latest',

    # Extract the portable ZIP to <Path>\Svelpix instead of installing the MSI.
    [switch] $Portable,
    [string] $Path = (Get-Location).Path,

    # Skip WinGet and install from the GitHub release.
    [switch] $NoWinGet,

    [Alias('l')]
    [switch] $List,

    [switch] $ListChangelog,

    [ValidateRange(1, 1000)]
    [int] $ChangelogLimit = 20,

    [Alias('h')]
    [switch] $Help
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

# Identity (keep in sync with branding.toml).
$Repository = 'sn4k3/Svelpix'
$ApplicationName = 'Svelpix'
$ApplicationSlug = 'svelpix'
$WinGetPackageId = 'PTRTECH.Svelpix'

$DesktopProcess = "$ApplicationSlug-desktop"
$ApiHeaders = @{
    Accept = 'application/vnd.github+json'
    'X-GitHub-Api-Version' = '2022-11-28'
    'User-Agent' = "$ApplicationSlug-install-script"
}

function Show-Header {
    Write-Host ''
    Write-Host '============================================================'
    Write-Host " $ApplicationName installer"
    Write-Host '============================================================'
}

function Show-Help {
    Show-Header
    Write-Host 'Usage:'
    Write-Host '  install.ps1 [install] [latest|VERSION]'
    Write-Host '  install.ps1 -Version VERSION'
    Write-Host '  install.ps1 -Portable [-Path FOLDER] [-Version VERSION]'
    Write-Host '  install.ps1 -List'
    Write-Host '  install.ps1 -ListChangelog [-ChangelogLimit N]'
    Write-Host '  install.ps1 -Help'
    Write-Host ''
    Write-Host 'Commands and options:'
    Write-Host '  install [VERSION]   Install, upgrade or downgrade to the latest or given version.'
    Write-Host '  -Version VERSION    Pick a release, including an older one (for example 0.1.0).'
    Write-Host "  -Portable           Extract the portable ZIP to FOLDER\$ApplicationName (default: current folder)."
    Write-Host '  -NoWinGet           Install from the GitHub release even if WinGet is available.'
    Write-Host '  -List               Show the published versions.'
    Write-Host '  -ListChangelog      Show the release notes (default: 20 versions).'
    Write-Host ''
    Write-Host 'The MSI installs for the current user only (no administrator rights) into'
    Write-Host "%LOCALAPPDATA%\Programs\$ApplicationSlug and adds '$ApplicationSlug' to the user PATH."
    Write-Host 'Settings, history and backups are never touched.'
}

function Stop-Install([string] $Message) {
    # throw, not exit: exit would close the window of someone running "irm | iex".
    throw "$ApplicationName installer: $Message"
}

function Invoke-GitHubApi([string] $Uri) {
    try {
        # Assign first: a JSON array arrives as one object and 'return' then unrolls it.
        $response = Invoke-RestMethod -Uri $Uri -Headers $ApiHeaders -UseBasicParsing
        return $response
    } catch {
        $status = $null
        try { $status = [int] $_.Exception.Response.StatusCode } catch { }
        if ($status -eq 404) { return $null }
        Stop-Install "GitHub request failed ($Uri): $($_.Exception.Message)"
    }
}

function Get-Releases([int] $Limit) {
    $all = @()
    $page = 1
    while ($all.Count -lt $Limit) {
        $batch = @(Invoke-GitHubApi "https://api.github.com/repos/$Repository/releases?per_page=100&page=$page")
        $batch = @($batch | Where-Object { $null -ne $_ -and -not $_.draft })
        if ($batch.Count -eq 0) { break }
        $all += $batch
        if ($batch.Count -lt 100) { break }
        $page++
    }
    return @($all | Select-Object -First $Limit)
}

function Get-Release {
    if ($Version -eq 'latest') {
        $release = Invoke-GitHubApi "https://api.github.com/repos/$Repository/releases/latest"
        if ($null -eq $release) { Stop-Install "no published release found in $Repository." }
        return $release
    }
    if ($Version -notmatch '^[vV]?[0-9]+\.[0-9]+\.[0-9]+([-+][0-9A-Za-z.-]+)?$') {
        Stop-Install "invalid version '$Version'. Use latest or a version such as 0.1.0."
    }
    $tag = 'v' + ($Version -replace '^[vV]', '')
    $release = Invoke-GitHubApi "https://api.github.com/repos/$Repository/releases/tags/$([Uri]::EscapeDataString($tag))"
    if ($null -eq $release) { Stop-Install "release $tag was not found in $Repository." }
    return $release
}

function Get-Architecture {
    $arch = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
    switch ($arch) {
        'AMD64' { return 'x64' }
        'ARM64' { return 'arm64' }
        default { Stop-Install "unsupported processor architecture: $arch" }
    }
}

function Find-Asset($Release, [string] $Extension, [string] $Architecture) {
    $release_version = $Release.tag_name -replace '^[vV]', ''
    $prefix = "$ApplicationSlug-$release_version-windows-$Architecture"
    $asset = @($Release.assets) |
        Where-Object { $_.name.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase) -and $_.name.EndsWith($Extension, [StringComparison]::OrdinalIgnoreCase) } |
        Select-Object -First 1
    if ($null -eq $asset) {
        Stop-Install "release $($Release.tag_name) has no $Extension package for Windows $Architecture."
    }
    return $asset
}

function Save-VerifiedAsset($Release, $Asset, [string] $Directory) {
    $file = Join-Path $Directory $Asset.name
    $sidecar = @($Release.assets) | Where-Object { $_.name -eq "$($Asset.name).sha256" } | Select-Object -First 1
    $expected = $null
    if ($null -ne $sidecar) {
        $text = (Invoke-WebRequest -Uri $sidecar.browser_download_url -UseBasicParsing -Headers @{ 'User-Agent' = $ApiHeaders['User-Agent'] }).Content
        if ($text -is [byte[]]) { $text = [Text.Encoding]::ASCII.GetString($text) }
        if ($text -match '^\s*([0-9a-fA-F]{64})\b') { $expected = $Matches[1] }
    }
    $digest = $Asset.PSObject.Properties['digest']
    if ($null -eq $expected -and $null -ne $digest -and "$($digest.Value)" -match '^sha256:([0-9a-fA-F]{64})$') {
        $expected = $Matches[1]
    }
    if ($null -eq $expected) {
        Stop-Install "no SHA-256 checksum is published for $($Asset.name); refusing to install it."
    }

    Write-Host "Downloading $($Asset.name) ($([Math]::Round($Asset.size / 1MB, 1)) MiB)..."
    Invoke-WebRequest -Uri $Asset.browser_download_url -OutFile $file -UseBasicParsing -Headers @{ 'User-Agent' = $ApiHeaders['User-Agent'] }
    $actual = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash
    if ($actual -ne $expected.ToUpperInvariant()) {
        Stop-Install "checksum mismatch for $($Asset.name) (expected $expected, got $actual)."
    }
    Write-Host "SHA-256 verified: $actual"
    return $file
}

function Stop-RunningApp {
    $running = @(Get-Process -Name $DesktopProcess -ErrorAction SilentlyContinue)
    if ($running.Count -gt 0) {
        Write-Host "Closing $ApplicationName (unfinished queue items are restored on the next start)..."
        $running | ForEach-Object { $_.CloseMainWindow() | Out-Null }
        Start-Sleep -Seconds 3
        Get-Process -Name $DesktopProcess -ErrorAction SilentlyContinue | Stop-Process -Force
    }
}

function Get-InstalledMsi {
    $keys = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*'
    return @(Get-ItemProperty -Path $keys -ErrorAction SilentlyContinue | Where-Object {
        $_.PSObject.Properties['DisplayName'] -and $_.DisplayName -eq $ApplicationName -and
        $_.PSObject.Properties['WindowsInstaller'] -and $_.WindowsInstaller -eq 1
    })
}

function Install-WithWinGet {
    if ($NoWinGet -or [string]::IsNullOrWhiteSpace($WinGetPackageId)) { return $false }
    $winget = Get-Command -Name 'winget.exe' -CommandType Application -ErrorAction SilentlyContinue
    if ($null -eq $winget) { return $false }

    $arguments = @('install', '--id', $WinGetPackageId, '--exact', '--source', 'winget', '--silent',
        '--accept-package-agreements', '--accept-source-agreements', '--disable-interactivity')
    if ($Version -ne 'latest') {
        $arguments += @('--version', ($Version -replace '^[vV]', ''), '--force')
    }
    Write-Host "Installing $ApplicationName with WinGet ($WinGetPackageId)..."
    & $winget.Source @arguments | Out-Host
    if ($LASTEXITCODE -eq 0) { return $true }
    Write-Host "WinGet could not install it (exit code $LASTEXITCODE); using the GitHub release instead."
    return $false
}

function Install-Msi([string] $File, [string] $TargetVersion) {
    Stop-RunningApp
    # The MSI refuses downgrades, so remove a newer installation first.
    # Uninstalling never touches settings, history or backups.
    foreach ($entry in Get-InstalledMsi) {
        $installed = $null
        if ([version]::TryParse(($entry.DisplayVersion -replace '[-+].*$', ''), [ref] $installed) -and
            $installed -gt [version] ($TargetVersion -replace '[-+].*$', '')) {
            Write-Host "Removing the newer $ApplicationName $($entry.DisplayVersion) to install $TargetVersion..."
            $remove = Start-Process -FilePath "$env:SystemRoot\System32\msiexec.exe" `
                -ArgumentList @('/x', $entry.PSChildName, '/passive', '/norestart') -Wait -PassThru
            if ($remove.ExitCode -notin 0, 1605, 1641, 3010) {
                Stop-Install "removing version $($entry.DisplayVersion) failed (msiexec exit code $($remove.ExitCode))."
            }
        }
    }
    Write-Host "Installing $ApplicationName $TargetVersion..."
    $process = Start-Process -FilePath "$env:SystemRoot\System32\msiexec.exe" `
        -ArgumentList @('/i', "`"$File`"", '/passive', '/norestart') -Wait -PassThru
    if ($process.ExitCode -notin 0, 1641, 3010) {
        Stop-Install "the installer failed (msiexec exit code $($process.ExitCode))."
    }
    Write-Host "$ApplicationName $TargetVersion was installed. Start it from the Start menu, or run '$ApplicationSlug' in a new terminal."
}

function Install-Portable([string] $File, [string] $TargetVersion) {
    $parent = [IO.Path]::GetFullPath($Path)
    if (-not (Test-Path -LiteralPath $parent -PathType Container)) {
        Stop-Install "folder '$parent' does not exist."
    }
    $destination = Join-Path $parent $ApplicationName
    if ((Test-Path -LiteralPath $destination) -and
        -not (Test-Path -LiteralPath (Join-Path $destination "$DesktopProcess.exe"))) {
        Stop-Install "'$destination' exists and is not a $ApplicationName folder; choose another -Path."
    }
    $staging = "$destination.new"
    if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force }
    Expand-Archive -LiteralPath $File -DestinationPath $staging
    $executable = Get-ChildItem -LiteralPath $staging -Filter "$DesktopProcess.exe" -File -Recurse | Select-Object -First 1
    if ($null -eq $executable) {
        Remove-Item -LiteralPath $staging -Recurse -Force
        Stop-Install "the archive does not contain $DesktopProcess.exe."
    }
    Stop-RunningApp
    if (Test-Path -LiteralPath $destination) { Remove-Item -LiteralPath $destination -Recurse -Force }
    Move-Item -LiteralPath $executable.DirectoryName -Destination $destination
    if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force }
    Write-Host "$ApplicationName $TargetVersion was extracted to $destination. Run $DesktopProcess.exe from there."
}

# Windows PowerShell 5.1 does not enable TLS 1.2 by default.
if ($PSVersionTable.PSVersion.Major -lt 6) {
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
}

switch -Regex ($Command) {
    '^(help|-h|--help|/\?)$' { $Help = $true }
    '^(list|-l|--list)$' { $List = $true }
    '^(list-changelog|--list-changelog)$' { $ListChangelog = $true }
    '^install$' { }
    default {
        if ($Version -ne 'latest') { Stop-Install "unknown command '$Command'. Run with -Help." }
        $Version = $Command
    }
}

if ($Help) { Show-Help; return }
Show-Header

if ($List) {
    $releases = @(Get-Releases 1000)
    if ($releases.Count -eq 0) { Stop-Install "no published release found in $Repository." }
    Write-Host "Available versions of ${ApplicationName}:"
    foreach ($release in $releases) {
        $suffix = if ($release.prerelease) { ' (prerelease)' } else { '' }
        Write-Host "  $($release.tag_name -replace '^[vV]', '')$suffix"
    }
    return
}

if ($ListChangelog) {
    $releases = @(Get-Releases $ChangelogLimit)
    if ($releases.Count -eq 0) { Stop-Install "no published release found in $Repository." }
    foreach ($release in $releases) {
        Write-Host ''
        Write-Host "# $($release.tag_name -replace '^[vV]', '')"
        Write-Host ''
        if ([string]::IsNullOrWhiteSpace($release.body)) { Write-Host 'No release notes.' } else { Write-Host $release.body }
    }
    return
}

if (-not $Portable -and (Install-WithWinGet)) {
    Write-Host "$ApplicationName was installed with WinGet."
    return
}

$architecture = Get-Architecture
$release = Get-Release
$targetVersion = $release.tag_name -replace '^[vV]', ''
$extension = if ($Portable) { '.zip' } else { '.msi' }
$asset = Find-Asset $release $extension $architecture

$temporary = Join-Path ([IO.Path]::GetTempPath()) "$ApplicationSlug-install-$([Guid]::NewGuid().ToString('N'))"
New-Item -ItemType Directory -Path $temporary | Out-Null
try {
    $file = Save-VerifiedAsset $release $asset $temporary
    if ($Portable) {
        Install-Portable $file $targetVersion
    } else {
        Install-Msi $file $targetVersion
    }
} finally {
    Remove-Item -LiteralPath $temporary -Recurse -Force -ErrorAction SilentlyContinue
}
# A WinGet attempt that fell back to the release leaves its exit code behind.
$global:LASTEXITCODE = 0
