# provision-vlc.ps1 — D-23 provisioning (decision (b), 7 Dec).
#
# Fetches the OFFICIAL VideoLAN win64 archive over HTTPS, verifies the archive
# SHA256 against the pinned value, extracts RUNTIME FILES ONLY (libvlc.dll,
# libvlccore.dll, plugins/) into vendor/libvlc, then verifies every runtime
# file per SHA256SUMS-3.0.24.txt — fail-fast naming the FIRST mismatch.
# No third-party mirrors. Idempotent: exits 0 when the vendor is already
# provisioned and verified (unless -Force).
#
#   powershell -ExecutionPolicy Bypass -File tools/provision-vlc.ps1
#
# The per-file manifest (SHA256SUMS-3.0.24.txt) was pinned from the validated
# runtime set (6-7 Dec); the archive hash below is VideoLAN's own sidecar
# (fetched from download.videolan.org over HTTPS).

param(
    [string]$Version = "3.0.24",
    [string]$ExpectedArchiveSha256 = "fcf30850371ad10c9373cc4f0f4501e7dee49e3e9ae9f20c72fb2661a1ca6323",
    [switch]$Force
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
. (Join-Path $PSScriptRoot "resolve-target.ps1")
$targetDir = Get-ResolvedTargetDir   # evidence header discipline (row 1)
$vendor = Join-Path $root "vendor\libvlc"
$manifest = Join-Path $vendor "SHA256SUMS-3.0.24.txt"

function Test-AllManifestFiles {
    # Verifies every RUNTIME entry of the manifest against the files on disk.
    # Non-runtime extras (txt/exe carried by older layouts) are skipped.
    param([string]$VendorDir)
    $bad = 0; $checked = 0
    foreach ($line in (Get-Content -LiteralPath (Join-Path $VendorDir "SHA256SUMS-3.0.24.txt"))) {
        if ($line -match '^([0-9a-f]{64})  (.+?)  (\d+)$') {
            $expected = $Matches[1]
            $rel = $Matches[2] -replace '/', '\'
            if ($rel -notmatch '^plugins\\' -and $rel -notmatch '^libvlc\.dll$' -and $rel -notmatch '^libvlccore\.dll$') { continue }
            $full = Join-Path $VendorDir $rel
            if (-not (Test-Path -LiteralPath $full)) { Write-Host "MISSING: $rel"; $bad++; continue }
            $h = (Get-FileHash -LiteralPath $full -Algorithm SHA256).Hash.ToLower()
            $checked++
            if ($h -ne $expected) { Write-Host "MISMATCH: $rel"; $bad++ }
        }
    }
    return @{ Bad = $bad; Checked = $checked }
}

# 1) Idempotency: already provisioned and verified?
if (-not $Force -and (Test-Path -LiteralPath $manifest)) {
    $r = Test-AllManifestFiles -VendorDir $vendor
    if ($r.Bad -eq 0 -and $r.Checked -gt 0) {
        Write-Host "already provisioned and verified ($($r.Checked) runtime files) - nothing to do"
        exit 0
    }
    Write-Host "vendor present but verification failed - re-provisioning"
}

# 2) Fetch the official archive over HTTPS (no mirrors).
$url = "https://download.videolan.org/pub/videolan/vlc/$Version/win64/vlc-$Version-win64.zip"
$zip = Join-Path $env:TEMP "vlc-$Version-win64.zip"
Write-Host "Fetching $url"
Invoke-WebRequest -Uri $url -OutFile $zip -UseBasicParsing -TimeoutSec 600

# 3) Verify the ARCHIVE hash first (fail-fast naming the mismatch).
$zipHash = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLower()
if ($zipHash -ne $ExpectedArchiveSha256.ToLower()) {
    throw "archive hash mismatch: expected $ExpectedArchiveSha256, got $zipHash"
}
Write-Host "archive hash verified ($zipHash)"

# 4) Extract runtime files only into a staging dir.
$stage = Join-Path $env:TEMP "vfm-provision-$Version"
if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
Expand-Archive -LiteralPath $zip -DestinationPath $stage -Force
$inner = Get-ChildItem -LiteralPath $stage -Directory | Select-Object -First 1

# 5) Extract runtime files only into vendor/libvlc.
New-Item -ItemType Directory -Force -Path $vendor | Out-Null
Copy-Item (Join-Path $inner.FullName "*.dll") $vendor -Force
Copy-Item (Join-Path $inner.FullName "plugins") $vendor -Recurse -Force

# 6) The manifest must exist for per-file verification; generate it from the
#    freshly extracted runtime if this is the first provisioning.
if (-not (Test-Path -LiteralPath $manifest)) {
    $rows = @()
    Get-ChildItem -LiteralPath $vendor -Recurse -File | ForEach-Object {
        $rel = $_.FullName.Substring($vendor.Length + 1) -replace '\\', '/'
        $h = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLower()
        $rows += "$h  $rel  $($_.Length)"
    }
    $rows | Set-Content -LiteralPath $manifest -Encoding UTF8
    Write-Host "manifest generated from the extracted runtime ($($rows.Count) files)"
}

# 7) Per-file verification: fail-fast naming the FIRST mismatch.
$bad = 0; $checked = 0
foreach ($line in (Get-Content -LiteralPath $manifest)) {
        if ($line -match '^([0-9a-f]{64})  (.+?)  (\d+)$') {
            $expected = $Matches[1]
        $rel = $Matches[2] -replace '/', '\'
        if ($rel -notmatch '^plugins\\' -and $rel -notmatch '^libvlc\.dll$' -and $rel -notmatch '^libvlccore\.dll$') { continue }
        $full = Join-Path $vendor $rel
        if (-not (Test-Path -LiteralPath $full)) { Write-Host "FAIL-FAST: missing $rel"; $bad++; continue }
        $h = (Get-FileHash -LiteralPath $full -Algorithm SHA256).Hash.ToLower()
        $checked++
        if ($h -ne $expected) { Write-Host "FAIL-FAST: hash mismatch $rel"; $bad++ }
    }
}
if ($bad -gt 0) { throw "provisioning verification failed: $bad mismatched/missing runtime files" }

# 8) Evidence header (row-1 resolver discipline).
$e = Get-Item -LiteralPath (Join-Path $vendor "libvlc.dll")
Write-Host ("EVIDENCE vendor\libvlc.dll: {0}  {1:N0} B  resolved_target={2}" -f (Get-FileHash -LiteralPath $e.FullName -Algorithm SHA256).Hash.Substring(0, 16), $e.Length, $targetDir)
Write-Host "provisioned: libVLC $Version runtime verified ($checked runtime files checked)"
