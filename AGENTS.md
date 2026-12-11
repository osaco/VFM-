# AGENTS.md — VFM (the one canonical tree)

Windows media player: Rust + Slint + libVLC 3.0.24, workspace, branch `merge/v2`.
**This directory is the only tree that may be written to.** `D:\تجاربي\VLC MAINE` is a frozen
asset source (tag `asset-freeze-2026-12-09`): read from it, never write to it.

## The gate (the only legal build path)

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/gate.ps1
# = generate_theme --check, fmt --check, clippy --locked -D warnings, test --locked, build --locked
```

- Never invoke `cargo` directly on this host: the linker (`link.exe`) and `LIB` are set up inside
  `gate.ps1`, and a bare `cargo build` fails on missing CRT startup symbols. This has already cost
  three wasted rounds.
- Do **not** set `CARGO_TARGET_DIR`. The target is `D:/vfm-build/vfm-unified-target`, declared in
  `.cargo/config.toml` (moved off `C:` on 2026-12-12, when the system volume ran out of space).
- The gate seeds `sqlite3.dll` before tests from the repo's own `vendor/sqlite/lib`; a test binary
  that dies with `0xC0000135` is the DLL, not a test failure.
- libVLC runtime: `tools/provision-vlc.ps1` (pinned, hash-verified). `vendor/libvlc` is gitignored.
- No green gate → no commit. No uncommitted work overnight: bank a patch to `D:\vfm-bank\<date>\`
  first (this host has a documented deletion history, VFM-020).

## Priorities (in this order)

1. **A practical player first** (F1–F10 in `docs/audit`): stable playback, 8h no-exit, watchdog
   port, Arabic-layout hotkeys 32/32, embedded library without UI-thread IO, subtitles end-to-end,
   settings that persist, clean shutdown.
2. **Design parity second**, screen by screen, against a registry — never one global SSIM number.

## Architecture (per `CLAUDE.md`, which is the long form)

- `crates/vlc-wrapper` — libVLC FFI via libloading; `crates/platform` — Win32/OS services;
  `crates/core` — state/library/settings (unsafe-free); `crates/app` — Slint UI + wiring.
- Never call libVLC inside lock/unlock/display callbacks; never block the UI thread on libVLC or
  file IO (panel search filters an in-memory snapshot, it does not rescan a folder).
- State changes only after the engine confirms (Playing only after libVLC reports success).

## Hard rules

- Colors and metrics come from `design/tokens.md` → `tools/generate_theme.py` → `theme.slint`.
  No literal color in any other `.slint` (content-only literals carry `// content, not theme`).
- Every UI string goes through the i18n layer; English + Arabic with RTL mirroring.
- One drag system, one `VideoEvent` identity, one `MediaRef`; no duplicated paths.
- Branding in one brand module; no VLC name or cone logo.
- No `let _ =` on fallible calls; no fake/sample data in the user path; no silently disabled control.
- Scope: nothing beyond `design/SPEC.md`; reverse playback is impossible (libVLC) and out of scope.

## Porting from MAINE

Only through `PORT_MANIFEST.md`: one row per file (source path, source blob SHA, adaptation, test).
No `git merge`, no `cherry-pick` — the roots differ.
