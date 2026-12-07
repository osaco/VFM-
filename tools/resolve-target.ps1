# resolve-target.ps1 — ONE target-dir resolver for every script and probe.
# Root cause it kills (the recurring measurement-error class): the multi-target
# topology (junction <repo>/target -> D:\vfm-target + global config + per-project
# config + clone-specific targets) produced three false findings in one week
# (DLL copied to the wrong tree, "2HY never built here", "VFM.exe deleted").
#
# Resolution order (cargo semantics):
#   1. CARGO_TARGET_DIR env (explicit override wins)
#   2. .cargo/config.toml [build] target-dir (per-project, e.g. D:/vfm-build/vfm-2hy)
#   3. FAIL-CLOSED: <repo>/target is a JUNCTION in this repo (VFM-012/017) — refuse.
#
# Usage:
#   . $PSScriptRoot\resolve-target.ps1
#   $dir = Get-ResolvedTargetDir                      # the effective target dir
#   Write-EvidenceHeader -ArtifactPath $exe -Label "clean-checkout build"
#
# Both helpers THROW on ambiguity instead of guessing — the resolver never
# returns a junction, never returns a path it did not verify.

param()

$script:RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path

function Get-ResolvedTargetDir {
    # 1) explicit env override (cargo: env beats config)
    $envDir = $env:CARGO_TARGET_DIR
    if ($envDir -and $envDir.Trim() -ne '') {
        $candidate = [System.IO.Path]::GetFullPath($envDir)
        Assert-NotJunction $candidate 'CARGO_TARGET_DIR'
        return $candidate
    }

    # 2) per-project .cargo/config.toml [build] target-dir
    $cfg = Join-Path $script:RepoRoot '.cargo\config.toml'
    if (Test-Path -LiteralPath $cfg) {
        $m = Select-String -LiteralPath $cfg -Pattern '^\s*target-dir\s*=\s*"([^"]+)"' | Select-Object -First 1
        if ($m) {
            $raw = $m.Matches[0].Groups[1].Value
            if ($raw -match '^\$\{env:([^}]+)\}$') {
                $ev = [Environment]::GetEnvironmentVariable($Matches[1])
                if ($ev) { $raw = $ev }
            }
            $candidate = if ([System.IO.Path]::IsPathRooted($raw)) {
                [System.IO.Path]::GetFullPath($raw)
            } else {
                [System.IO.Path]::GetFullPath((Join-Path $script:RepoRoot $raw))
            }
            Assert-NotJunction $candidate '.cargo/config.toml target-dir'
            return $candidate
        }
    }

    # 3) FAIL-CLOSED: the bare <repo>/target is a junction in this repo family.
    throw (@"
resolve-target: no usable target directory could be resolved safely.
  - CARGO_TARGET_DIR is unset
  - .cargo/config.toml has no [build] target-dir
  - '$(Join-Path $script:RepoRoot 'target')' is a JUNCTION (VFM-012/017) and is
    refused by design: building/copying through it routed builds to the wrong
    volume three times this week and produced three false findings.
Set CARGO_TARGET_DIR explicitly or add [build] target-dir to .cargo/config.toml.
"@)
}

function Assert-NotJunction {
    param([string]$Path, [string]$Source)
    if (-not (Test-Path -LiteralPath $Path)) { return }   # fresh target: created on demand
    $item = Get-Item -LiteralPath $Path -Force
    if ($item.LinkType) {
        throw "resolve-target: '$Path' (from $Source) is a $($item.LinkType) -> $($item.Target). Refusing: this repo family routes <repo>/target through a junction (VFM-012/017) and three false findings came from exactly this."
    }
}

function Write-EvidenceHeader {
    # Evidence header for every runtime artifact: exe path + SHA256 + resolved
    # target-dir (+ size + mtime). Returns the header as an object AND prints it.
    param(
        [Parameter(Mandatory)][string]$ArtifactPath,
        [string]$Label = 'runtime artifact'
    )
    $resolved = Get-ResolvedTargetDir
    $item = Get-Item -LiteralPath $ArtifactPath
    $sha = (Get-FileHash -LiteralPath $ArtifactPath -Algorithm SHA256).Hash
    $header = [ordered]@{
        label              = $Label
        artifact           = $item.FullName
        sha256             = $sha
        size_bytes         = $item.Length
        mtime              = $item.LastWriteTime.ToString('yyyy-MM-dd HH:mm:ss')
        resolved_target    = $resolved
        recorded_at        = (Get-Date).ToString('yyyy-MM-dd HH:mm:ss')
    }
    $header.GetEnumerator() | ForEach-Object { Write-Output ('{0}: {1}' -f $_.Key, $_.Value) }
    return $header
}
