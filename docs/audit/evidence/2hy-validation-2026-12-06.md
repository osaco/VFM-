# 2HY validation evidence — 6-7 Dec 2026 (this host)

Env: CARGO_TARGET_DIR=D:/vfm-build/vfm-2hy · CARGO_INCREMENTAL=0 · TMP/TEMP=D:\tmp ·
LIBVLC_PATH=vendor\libvlc (9 files, libvlc.dll present) · crt_math_shim.lib present
(12,340,784 B, written 19 Nov) · sqlite3.dll in target/release/deps (was missing;
copied from vendor/sqlite/lib, SHA256 4B59D3CDED9DC1608544160F3B4B10AC974C6AC0D6FFC23064E5F4C8DBD05AEA) ·
target total 4.64 GB (debug/deps 1,694 files, release/deps 1,933 files).

## Commands and exit codes (all -j 1)

| Step | Command | Exit |
|---|---|---|
| generators ×3 | `python tools/generate_strings.py --check` / `generate_theme.py --check` / `generate_icons.py --check` | 0 / 0 / 0 ("current" ×3) |
| fmt | `cargo fmt --all -- --check` | 0 |
| clippy | `cargo clippy --release --workspace --all-targets -j 1 -- -D warnings` | 0 (1m 12s, warm) |
| test | `cargo test --release --workspace -j 1` | **0 — 340 passed, 0 failed, 0 ignored** |

## Test totals (full named output: test-release-full.log)

| Suite | Result |
|---|---|
| vfm-app | 108 passed / 0 failed / 0 ignored |
| vfm-core | 213 passed / 0 failed / 0 ignored (named: machine, opensubtitles, state, snapshot, subtitle_sync, store, …) |
| platform | 9 passed / 0 failed (named: a_platform_error_names_the_call_and_its_code, missing_clipboard_is_not_an_error) |
| vlc-wrapper | 10 passed / 0 failed |
| **Total** | **340 passed / 0 failed / 0 ignored** |

## Host resources

COMMIT_FREE before 4.36 / 23.9 GB → after 4.99 GB · D: free before 10.02 GB →
after 9.99 GB (abort thresholds: D: < 500 MB or OOM — neither hit). Full logs in
this directory: `clippy-release.log`, `test-release-full.log`.
