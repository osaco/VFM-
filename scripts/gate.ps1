# gate.ps1 - the canonical acceptance gate (WP-00 CI).
# cargo fmt --check + clippy -D warnings + test + release build, low parallelism.
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
cargo fmt --all -- --check
if ($LASTEXITCODE -ne 0) { cargo fmt --all; cargo fmt --all -- --check }
if ($LASTEXITCODE -ne 0) { exit 1 }
cargo clippy --release --workspace --all-targets -j 1 -- -D warnings
if ($LASTEXITCODE -ne 0) { exit 1 }
cargo test --release --workspace -j 1
if ($LASTEXITCODE -ne 0) { exit 1 }
cargo build --release -p vfm-app
if ($LASTEXITCODE -ne 0) { exit 1 }
"GATE: ALL GREEN"
