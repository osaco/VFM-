# Environment: where build output and temp files live

This machine has two nearly-full fixed volumes, so build output has to live somewhere with
room — but "one directory for everything" turned out to be actively harmful. This page
records the measurements, the layout, and the incident that shaped it.

## The incident this layout fixes

The first attempt put build output in a **shared** user-level directory
(`%USERPROFILE%\.cargo\config.toml` → `[build] target-dir`). That applies to *every* Cargo
project on the machine, and two checkouts here both build a binary called `VFM.exe`. Result,
observed directly:

```text
$ D:\vfm-run\VFM.exe --no-single-instance --data-dir … testdata\1080p60.mp4
Video For Me VFM — Starting...
Argument error: unknown option: --no-single-instance      ← not this project's binary
```

A sibling project's 83 MB `VFM.exe` had overwritten this project's 55 MB one in the shared
`target/debug/`. Every rebuild then also rebuilt the other project's crates (10-12 minutes
instead of ~1), and a test run could silently exercise the wrong application.

**Therefore: the target directory is per-project and lives in this repo's
`.cargo/config.toml`.** Each checkout names its own directory; nothing is shared.

## Current settings

| what | value | where it is set |
|---|---|---|
| Cargo target dir | `D:/vfm-build/vfm-2hy` (per project) | repo `.cargo/config.toml`, `[build] target-dir` |
| CI target dir | `${{ github.workspace }}\target` | `.github/workflows/build.yml`, `CARGO_TARGET_DIR` |
| `TEMP` / `TMP` | `D:\vfm-tmp` | user environment variables (persisted) |
| Dev/test debuginfo | `0` | user env `CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_PROFILE_TEST_DEBUG=0` |
| Crash dumps | `VFM_DUMP_DIR` if set, else `<profile>/dumps` | app runtime; the close-safety harness points it at `D:\vfm-dumps` |

Verify what Cargo actually uses rather than trusting the table:

```powershell
cargo metadata --format-version 1 --no-deps | ConvertFrom-Json | Select-Object target_directory
```

The CI override matters: without it a runner would try to use `D:/vfm-build/vfm-2hy`,
which does not exist there. With `CARGO_TARGET_DIR` set in the workflow, the host-specific
path never has to exist outside this machine.

## Why debuginfo is 0 here

With the default `debug=2`, one profile of this dependency graph (Slint especially) produced
about **6 GB**, which does not fit in the space available. `debug=0` brings a full build to
roughly 2.4 GB.

Trade-off, stated so nobody is surprised later: panic backtraces lose line numbers. Crash
triage instead relies on:

- `logs/lifecycle.log` — the last stage the process reached, **flushed per stage**;
- `dumps/fatal.log` — exception code and faulting address from the top-level filter;
- `dumps/*.dmp` — full-memory dumps when the filter fires (skipped if the volume has under
  2 GiB free, so a diagnostic can never fill a disk).

Rebuild with line info for one investigation without changing host settings:

```powershell
$env:CARGO_PROFILE_DEV_DEBUG = "2"; cargo build -j 2 -p vfm-app
```

Needs roughly 6 GB free on the target volume; check first.

## Consequences for the tools in this repo

- `target/release/VFM.exe` no longer exists next to the sources. Tools must resolve the
  binary through Cargo; `scripts/ssim_benchmark.py` and `tools/close_stress.py` both ask
  `cargo metadata` and accept `--exe` as an override.
- **Check the binary is really ours** before trusting a UI run. Cheap identity test:

  ```powershell
  (Get-Item target\debug\VFM.exe).Length / 1MB     # ~55 MB for this project
  & target\debug\VFM.exe --help | Select-String 'no-single-instance'
  ```

- `cargo test` still needs `sqlite3.dll` beside the test executables:

  ```powershell
  New-Item -ItemType Directory -Force 'D:\vfm-build\vfm-2hy\debug\deps' | Out-Null
  Copy-Item vendor\sqlite\lib\sqlite3.dll 'D:\vfm-build\vfm-2hy\debug\deps\' -Force
  ```

## Reproduce on a fresh machine

```powershell
# temp off the full volume
[Environment]::SetEnvironmentVariable('TEMP','D:\vfm-tmp','User')
[Environment]::SetEnvironmentVariable('TMP','D:\vfm-tmp','User')

# cap artifact size (see the trade-off above)
[Environment]::SetEnvironmentVariable('CARGO_PROFILE_DEV_DEBUG','0','User')
[Environment]::SetEnvironmentVariable('CARGO_PROFILE_TEST_DEBUG','0','User')
```

The target directory needs no host step: it is in the repo's `.cargo/config.toml`. On a
machine without `D:`, edit that path (or set `CARGO_TARGET_DIR`) — that is the one line the
file exists for.

## Reverting

Delete the `[build]` block from the repo `.cargo/config.toml` and the three user environment
variables; the workspace then behaves exactly as CI does.
