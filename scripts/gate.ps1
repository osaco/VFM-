# gate.ps1 - the canonical acceptance gate (WP-00 CI).
# cargo fmt --check + clippy -D warnings + test + release build, low parallelism.
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot

# --- SDK import libs bootstrap (WP-00/WP-01: comctl32.lib et al.) ---
# The Microsoft-shipped import libraries live out-of-tree (gitignored, 105 MB).
# A clean clone bootstraps them from the local MAINE bootstrap copy and verifies
# every file against the committed 481-entry manifest. On a foreign machine the
# prerequisite is an installed Windows SDK (the um/x64 import libs).
$sdkLibs = Join-Path $root "third_party\windows-sdk-x64\c\um\x64"
$sdkManifest = Join-Path $root "tools\windows-sdk-um-x64-SHA256SUMS.txt"
if (-not (Test-Path -LiteralPath (Join-Path $sdkLibs "ComCtl32.Lib"))) {
    $bootstrapSrc = "D:\تجاربي\VLC MAINE\third_party\windows-sdk-x64\c\um\x64"
    if (-not (Test-Path -LiteralPath $bootstrapSrc)) {
        throw "SDK import libs missing at $sdkLibs and no bootstrap source at $bootstrapSrc - install the Windows SDK um libs"
    }
    New-Item -ItemType Directory -Force -Path $sdkLibs | Out-Null
    Copy-Item -Path (Join-Path $bootstrapSrc "*") -Destination $sdkLibs -Force
    Write-Host "gate: SDK import libs bootstrapped from the local MAINE copy"
}
$bad = 0; $checked = 0
foreach ($line in (Get-Content -LiteralPath $sdkManifest)) {
    if ($line -match '^([0-9a-f]{64})  (.+)$') {
        $full = Join-Path $sdkLibs $Matches[2]
        if (-not (Test-Path -LiteralPath $full)) { Write-Host "SDK MISSING: $($Matches[2])"; $bad++; continue }
        $h = (Get-FileHash -LiteralPath $full -Algorithm SHA256).Hash.ToLower()
        $checked++
        if ($h -ne $Matches[1]) { Write-Host "SDK MISMATCH: $($Matches[2])"; $bad++ }
    }
}
if ($bad -gt 0) { throw "SDK import libs failed verification: $bad of $checked" }
Write-Host "gate: SDK import libs verified ($checked files)"

# --- the MSVC/SDK link environment (the MAINE build-local.ps1 pattern) ---
# The CRT and the SDK import libraries are out-of-tree; the real MSVC
# link.exe resolves them through LIB (rust-lld cannot pull the static CRT
# startup helpers like __chkstk from an archive that is not on its line).
$sdkRoot = Join-Path $root "third_party\windows-sdk-x64"
$vcRoot = "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Tools\MSVC"
$vc = Get-ChildItem -LiteralPath $vcRoot -Directory | Sort-Object Name -Descending | Select-Object -First 1
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER = Join-Path $vc.FullName 'bin\Hostx64\x64\link.exe'
$env:LIB = (Join-Path $sdkRoot 'c\ucrt\x64') + ';' + (Join-Path $sdkRoot 'c\um\x64') + ';' + (Join-Path $vc.FullName 'lib\x64')
Write-Host "gate: link env ready (linker=$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER)"

Set-Location $root
cargo fmt --all -- --check
if ($LASTEXITCODE -ne 0) { cargo fmt --all; cargo fmt --all -- --check }
if ($LASTEXITCODE -ne 0) { exit 1 }
cargo clippy --locked --release --workspace --all-targets -j 1 -- -D warnings
if ($LASTEXITCODE -ne 0) { exit 1 }
cargo test --locked --release --workspace -j 1
if ($LASTEXITCODE -ne 0) { exit 1 }
cargo build --locked --release -p vfm-app
if ($LASTEXITCODE -ne 0) { exit 1 }
"GATE: ALL GREEN"
