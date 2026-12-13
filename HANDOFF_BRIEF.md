# VFM — Handoff brief for the next engineer/agent

## 0. Read this first

You are picking up a **Windows-only desktop media player** (VFM — "Video For Me") built in
**Rust + Slint + libVLC 3.0.24**. The main working thread (T3 thread
`[هلا](t3-thread://v2/cf82df61-5838-44db-98a9-31dfc1a8d40c/fa8c5521-8321-45a0-a0b1-c0b98c935380)`)
ran out of provider budget mid-task. Your job is to **finish the in-progress work, gate it,
commit it, and write the audit doc** — then stop.

This brief is self-contained. You do not need to read the main thread. Everything you need is
below and in the repo.

---

## 1. The project

- **Repo (writable):** `D:\تجاربي\VFM unified` — branch `merge/v2`.
- **Frozen reference (read-only):** `D:\تجاربي\VLC MAINE` tagged `asset-freeze-2026-12-09`.
- **Backup bank:** `D:\vfm-bank\2026-12-09\` and `D:\vfm-bank\2026-12-11\` (SHA256SUMS).
- **Cargo workspace**, edition 2024, Rust 1.95+. Crates:
  - `crates/vlc-wrapper` — all `unsafe`/FFI; loads `libvlc.dll` at runtime via libloading.
  - `crates/core` (`player-core`) — state, playlist, library, settings, hotkeys, i18n, brand. No unsafe.
  - `crates/app` (`player-app`) — Slint UI, engine wiring, DnD, GPU path. Bins: `vfm`, `spike`.
- **Design sources of truth:** `design/SPEC.md`, `design/*.png`, `design/tokens.md`.
- **Read `AGENTS.md` and `CLAUDE.md` at the repo root before editing anything.** Hard rules
  are summarised in §6 below.

### The gate (must pass before every commit)

```powershell
powershell -NoProfile -File scripts/build-local.ps1 -Action Verify
# = cargo fmt --all -- --check && cargo clippy --workspace --all-targets -D warnings && cargo test --workspace
```

- Plain `cargo` works only if MSVC + Windows SDK are installed; `build-local.ps1` bootstraps
  the SDK into `third_party/` and sets `LIB`/linker env. **Prefer it.**
- Last green gate (committed): **394 tests** (126 app + 235 core + 9 platform + 24 wrapper)
  — see `docs/audit/PHASE1-F6F8-2026-12-11.md` §7.

### Target-dir hazard (D-17b)

`<repo>\target` is a Windows junction → `D:\vfm-target`. If `CARGO_TARGET_DIR` is unset,
every build writes through the junction onto `D:` and can fill it to zero bytes. **Always
set `$env:CARGO_TARGET_DIR='D:\vfm-build\target'` before any cargo or deploy command**, and
check `D:` free space first. `D:\vfm-target` must stay empty. Deleting anything under either
path needs fresh explicit user approval every time.

---

## 2. What is already done (committed)

HEAD is `4a820f9`. The Phase 1 functional-gate items are **all committed**:

| Commit | Item | What |
|---|---|---|
| `5411d54` | Phase 0 | Consolidation, gate 392/0/0, launch evidence, governance (AGENTS/PORT_MANIFEST/test registry) |
| `5e9f7cc` | F9 | OS close (`WM_CLOSE`/Alt+F4) now quits the process, not just hides the window |
| `896b3cb` | F4 | Arabic (Saudi) layout types `B` as a lam-alef ligature; thread-local per-HKL table maps it back. Gate green 393. Docs: `docs/audit/PHASE1-F4-2026-12-10.md`, tool `tools/probe_layout_hotkey.py` |
| `c53d3c3` | F5 | `Ctrl+F` puts the caret in the library search field (public `focus-input()` instead of a property pulse). Docs: `docs/audit/PHASE1-F5-2026-12-10.md`, tool `tools/f5_probe.py` |
| `4a820f9` | F6/F8 | OpenSubtitles end-to-end (TLS pinned to NativeTls+PlatformVerifier, panic-safe worker, real `matrix` search + download + load), settings search wired to Rust, window-only Settings closes cleanly. Gate green 394. Docs: `docs/audit/PHASE1-F6F8-2026-12-11.md`, tool `tools/f6f8_probe.py` |

Each audit doc lives in `docs/audit/PHASE1-*.md` and follows the same shape: what the plan
asked → method → defects found & fixed → measured results → state.

---

## 3. Where it stopped — the in-progress work (NOT committed)

The working tree is dirty on a **new feature: queue repeat/shuffle actually reaching the
engine + end-of-item auto-advance**, plus an in-memory library filter refactor. This is the
"soak/stability" item — proving the player can run for a long time without exiting, and that
the repeat/queue model is wired end to end.

```
 M crates/app/src/library_ui.rs      # in-memory snapshot filter (no SQLite on UI thread)
 M crates/app/src/main.rs            # repeat/shuffle reach the queue; end-of-item policy
 M crates/core/src/lib.rs            # re-export EndAction
 M crates/core/src/queue.rs          # RepeatMode::on_end() -> EndAction { Replay, Advance }
?? tools/soak_probe.py               # long-run harness (untracked)
```

### What the dirty change does (read it before touching)

1. **`crates/core/src/queue.rs`** — new `EndAction` enum (`Replay`, `Advance`) and
   `RepeatMode::on_end()`. Only `One` replays; `Off` and `All` both advance (differing only
   in wrap). Two new unit tests pin it
   (`end_of_item_replays_only_under_repeat_one`,
   `repeat_off_plays_the_whole_queue_then_stops`). `EndAction` is re-exported from
   `crates/core/src/lib.rs`.

2. **`crates/app/src/main.rs`**:
   - On startup, `settings.repeat`/`shuffle` are now applied to the `Queue` (they were
     persisted and displayed but never reached it — so the hotkeys and Settings rows did
     nothing).
   - The repeat/shuffle hotkey handlers now call `queue.set_repeat(...)` /
     `queue.set_shuffle(...)` in addition to persisting.
   - In the UI tick loop (the `slint::Timer` that polls libVLC), a **falling edge**
     (`was_playing && !playing && time_ms + 900 >= length_ms`) fires the end-of-item policy
     once per item:
     - `Replay` → spawn a `vfm-repeat` thread that `stop()`s then `play()`s the ended input
       (libVLC ignores `play()` on an ended input — measured: frozen for 10 min — so `stop()`
       first). `stop()` blocks ~100 ms, so it runs off the UI thread (never block UI on
       libVLC). A 1.2 s single-shot `Timer` re-opens the file via `swap_media` if even that
       didn't resume.
     - `Advance` → `u.invoke_next()` on the UI thread (which advances the queue and loads
       the next item).
   - `auto_advance` setting can veto the hand-over, but an explicit `Repeat One` still wins.

3. **`crates/app/src/library_ui.rs`** — `LibraryController` now keeps an in-memory
   `snapshot` of the current section's unfiltered rows. `set_query`/`set_sort` re-filter
   that snapshot in memory (`refilter`) instead of re-reading SQLite on the UI thread. Only
   `reload` (section change / data change) touches the DB. The `on_library_search_changed`
   / `on_library_sort_changed` handlers in `main.rs` (both player and library window) were
   switched from `refresh_lib(...)` to `push_lib(...)`.

4. **`tools/soak_probe.py`** (new, untracked) — long-run harness. Launches the release
   binary on a throw-away profile with `repeat = "one"`, samples: process alive, UI-thread
   `WM_NULL` ping latency, PrintWindow frame-liveness diff, RSS. At the end posts
   `WM_CLOSE`, asserts the process exits on its own and the log ends `shutdown-complete`.
   Acceptance target is "8 hours without exiting"; the probe supports `--minutes 10` smoke
   runs and `--hours 8`.

### Why the main thread stopped (provider failure, not a code failure)

- Run 29 (opencode, 11:21–11:44) failed: **"Free usage limit reached."**
- Run 30 (hy3, 14:02) failed: **"The agent refused this request."** after the user said
  "كمل" (continue).
- The **code is uncommitted and ungated**. The last successful assistant messages (run 28,
  11:15–11:16) said the fix was proven: "10 clean restarts in 30.5 s steps, 9/9 frame
  blocks moving, RSS 251→256 MB, 0 missed pings." A 10-minute proof was started but cut
  short by stray real input reaching the app (a Settings window opened at 5.6 min → clean
  exit at 11:21:51). The soak probe was then hardened against occlusion/stray windows (see
  `soak_probe.py` `stray_windows` / `foreign_media_sizes` checks).

---

## 4. What you must do — the path to "done"

Work in `D:\تجاربي\VFM unified`. Set the target dir env var first
(`$env:CARGO_TARGET_DIR='D:\vfm-build\target'`). **Do not touch MAINE.**

### Step A — Verify the dirty tree compiles and passes the gate

1. `git status --short` — confirm the 4 dirty + 1 untracked files above (no more, no less).
2. Run the gate: `powershell -NoProfile -File scripts/build-local.ps1 -Action Verify`.
   - If it fails: **read the error**, fix the smallest thing that makes it pass. Do not
     widen the change. The dirty diff is small and surgical; clippy/tests should already be
     close. Watch for: `unused import` on `EndAction`, `let _ =` on fallible calls (banned),
     new magic numbers/colors in `.slint` (must go through `ui/theme.slint` tokens).
   - Record the test count. Expected ≈ 394 + the 2 new queue tests + any library_ui tests =
     **≥ 396**.

### Step B — Run the soak proof on the fresh binary

The gate's final step builds `D:\vfm-build\target\release\VFM.exe` (or the
`CARGO_TARGET_DIR` you set). Point the probe at it.

```powershell
$env:VFM_EXE = "D:\vfm-build\target\release\VFM.exe"   # or wherever the gate built it
$env:LIBVLC_PATH = "<repo>\vendor\libvlc"              # or third_party/vlc-3.0.24
python tools/soak_probe.py --minutes 10 `
    --media D:\vfm-tmp\f5\media\alpha.mp4 `
    --profile D:\vfm-tmp\soak\profile `
    --out D:\vfm-bank\2026-12-11\soak-10m `
    --clip-seconds 30
```

- If `alpha.mp4` isn't staged, stage a short (~30 s) clip at that path first. The probe
  seeds `repeat = "one"` so a single clip keeps looping.
- **Leave the machine alone while it runs.** A stray keypress (Ctrl+I opening Settings,
  etc.) will fail the `no second VFM window was opened` / `nothing else used the player
  window` checks — that's a harness-environment failure, not a code defect. If it happens,
  re-run with the window unobscured and don't touch the keyboard.
- Expected pass criteria (from `soak_probe.py` checks): process stayed up the whole run, 0
  missed pings, p95 < 500 ms, frames kept arriving, RSS flat (late-early < 150 MB), clean
  `WM_CLOSE` exit with `shutdown-complete` in the log, repeat restarts ≥ expected.

If the 10-minute proof passes green, you may optionally attempt the acceptance run
(`--hours 8`) **only if the user asks** — it needs an unattended machine for 8 hours and is
not required to commit the feature.

### Step C — Commit (small commits, one feature each)

After the gate is green and the 10-min proof passes:

1. **Commit 1 — feature:** the queue/repeat/shuffle wiring + end-of-item policy + library
   in-memory filter. Files: `crates/core/src/queue.rs`, `crates/core/src/lib.rs`,
   `crates/app/src/main.rs`, `crates/app/src/library_ui.rs`.
   Suggested message:
   `app: the queue repeat/shuffle reaches the engine and end-of-item auto-advances`
2. **Commit 2 — harness + audit:** `tools/soak_probe.py` +
   `docs/audit/PHASE1-2026-12-11.md` (new — the soak report). Follow the shape of the
   existing `PHASE1-*.md` docs: what the plan asked → method → defects found → measured
   results → state (gate count + evidence paths).
   Suggested message: `docs: the soak harness and the long-run stability proof`

Commit rules: `cargo fmt`, `clippy -D warnings`, `cargo test --workspace` must pass
**before each commit** (the gate already does all three). Never `--no-verify`. Never amend
published commits.

### Step D — Report back and STOP

Reply to the user (in Arabic — they write in Arabic) with:
- the two commit hashes,
- the final gate test count,
- the soak 10-min result line (N/N checks passed, RSS, pings),
- the evidence path under `D:\vfm-bank\2026-12-11\soak-10m\`.

Then **stop**. Do not start the next phase. If anything below is ambiguous, ask the user
before proceeding — see §7.

---

## 5. Open items after this one (do NOT start unless asked)

These are the remaining Phase 1 functional-gate items, in priority order, for context only:

- **F4 re-check on the unified tree** — already done in `896b3cb`; only re-verify if the
  queue change touched hotkey routing (it didn't — it added `queue` clones to the router
  closure, not new bindings).
- **Visual proof of the in-player library rail** (F5 follow-up) — `c53d3c3` covers the
  search focus; the rail/panel visual diff vs `design/*.png` is a separate step.
- **OpenSubtitles RTL/Arabic dialog + DPI other than 125%** — listed under "Not tested" in
  `PHASE1-F6F8-2026-12-11.md` §6.
- **Download-quota exhaustion / rate-limit / real movie-hash match** — same §6.
- **8-hour acceptance soak** — Step B option above.

The phase roadmap lives in `PHASES.md`; phases 0–11 are all "implemented" with known
remainders listed there.

---

## 6. Hard rules (from AGENTS.md / CLAUDE.md — read them in full)

- **Never call libVLC from inside lock/unlock/display frame callbacks; never block the UI
  thread on libVLC.** The repeat-replay path already obeys this (`stop()` runs on its own
  thread). Keep it that way.
- Gates must pass before each commit: `cargo fmt`, `clippy -D warnings`,
  `cargo test --workspace`. Small commits, one feature each.
- **No `let _ =` on fallible calls** — surface errors to the user. No fake/sample data in
  the user path; every visible control is wired or visibly disabled with a reason.
- UI state changes only after the engine confirms (e.g. `Playing` only after libVLC reports
  success).
- Styling only through `ui/theme.slint` tokens — no magic numbers/colors in screens.
- All UI strings go through the i18n layer (`ui/i18n.slint`); English + Arabic with full RTL
  mirroring.
- Branding in ONE brand module (`crates/core/src/brand.rs`); no VLC name or cone logo
  anywhere. Orange accent and cone-shaped volume slider are allowed.
- Clippy lints denied workspace-wide: `undocumented_unsafe_blocks`,
  `unsafe_op_in_unsafe_fn`. All `unsafe` lives in `crates/vlc-wrapper` only.
- Out of scope: reverse playback (libVLC can't), anything not in `SPEC.md`.
- App CLI flags useful for testing: `--idle`, `--no-media`, `--library`,
  `--library-section N`, `--size WxH`, `--dark/--light`, `--settings`.
- Root-level `review-*.log`, `crash-*.patch`, `new-main.rs`, `head-main.rs`, `nul` are
  scratch artifacts — don't reference or "clean up" without asking.
- No CI workflows (`.github/` absent); the gate is local only.
- Deploy to the portable Desktop folder only via `scripts/deploy-desktop.ps1` (hash-checks
  the copied exe). Smoke scripts launch the **deployed** exe, not `target/` — deploy first
  if you want to smoke-test the deployed copy.

---

## 7. When to ask the user

Ask (don't assume) if:
- the gate fails in a way that needs a **design decision** (e.g. a new token, a string, a
  behaviour change beyond the dirty diff's intent);
- the soak proof fails a check that looks like a **real defect** (e.g. memory leak > 150 MB,
  missed pings, frozen frames, dirty exit) rather than a harness-environment issue — quote
  the `report.json` line and the failing check;
- you're tempted to start any item from §5;
- the 8-hour run is desired (it needs an unattended machine).

Otherwise: make the reasonable call, do the work, report, stop.
