#Requires -Version 7
<#
.SYNOPSIS
  Build the unsigned Windows portable ZIP (x64 or ARM64) with an SBOM and a checksum.

.DESCRIPTION
  Builds svelpix.exe, svelpix-desktop.exe and svelpix_shell.dll (the File
  Explorer menu) in release mode (unless -NoBuild), stages them with LICENSE, NOTICE, THIRD_PARTY_NOTICES.md and README.md,
  writes a CycloneDX 1.5 SBOM (sbom.cdx.json) of the crates linked into the
  two programs, smoke-tests `svelpix --version` from the staged folder (when
  this machine can run the target), then writes <name>.zip and
  <name>.zip.sha256 into -OutDir.

  The SBOM lists every crate reachable through normal (non-dev, non-build)
  dependencies of svelpix-cli and svelpix-desktop for the target triple,
  with its version, purl and declared license, plus the native libraries
  that are compiled into the programs from source.

  Nothing is signed and nothing is published. The artifact name says
  "unsigned". See docs/RELEASING.md.

.EXAMPLE
  ./scripts/package-portable.ps1 -OutDir $env:TEMP\svelpix-dist
  ./scripts/package-portable.ps1 -Arch arm64   # cross-builds on an x64 machine
#>
param(
    # Output folder (created if needed). Default: dist/ in the repository.
    [string] $OutDir = (Join-Path $PSScriptRoot '..' 'dist'),
    # Target architecture. arm64 cross-compiles on x64 (MSVC ARM64 build tools
    # and `rustup target add aarch64-pc-windows-msvc` are needed).
    [ValidateSet('x64', 'arm64')]
    [string] $Arch = 'x64',
    # Use the existing target/<triple>/release binaries.
    [switch] $NoBuild,
    # Run the workspace tests first, in release mode with the same flags as
    # the build, so the build reuses the compiled dependencies.
    [switch] $Test
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$triple = @{ x64 = 'x86_64-pc-windows-msvc'; arm64 = 'aarch64-pc-windows-msvc' }[$Arch]

# Native code compiled from source into the programs (not visible as crates).
# Keep in sync with THIRD_PARTY_NOTICES.md.
$native = @(
    @{ name = 'libjpeg-turbo'; version = '3.1.0'; license = 'IJG AND BSD-3-Clause AND Zlib'; via = 'turbojpeg-sys' },
    @{ name = 'SQLite'; version = '3.55.0'; license = 'blessing'; via = 'libsqlite3-sys' },
    # libwebp-sys 0.9.6 vendors 1.3.1 with the CVE-2023-4863 Huffman table fix.
    @{ name = 'libwebp'; version = '1.3.1'; license = 'BSD-3-Clause'; via = 'libwebp-sys' },
    @{ name = 'libjxl'; version = '0.13.0'; license = 'BSD-3-Clause'; via = 'jxl-codec-sys' },
    @{ name = 'Highway'; version = '1.2.0'; license = 'Apache-2.0 OR BSD-3-Clause'; via = 'jxl-codec-sys' },
    @{ name = 'Brotli'; version = '1.2.1'; license = 'MIT'; via = 'jxl-codec-sys' },
    @{ name = 'skcms'; version = 'bundled with libjxl 0.13.0'; license = 'BSD-3-Clause'; via = 'jxl-codec-sys' }
)

Push-Location $root
try {
    $version = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
    $slug = (Select-String -Path branding.toml -Pattern '^slug\s*=\s*"(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
    if (-not $NoBuild) {
        # Keep build-machine paths (user name, checkout folder) out of the
        # binaries: panic and error locations use these prefixes instead.
        # target.<triple> flags are joined with the cfg-based ones in
        # .cargo/config.toml, so crt-static is kept.
        $userHome = [Environment]::GetFolderPath('UserProfile')
        $remap = @("--remap-path-prefix=$root=svelpix", "--remap-path-prefix=$userHome=~") |
            ForEach-Object { "'$_'" }
        $flags = "target.$triple.rustflags=[$($remap -join ', ')]"
        if ($Test) {
            cargo test --locked --release --target $triple --workspace --config $flags
            if ($LASTEXITCODE -ne 0) { throw "cargo test failed ($LASTEXITCODE)" }
        }
        cargo build --locked --release --target $triple -p svelpix-cli -p svelpix-desktop -p svelpix-shell --config $flags
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }
    }

    $name = "$slug-$version-windows-$Arch"
    New-Item -ItemType Directory -Force $OutDir | Out-Null
    $OutDir = (Resolve-Path $OutDir).Path
    $stage = Join-Path $OutDir $name
    if (Test-Path -LiteralPath $stage) {
        # Only ever remove the folder this script stages.
        if ((Split-Path $stage -Leaf) -ne $name) { throw "unexpected stage path $stage" }
        Remove-Item -LiteralPath $stage -Recurse -Force
    }
    New-Item -ItemType Directory $stage | Out-Null
    $meta = cargo metadata --locked --format-version 1 --filter-platform $triple | ConvertFrom-Json -AsHashtable
    if ($LASTEXITCODE -ne 0) { throw "cargo metadata failed ($LASTEXITCODE)" }
    $release = Join-Path $meta.target_directory $triple 'release'
    Copy-Item -LiteralPath (Join-Path $release 'svelpix.exe'), (Join-Path $release 'svelpix-desktop.exe'), (Join-Path $release 'svelpix_shell.dll') -Destination $stage
    Copy-Item LICENSE, NOTICE, THIRD_PARTY_NOTICES.md, README.md $stage

    # --- SBOM (CycloneDX 1.5) -------------------------------------------
    $packages = @{}
    foreach ($p in $meta.packages) { $packages[$p.id] = $p }
    $nodes = @{}
    foreach ($n in $meta.resolve.nodes) { $nodes[$n.id] = $n }
    $roots = $meta.packages | Where-Object { $_.name -in 'svelpix-cli', 'svelpix-desktop' } | ForEach-Object { $_.id }
    $seen = [System.Collections.Generic.HashSet[string]]::new()
    $queue = [System.Collections.Generic.Queue[string]]::new()
    foreach ($r in $roots) { [void]$seen.Add($r); $queue.Enqueue($r) }
    while ($queue.Count -gt 0) {
        $id = $queue.Dequeue()
        foreach ($d in $nodes[$id].deps) {
            $normal = @($d.dep_kinds | Where-Object { $null -eq $_.kind }).Count -gt 0
            if ($normal -and $seen.Add($d.pkg)) { $queue.Enqueue($d.pkg) }
        }
    }
    $components = foreach ($id in ($seen | Sort-Object)) {
        $p = $packages[$id]
        $isOurs = $null -eq $p.source
        $c = [ordered]@{
            type      = if ($p.name -in 'svelpix-cli', 'svelpix-desktop') { 'application' } else { 'library' }
            'bom-ref' = "$($p.name)@$($p.version)"
            name      = $p.name
            version   = $p.version
        }
        if (-not $isOurs) { $c.purl = "pkg:cargo/$($p.name)@$($p.version)" }
        if ($p.license) { $c.licenses = @(@{ expression = $p.license }) }
        [pscustomobject]$c
    }
    $components = @($components) + @($native | ForEach-Object {
            [pscustomobject][ordered]@{
                type        = 'library'
                'bom-ref'   = "native:$($_.name)@$($_.version)"
                name        = $_.name
                version     = $_.version
                description = "C library compiled from source by the $($_.via) crate"
                licenses    = @(@{ expression = $_.license })
            }
        })
    $commit = 'unavailable'
    if (Get-Command git -ErrorAction SilentlyContinue) {
        $c = git rev-parse HEAD 2>$null
        if ($LASTEXITCODE -eq 0 -and $c) { $commit = $c.Trim() }
    }
    $bom = [ordered]@{
        bomFormat    = 'CycloneDX'
        specVersion  = '1.5'
        serialNumber = "urn:uuid:$([guid]::NewGuid())"
        version      = 1
        metadata     = [ordered]@{
            timestamp  = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
            tools      = @([ordered]@{ name = 'scripts/package-portable.ps1' })
            component  = [ordered]@{ type = 'application'; name = $slug; version = $version }
            properties = @(
                [ordered]@{ name = 'svelpix:target'; value = $triple },
                [ordered]@{ name = 'svelpix:git-commit'; value = $commit },
                [ordered]@{ name = 'svelpix:signed'; value = 'false' }
            )
        }
        components   = $components
    }
    $bomPath = Join-Path $stage 'sbom.cdx.json'
    [IO.File]::WriteAllText($bomPath, ($bom | ConvertTo-Json -Depth 8) + "`n")

    # --- Smoke test from the staged folder ---------------------------------
    # x64 runs everywhere (ARM64 Windows emulates it); ARM64 needs an ARM64 host.
    $hostArch = [Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString().ToLowerInvariant()
    if ($Arch -eq 'x64' -or $hostArch -eq 'arm64') {
        $versionLine = & (Join-Path $stage 'svelpix.exe') --version
        if ($LASTEXITCODE -ne 0) { throw "svelpix --version failed ($LASTEXITCODE)" }
        $displayName = (Select-String -Path branding.toml -Pattern '^display_name\s*=\s*"(.+)"').Matches[0].Groups[1].Value
        if ($versionLine -cne "$displayName $version") { throw "Unexpected CLI identity: $versionLine" }
    }
    else {
        $versionLine = "(not run: $Arch binaries on a $hostArch host)"
    }

    # --- ZIP and checksum ----------------------------------------------------
    $zip = "$stage.zip"
    if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
    Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip
    $hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
    [IO.File]::WriteAllText("$zip.sha256", "$hash  $(Split-Path -Leaf $zip)`n")

    Write-Host "version: $versionLine"
    Write-Host "components in SBOM: $(@($components).Count)"
    Write-Host "zip: $zip ($([math]::Round((Get-Item $zip).Length / 1MB, 1)) MiB)"
    Write-Host "sha256: $hash"
}
finally {
    Pop-Location
}
