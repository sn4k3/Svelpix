#Requires -Version 5.1
<#
.SYNOPSIS
    Removes Svelpix from Windows.
.DESCRIPTION
    Removes every installation it finds: the WinGet package, the per-user MSI
    (and its Start menu shortcut and PATH entry), and, with -Portable, a
    portable folder extracted by install.ps1.

    Settings, history and backups are kept: the backups may be the only copy
    of photos that were replaced in place. The script prints where they are.

      irm https://raw.githubusercontent.com/sn4k3/Svelpix/main/scripts/uninstall.ps1 | iex

    The identity constants below must match branding.toml
    (scripts/check-branding.ps1 checks them).
.EXAMPLE
    .\uninstall.ps1
    .\uninstall.ps1 -Portable -Path D:\Apps
#>
[CmdletBinding()]
param(
    [Parameter(Position = 0)]
    [string] $Command = 'uninstall',

    # Also remove <Path>\Svelpix created by install.ps1 -Portable.
    [switch] $Portable,
    [string] $Path = (Get-Location).Path,

    [Alias('h')]
    [switch] $Help
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# Identity (keep in sync with branding.toml).
$ApplicationName = 'Svelpix'
$ApplicationSlug = 'svelpix'
$WinGetPackageId = 'PTRTECH.Svelpix'

$DesktopProcess = "$ApplicationSlug-desktop"
$script:Removed = 0
$script:Failed = 0

function Show-Help {
    Write-Host 'Usage:'
    Write-Host '  uninstall.ps1 [-Portable [-Path FOLDER]]'
    Write-Host '  uninstall.ps1 -Help'
    Write-Host ''
    Write-Host "Removes the WinGet package and the per-user MSI of $ApplicationName."
    Write-Host "With -Portable, also removes FOLDER\$ApplicationName (default: current folder)."
    Write-Host 'Settings, history and backups are kept.'
}

function Register-Removed([string] $What) { $script:Removed++; Write-Host "Removed $What." }
function Register-Failure([string] $What, [string] $Why) { $script:Failed++; Write-Warning "Could not remove ${What}: $Why" }

function Stop-RunningApp {
    $running = @(Get-Process -Name $DesktopProcess -ErrorAction SilentlyContinue)
    if ($running.Count -gt 0) {
        Write-Host "Closing $ApplicationName..."
        $running | ForEach-Object { $_.CloseMainWindow() | Out-Null }
        Start-Sleep -Seconds 3
        Get-Process -Name $DesktopProcess -ErrorAction SilentlyContinue | Stop-Process -Force
    }
}

function Uninstall-WinGet {
    $winget = Get-Command -Name 'winget.exe' -CommandType Application -ErrorAction SilentlyContinue
    if ($null -eq $winget) { return }
    $common = @('--id', $WinGetPackageId, '--exact', '--source', 'winget', '--accept-source-agreements', '--disable-interactivity')
    & $winget.Source list @common 2>$null | Out-Null
    if ($LASTEXITCODE -ne 0) { return }
    & $winget.Source uninstall @common --silent | Out-Host
    if ($LASTEXITCODE -eq 0) {
        Register-Removed "the WinGet package $WinGetPackageId"
    } else {
        Register-Failure "the WinGet package $WinGetPackageId" "winget exit code $LASTEXITCODE"
    }
}

function Uninstall-Msi {
    $keys = @(
        'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*'
        'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*'
    )
    $entries = @(Get-ItemProperty -Path $keys -ErrorAction SilentlyContinue | Where-Object {
        $_.PSObject.Properties['DisplayName'] -and $_.DisplayName -eq $ApplicationName -and
        $_.PSObject.Properties['WindowsInstaller'] -and $_.WindowsInstaller -eq 1 -and
        $_.PSChildName -match '^\{[0-9A-Fa-f-]{36}\}$'
    } | Sort-Object -Property PSChildName -Unique)
    foreach ($entry in $entries) {
        $process = Start-Process -FilePath "$env:SystemRoot\System32\msiexec.exe" `
            -ArgumentList @('/x', $entry.PSChildName, '/passive', '/norestart') -Wait -PassThru
        if ($process.ExitCode -in 0, 1605, 1641, 3010) {
            Register-Removed "$ApplicationName $($entry.DisplayVersion) (installer)"
        } else {
            Register-Failure "$ApplicationName $($entry.DisplayVersion) (installer)" "msiexec exit code $($process.ExitCode)"
        }
    }
}

function Remove-PortableFolder {
    $folder = Join-Path ([IO.Path]::GetFullPath($Path)) $ApplicationName
    if (-not (Test-Path -LiteralPath $folder)) { return }
    # Only delete a folder that really holds the app.
    if (-not (Test-Path -LiteralPath (Join-Path $folder "$DesktopProcess.exe"))) {
        Register-Failure $folder "it does not contain $DesktopProcess.exe"
        return
    }
    try {
        Remove-Item -LiteralPath $folder -Recurse -Force
        Register-Removed "the portable folder $folder"
    } catch {
        Register-Failure "the portable folder $folder" $_.Exception.Message
    }
}

# The File Explorer menu of a copy that is gone. The installer removes its own
# registry keys; this also covers a deleted portable folder.
function Remove-ExplorerMenu {
    $folder = Join-Path $env:LOCALAPPDATA "$ApplicationSlug\explorer"
    $menu = Join-Path $folder 'menu.json'
    if (-not (Test-Path -LiteralPath $menu)) { return }
    try {
        $program = [string] (Get-Content -LiteralPath $menu -Raw -Encoding UTF8 | ConvertFrom-Json).program
        # Another copy still uses the menu.
        if ($program -and (Test-Path -LiteralPath $program)) { return }
        $classes = 'HKCU:\Software\Classes'
        $keys = @("$classes\CLSID\{7E1C5B0A-3F0D-4C8E-A1B6-52D94E0F7C31}")
        $keys += @('Directory') + @('jpg', 'jpeg', 'jpe', 'jfif', 'png', 'apng', 'gif', 'webp', 'tif', 'tiff', 'dng', 'bmp', 'dib', 'avif', 'jxl', 'heic', 'heif', 'svg', 'svgz', 'ico', 'tga', 'qoi', 'ppm', 'pgm', 'pbm', 'pnm', 'pam', 'jp2', 'j2k', 'j2c', 'jpc', 'jpx' |
                ForEach-Object { "SystemFileAssociations\.$_" }) |
            ForEach-Object { "$classes\$_\shellex\ContextMenuHandlers\$ApplicationSlug" }
        $keys | Where-Object { Test-Path -LiteralPath $_ } | Remove-Item -Recurse -Force
        # File Explorer keeps the DLL open until the next sign-in.
        Get-ChildItem -LiteralPath $folder -File | Remove-Item -Force -ErrorAction SilentlyContinue
        if (@(Get-ChildItem -LiteralPath $folder -Force).Count -eq 0) { Remove-Item -LiteralPath $folder -Force }
        Register-Removed 'the File Explorer menu'
    } catch {
        Register-Failure 'the File Explorer menu' $_.Exception.Message
    }
}

# The "Start at Windows sign-in" entry, when the program it starts is gone.
# Another copy that is still there keeps its own.
function Remove-SignInStartup {
    $key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
    $values = Get-ItemProperty -LiteralPath $key -ErrorAction SilentlyContinue
    if ($null -eq $values -or -not $values.PSObject.Properties[$ApplicationName]) { return }
    $pattern = '^"(?<program>[^"]+\\' + [regex]::Escape("$DesktopProcess.exe") + ')" (?:--start-minimized|--sign-in-minimized|--sign-in-tray)$'
    if ([string] $values.$ApplicationName -notmatch $pattern) { return }
    if (Test-Path -LiteralPath $Matches['program']) { return }
    try {
        Remove-ItemProperty -LiteralPath $key -Name $ApplicationName
        Register-Removed 'the Windows sign-in startup entry'
    } catch {
        Register-Failure 'the Windows sign-in startup entry' $_.Exception.Message
    }
}

if ($Help -or $Command -in 'help', '-h', '--help', '/?') { Show-Help; return }
if ($Command -ne 'uninstall') { throw "Unknown command '$Command'. Run with -Help." }

Stop-RunningApp
Uninstall-WinGet
Uninstall-Msi
if ($Portable) { Remove-PortableFolder }
Remove-ExplorerMenu
Remove-SignInStartup

$data = if ($env:SVELPIX_CONFIG_DIR) { $env:SVELPIX_CONFIG_DIR } else { Join-Path $env:APPDATA $ApplicationSlug }
if ($script:Removed -eq 0 -and $script:Failed -eq 0) {
    Write-Host "No $ApplicationName installation was found."
} elseif ($script:Failed -eq 0) {
    Write-Host "$ApplicationName was uninstalled."
}
if (Test-Path -LiteralPath $data) {
    Write-Host "Settings, history and backups were kept in $data. Delete that folder yourself if you no longer need them."
}
if ($script:Failed -gt 0) { throw "$script:Failed item(s) could not be removed." }
# `winget list` fails when the package is not installed; do not report that.
$global:LASTEXITCODE = 0
