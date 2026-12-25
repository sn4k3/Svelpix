#Requires -Version 7
<#
.SYNOPSIS
  Reproducible dry-run benchmark of the optimizer over a corpus folder.

.DESCRIPTION
  Runs `svelpix optimize <Corpus> --dry-run --json --no-history` several times
  with an isolated settings folder, then writes a JSON report and prints a
  Markdown summary. Nothing is written into the corpus or the repository.

  Recorded: machine (CPU, logical cores, RAM), OS, rustc, svelpix version,
  git commit (or "unavailable"), settings, corpus manifest hash (if a
  manifest.json is present), per-file medians and aggregates.

  Peak memory is the svelpix process's peak working set, sampled every 50 ms
  while it runs. It is a lower bound of the true peak.

.EXAMPLE
  cargo build --release -p svelpix-cli
  python -I scripts/bench-corpus.py $env:TEMP\svelpix-corpus
  ./scripts/bench.ps1 -Corpus $env:TEMP\svelpix-corpus -Runs 3 -Workers 1
#>
param(
    [Parameter(Mandatory)] [string] $Corpus,
    [string] $Exe,
    [ValidateSet('lossless', 'maximum-quality', 'balanced', 'maximum-compression', 'web-sharing')]
    [string] $Profile = 'balanced',
    [ValidateRange(1, 50)] [int] $Runs = 3,
    [ValidateRange(0, 64)] [int] $Workers = 1,
    # Report path; default: a new file in the temp folder.
    [string] $Report
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
# Numbers in the report and summary are culture-invariant.
[Threading.Thread]::CurrentThread.CurrentCulture = [Globalization.CultureInfo]::InvariantCulture

function Get-Median([double[]] $values) {
    if ($values.Count -eq 0) { return $null }
    $s = @($values | Sort-Object)
    $m = [math]::Floor($s.Count / 2)
    if ($s.Count % 2) { return [double]$s[$m] }
    return ([double]$s[$m - 1] + [double]$s[$m]) / 2
}

function Get-Quantile([double[]] $values, [double] $q) {
    if ($values.Count -eq 0) { return $null }
    $s = @($values | Sort-Object)
    $i = [math]::Min($s.Count - 1, [math]::Max(0, [math]::Round($q * ($s.Count - 1))))
    return [double]$s[$i]
}

$Corpus = (Resolve-Path -LiteralPath $Corpus).Path
if (!$Exe) {
    Push-Location -LiteralPath (Join-Path $PSScriptRoot '..')
    try {
        $meta = cargo metadata --offline --locked --format-version 1 --no-deps | ConvertFrom-Json
        if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed' }
        $Exe = Join-Path $meta.target_directory 'release' $(if ($IsWindows) { 'svelpix.exe' } else { 'svelpix' })
    } finally {
        Pop-Location
    }
}
if (-not (Test-Path -LiteralPath $Exe)) { throw "svelpix binary not found at $Exe (build with: cargo build --release -p svelpix-cli)" }
$Exe = (Resolve-Path -LiteralPath $Exe).Path

# Isolated settings/history folder so the run never touches real data.
$cfg = Join-Path ([IO.Path]::GetTempPath()) "svelpix-bench-cfg-$([guid]::NewGuid())"
New-Item -ItemType Directory -Force $cfg | Out-Null
try {
    $env:SVELPIX_CONFIG_DIR = $cfg

    $runResults = @()
    for ($r = 1; $r -le $Runs; $r++) {
        $psi = [Diagnostics.ProcessStartInfo]::new($Exe)
        foreach ($a in @('--language', 'en', 'optimize', $Corpus, '--dry-run', '--json', '--no-history',
                '--profile', $Profile, '--workers', "$Workers")) { $psi.ArgumentList.Add($a) }
        $psi.RedirectStandardOutput = $true
        $psi.RedirectStandardError = $true
        $psi.UseShellExecute = $false
        $sw = [Diagnostics.Stopwatch]::StartNew()
        $p = [Diagnostics.Process]::Start($psi)
        $stdoutTask = $p.StandardOutput.ReadToEndAsync()
        $stderrTask = $p.StandardError.ReadToEndAsync()
        $peak = 0L
        while (-not $p.HasExited) {
            try { $p.Refresh(); $peak = [math]::Max($peak, $p.PeakWorkingSet64) } catch { }
            Start-Sleep -Milliseconds 50
        }
        $p.WaitForExit()
        $sw.Stop()
        if ($p.ExitCode -notin 0, 1) { throw "svelpix exited with $($p.ExitCode): $($stderrTask.Result)" }
        $doc = $stdoutTask.Result | ConvertFrom-Json
        $runResults += [pscustomobject]@{
            wall_ms        = $sw.ElapsedMilliseconds
            peak_ws_bytes  = $peak
            doc            = $doc
        }
        Write-Host "run $r/${Runs}: $($sw.ElapsedMilliseconds) ms, peak working set $([math]::Round($peak / 1MB, 1)) MiB"
    }

    # Per-file aggregation across runs (keyed by path relative to the corpus).
    $byFile = @{}
    foreach ($run in $runResults) {
        foreach ($res in $run.doc.results) {
            $rel = [IO.Path]::GetRelativePath($Corpus, $res.source_path)
            if (-not $byFile.ContainsKey($rel)) { $byFile[$rel] = @() }
            $byFile[$rel] += $res
        }
    }
    $files = foreach ($rel in ($byFile.Keys | Sort-Object)) {
        $rs = $byFile[$rel]
        $first = $rs[0]
        $sig = { param($x) "$($x.status)|$($x.reason)|$($x.method)|$($x.quality)|$($x.output_bytes)" }
        $deterministic = @($rs | ForEach-Object { & $sig $_ } | Sort-Object -Unique).Count -eq 1
        $dur = Get-Median ([double[]]@($rs | ForEach-Object duration_ms))
        [pscustomobject]@{
            file                 = $rel
            status               = $first.status
            reason               = $first.reason
            method               = $first.method
            quality              = $first.quality
            score                = $first.score
            original_bytes       = $first.original_bytes
            output_bytes         = $first.output_bytes
            saved_bytes          = $first.saved_bytes
            candidates_evaluated = $first.candidates_evaluated
            median_duration_ms   = $dur
            ms_per_candidate     = if ($first.candidates_evaluated) { [math]::Round($dur / $first.candidates_evaluated, 1) } else { $null }
            deterministic        = $deterministic
        }
    }

    $optimized = @($files | Where-Object { $_.status -eq 'would_optimize' })
    $orig = ($optimized | Measure-Object original_bytes -Sum).Sum
    $saved = ($optimized | Measure-Object saved_bytes -Sum).Sum
    $scores = [double[]]@($optimized | Where-Object { $null -ne $_.score } | ForEach-Object score)
    $git = try { (git -C $PSScriptRoot rev-parse --short HEAD 2>$null) } catch { $null }
    $dirty = try { [bool](git -C $PSScriptRoot status --porcelain 2>$null) } catch { $false }
    $cpu = if ($IsWindows) { (Get-CimInstance Win32_Processor | Select-Object -First 1).Name.Trim() } else { (Get-Content /proc/cpuinfo | Select-String 'model name' | Select-Object -First 1).Line.Split(':')[1].Trim() }
    $ram = if ($IsWindows) { (Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory } else { $null }
    $manifest = Join-Path $Corpus 'manifest.json'

    $bench = [ordered]@{
        schema          = 'svelpix-bench/1'
        recorded_utc    = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ssZ')
        machine         = [ordered]@{
            cpu           = $cpu
            logical_cores = [Environment]::ProcessorCount
            ram_bytes     = $ram
            os            = [Runtime.InteropServices.RuntimeInformation]::OSDescription
            arch          = [Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString()
        }
        toolchain       = (rustc --version 2>$null)
        svelpix           = (& $Exe --version)
        commit          = if ($git) { if ($dirty) { "$git-dirty" } else { $git } } else { 'unavailable' }
        settings        = [ordered]@{ profile = $Profile; workers = $Workers; runs = $Runs; mode = 'dry-run' }
        corpus          = [ordered]@{
            files         = $files.Count
            manifest_sha256 = if (Test-Path $manifest) { (Get-FileHash -Algorithm SHA256 $manifest).Hash.ToLower() } else { $null }
        }
        summary         = [ordered]@{
            would_optimize          = $optimized.Count
            skipped                 = @($files | Where-Object status -eq 'skipped').Count
            failed                  = @($files | Where-Object status -eq 'failed').Count
            original_bytes_optimized = $orig
            saved_bytes             = $saved
            saved_ratio             = if ($orig) { [math]::Round($saved / $orig, 4) } else { 0 }
            median_wall_ms          = Get-Median ([double[]]@($runResults | ForEach-Object wall_ms))
            max_peak_working_set_bytes = ($runResults | Measure-Object peak_ws_bytes -Maximum).Maximum
            median_ms_per_candidate = Get-Median ([double[]]@($files | Where-Object { $null -ne $_.ms_per_candidate } | ForEach-Object ms_per_candidate))
            score_min               = Get-Quantile $scores 0
            score_median            = Get-Quantile $scores 0.5
            score_max               = Get-Quantile $scores 1
            deterministic           = -not ($files | Where-Object { -not $_.deterministic })
        }
        files           = $files
    }

    if (-not $Report) { $Report = Join-Path ([IO.Path]::GetTempPath()) "svelpix-bench-$([DateTime]::UtcNow.ToString('yyyyMMddTHHmmss')).json" }
    $bench | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $Report -Encoding utf8NoBOM

    $s = $bench.summary
    "## svelpix bench ($($bench.recorded_utc))"
    ''
    "$($bench.svelpix); $($bench.toolchain); commit $($bench.commit)"
    "$($bench.machine.cpu), $($bench.machine.logical_cores) logical cores; $($bench.machine.os)"
    "Profile $Profile, workers $Workers, $Runs runs, dry run."
    ''
    '| File | Result | Before | After | Score | Candidates | Median ms | ms/candidate |'
    '| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |'
    foreach ($f in $files) {
        $res = switch ($f.status) {
            'would_optimize' { if ($f.method -eq 'lossless_transcode') { 'lossless' } else { "q$($f.quality)" } }
            default { "$($f.status) $($f.reason)" }
        }
        $after = if ($f.output_bytes) { '{0:N0}' -f $f.output_bytes } else { '' }
        $score = if ($null -ne $f.score) { '{0:N2}' -f $f.score } else { '' }
        "| $($f.file) | $res | $('{0:N0}' -f $f.original_bytes) | $after | $score | $($f.candidates_evaluated) | $($f.median_duration_ms) | $($f.ms_per_candidate) |"
    }
    ''
    "Saved $('{0:N0}' -f $s.saved_bytes) of $('{0:N0}' -f $s.original_bytes_optimized) bytes ($([math]::Round($s.saved_ratio * 100, 1))%) over $($s.would_optimize) files; $($s.skipped) skipped, $($s.failed) failed."
    "Median wall time $($s.median_wall_ms) ms; peak working set $([math]::Round($s.max_peak_working_set_bytes / 1MB, 1)) MiB (sampled); median $($s.median_ms_per_candidate) ms per candidate."
    "Selections identical across runs: $($s.deterministic)."
    ''
    "Report: $Report"
}
finally {
    Remove-Item Env:SVELPIX_CONFIG_DIR -ErrorAction SilentlyContinue
    $tmp = [IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd([IO.Path]::DirectorySeparatorChar)
    if ((Split-Path $cfg -Parent) -eq $tmp -and (Split-Path $cfg -Leaf) -like 'svelpix-bench-cfg-*') {
        Remove-Item -LiteralPath $cfg -Recurse -Force -ErrorAction SilentlyContinue
    }
}
