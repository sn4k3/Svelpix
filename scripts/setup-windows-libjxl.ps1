# Use the LLVM and Ninja installations on the hosted Windows image.
param([ValidateSet('x64', 'arm64')][string]$Arch = 'x64')

$ErrorActionPreference = 'Stop'
$llvm = Join-Path $env:ProgramFiles 'LLVM\bin'
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (!$vs) { throw 'Visual Studio C++ tools were not found.' }
$tools = Get-ChildItem (Join-Path $vs 'VC\Tools\MSVC') -Directory | Sort-Object Name -Descending | Select-Object -First 1
$linker = Join-Path $tools.FullName "bin\Hostx64\$Arch"
foreach ($path in @((Join-Path $llvm 'clang-cl.exe'), (Join-Path $llvm 'libclang.dll'), (Join-Path $linker 'link.exe'))) {
    if (!(Test-Path -LiteralPath $path -PathType Leaf)) { throw "Required native tool missing at $path" }
}
Get-Command ninja -ErrorAction Stop | Out-Null

# The MSVC STL rejects older Clang releases (MSVC 14.52 requires Clang 22 or
# newer, STL1000), which libjxl's CMake reports as missing atomics. Replace an
# older image LLVM with a pinned release.
$minimumClang = 22
$pinnedLlvm = '23.1.3'
function Get-ClangMajor {
    $banner = & (Join-Path $llvm 'clang-cl.exe') --version | Select-Object -First 1
    if ($banner -notmatch 'clang version (\d+)\.') { throw "Unrecognized clang-cl version: $banner" }
    [int]$Matches[1]
}
if ((Get-ClangMajor) -lt $minimumClang) {
    choco upgrade llvm --version $pinnedLlvm --allow-downgrade --yes --no-progress
    if ($LASTEXITCODE -ne 0) { throw "Installing LLVM $pinnedLlvm failed with exit code $LASTEXITCODE" }
    $major = Get-ClangMajor
    if ($major -lt $minimumClang) { throw "clang-cl $major is still older than $minimumClang after installing LLVM $pinnedLlvm" }
}
$linker | Out-File -LiteralPath $env:GITHUB_PATH -Append -Encoding utf8
$llvm | Out-File -LiteralPath $env:GITHUB_PATH -Append -Encoding utf8
if ($Arch -eq 'arm64') {
    # The wrapper chooses Ninja, so no Visual Studio -A argument selects the target.
    # rav1e also needs Clang to assemble its ARM64 .S sources.
    'CCC_OVERRIDE_OPTIONS=^--target=aarch64-pc-windows-msvc' | Out-File -LiteralPath $env:GITHUB_ENV -Append -Encoding utf8
    'CC_aarch64_pc_windows_msvc=clang-cl' | Out-File -LiteralPath $env:GITHUB_ENV -Append -Encoding utf8
}
