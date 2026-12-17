#Requires -Version 7
<#
.SYNOPSIS
  Keep final Cargo outputs alongside the local build cache in this shell.
  Run in a dedicated project terminal. Child processes inherit the setting.
#>
$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath (Join-Path $PSScriptRoot '..')
try {
    $metadata = cargo metadata --format-version 1 --no-deps --locked --offline | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0 -or !$metadata.build_directory) {
        throw 'Cargo could not resolve the workspace build directory.'
    }
    $env:CARGO_TARGET_DIR = [IO.Path]::GetFullPath($metadata.build_directory)
    Write-Output $env:CARGO_TARGET_DIR
} finally {
    Pop-Location
}
