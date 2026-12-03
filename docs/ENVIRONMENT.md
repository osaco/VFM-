# Environment: where build output and temp files live

This machine has **two nearly-full fixed volumes** and no spare one, so "move it off the
full drive" is a moving target. The rule used here is: build output and temp files live on
whichever volume currently has room, measured before moving — never assumed.

Measured while making the decision (`Get-PSDrive C,D`), then re-measured afterwards:

| volume | capacity | free before | free after the move |
|---|---|---|---|
| C: | 258 GB | 8.3 GB | 7.6 GB |
| D: (project drive) | 195 GB | 4.5 GB | 10.7 GB |

Why the decision is what it is: the project drive was the full one (4.5 GB free) *because*
11.3 GB of stale build output sat in it. Deleting that made D: the roomy volume. An initial
attempt to park artifacts on C: ran C: down to 0.01 GB and failed the linker with
`no space on device`; that attempt was reversed and the numbers above are the result. Both
volumes now have room, and artifacts stay on **D:** because that is where the repository and
the free space are.

## Current settings

| what | value | where it is set |
|---|---|---|
| Cargo target dir | `D:\vfm-build\target` | user config `%USERPROFILE%\.cargo\config.toml`, `[build] target-dir` |
| `TEMP` / `TMP` | `D:\vfm-tmp` | user environment variables (persisted) |
| Dev/test debuginfo | `0` | user env `CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_PROFILE_TEST_DEBUG=0` |
| Crash dumps | `VFM_DUMP_DIR` if set, else `<profile>/dumps` | app runtime; the close-safety harness points it at `D:\vfm-dumps` |

Verify what Cargo actually uses rather than trusting the table:

```powershell
cargo metadata --format-version 1 --no-deps | ConvertFrom-Json | Select-Object target_directory
```

## Why debuginfo is 0 here

With the default `debug=2`, one profile of this dependency graph (Slint especially) produced
about **6 GB**, which does not fit in the space available on either volume. `debug=0` brings
a full build to ~2.4 GB and fits.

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

## Reproduce on a fresh machine

```powershell
# 1. point build output at the roomy volume
$cfg = "$env:USERPROFILE\.cargo\config.toml"
@"

[build]
target-dir = "D:\\vfm-build\\target"
"@ | Add-Content $cfg

# 2. temp off the full volume
[Environment]::SetEnvironmentVariable('TEMP','D:\vfm-tmp','User')
[Environment]::SetEnvironmentVariable('TMP','D:\vfm-tmp','User')

# 3. cap artifact size (see the trade-off above)
[Environment]::SetEnvironmentVariable('CARGO_PROFILE_DEV_DEBUG','0','User')
[Environment]::SetEnvironmentVariable('CARGO_PROFILE_TEST_DEBUG','0','User')
```

New shells pick these up; an already-running agent or terminal keeps its old values, so
prefix long-lived commands with `$env:TEMP='D:\vfm-tmp'; $env:TMP='D:\vfm-tmp'`.

## Consequences for the tools in this repo

- `target/release/VFM.exe` no longer exists next to the sources. Tools that hard-code
  `target/release/...` must resolve the binary through Cargo. `scripts/ssim_benchmark.py`
  and `tools/close_stress.py` both ask `cargo metadata` and accept `--exe` as an override.
- `cargo test` still needs `sqlite3.dll` beside the test executables:

  ```powershell
  Copy-Item vendor\sqlite\lib\sqlite3.dll "D:\vfm-build\target\debug\deps\" -Force
  ```

- CI is unaffected: no user config, so it keeps `./target` and full debuginfo.

## Reverting

Remove the `[build]` block from the user cargo config and the four user environment
variables; the workspace then behaves exactly as CI does.
