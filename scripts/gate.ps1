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
    # The bootstrap source is provided by the operator via VFM_MAINE_BOOTSTRAP
    # (the local MAINE checkout's bootstrapped SDK copy). No literal path.
    $bootstrapSrc = $env:VFM_MAINE_BOOTSTRAP
    if (-not $bootstrapSrc -or -not (Test-Path -LiteralPath $bootstrapSrc)) {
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
python tools/generate_theme.py --check
if ($LASTEXITCODE -ne 0) { exit 1 }
cargo fmt --all -- --check
if ($LASTEXITCODE -ne 0) { cargo fmt --all; python tools/generate_theme.py --check
if ($LASTEXITCODE -ne 0) { exit 1 }
cargo fmt --all -- --check }
if ($LASTEXITCODE -ne 0) { exit 1 }
cargo clippy --locked --release --workspace --all-targets -j 1 -- -D warnings
if ($LASTEXITCODE -ne 0) { exit 1 }
# Seed sqlite3.dll beside the test binaries: they statically import it and a
# fresh target otherwise fails with STATUS_DLL_NOT_FOUND (0xC0000135). The
# source is THIS repo's committed, official-pinned vendor copy (4B59D3CD...).
# The target dir comes from this repo's own .cargo/config.toml (the gate
# child process has no CARGO_TARGET_DIR env of its own).
$configTarget = (Select-String -LiteralPath (Join-Path $root ".cargo\config.toml") -Pattern 'target-dir\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
$sqliteSrc = Join-Path $root "vendor\sqlite\lib\sqlite3.dll"
foreach ($dst in (Join-Path $configTarget "release\deps"), (Join-Path $configTarget "release")) {
    if ((Test-Path -LiteralPath $dst) -and (Test-Path -LiteralPath $sqliteSrc)) {
        Copy-Item -LiteralPath $sqliteSrc -Destination (Join-Path $dst "sqlite3.dll") -Force
    }
}
Write-Host "gate: sqlite3.dll runtime seeded"
cargo test --locked --release --workspace -j 1
if ($LASTEXITCODE -ne 0) { exit 1 }
cargo build --locked --release -p vfm-app
if ($LASTEXITCODE -ne 0) { exit 1 }
"GATE: ALL GREEN"
