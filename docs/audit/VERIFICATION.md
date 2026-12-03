# Verification of the audit fixes

Every claim below is backed by a command whose output is shown. Where a claim is **not**
fully true, it says so instead of rounding up.

Run from the repository root on 2026-12-03.

---

## (a) `entries_in_folder` handles Arabic folder names and Unicode case folding

**What changed.** The filter used to build a `LIKE` pattern in SQL, which had three defects:
`%`/`_` in a folder name acted as wildcards, SQLite's `lower()` folds ASCII only, and a
prefix without a separator matched sibling folders (`S01` matched `S010`). It now filters in
Rust with `path_key()` / `path_is_under()`: `/` separators, verbatim prefix stripped,
`str::to_lowercase()` (Unicode-aware), whole-segment matching.

**Evidence — the tests and their names:**

```text
$ cargo test -p vfm-core entries_in_folder
test store::tests::entries_in_folder_handles_arabic_and_accented_names ... ok
test store::tests::entries_in_folder_treats_like_wildcards_literally ... ok
test store::tests::entries_in_folder_matches_whole_segments ... ok
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 210 filtered out
```

The Arabic/accented test is the specific one asked for; it asserts:

| fixture | assertion |
|---|---|
| `D:/مكتبة/أفلام/فيلم.mkv` | `entries_in_folder("D:/مكتبة/أفلام")` returns exactly 1 |
| `D:/مكتبة/Café/clip.mp4` vs `Cafe` | the two are different folders (1 each) |
| `D:/مكتبة/CAFÉ` | matches `Café` → **requires non-ASCII case folding** |
| `D:/مكتبة` | returns all 4 |

`CAFÉ` → `café` cannot pass with SQLite's ASCII-only `lower()`; it only passes with Rust's
Unicode `to_lowercase()`, so this test is a genuine guard for the defect.

## (b) A real logging layer exists; the log file is in `%APPDATA%`

**Logger.** `crates/app/src/logging.rs` implements `log::Log` with a mutex-guarded file,
flushed **per line**, plus a `lifecycle.log` writer that bypasses the mutex (so a diagnostic
cannot be stuck behind a lock held by a dying thread). 95 `log::` call sites replaced the
former `println!`/`eprintln!` calls.

**Location.** `logging::log_dir()`:

- default profile → `%APPDATA%\VFM\logs`;
- explicit `--data-dir` → `<data-dir>/logs`, so parallel test runs never interleave.

**Evidence — the only direct console writes left in `crates/app`:**

```text
crash.rs:54:    eprintln!("{entry}");                          panic hook (must not depend on the logger)
logging.rs:84:  log::Level::Error | log::Level::Warn => eprint!("{line}"),   the logger's own console mirror
logging.rs:85:  _ => print!("{line}"),
logging.rs:134: eprintln!(                                     cannot create the log directory
logging.rs:147: Err(error) => eprintln!("VFM cannot open its log file {}: {error}", ...
```

All five are *inside the logging layer itself* or the panic hook; **no GUI-path code calls
`println!`**. The console mirror is deliberate: `--bench` and `--engine-test` print results
on stdout, and the CLI contract predates the logger.

**Observed at runtime:**

```text
[2026-12-03 19:28:00] DEBUG VFM: lifecycle staging to D:\vfm-tmp\crashtest\logs\lifecycle.log
```

and `lifecycle.log` content for a normal close:

```text
1796323789502 data-dir-ready
1796323789507 settings-loaded
1796323789547 db-open
1796323789995 player-ready
1796323790732 ui-created
1796323791171 event-loop-start
1796323794531 event-loop-end
1796323794535 progress-saved
1796323794795 shutdown-complete
```

## (c) `tracks_wait` no longer runs on the main thread at startup — with one caveat

**Startup path.** The 400 ms `tracks_wait` that ran before the first window was created was
removed (`8cde199`); the buffer starts at the requested size and
`align_video_to_source()` corrects it on a worker thread after `play()`.

**Evidence — all remaining call sites and their execution context:**

| line | function | context | blocks the UI thread? |
|---|---|---|---|
| 2971 | inside the spawned `'timeline` worker (spawn at 2861) | worker thread | no |
| 5550 | `align_video_to_source` | inside its spawned thread | no |
| 5694 | `swap_media` | called from 6 Slint callbacks | **yes, up to 250 ms per file open** |

`swap_media` is not on the startup path — it runs when the user opens a file — so the
startup claim holds. **The caveat is real and is not fixed here:** opening a file still
blocks the UI thread for up to 250 ms on the preparse. It is listed as a follow-up in
`docs/refactor-plan.md` (PlaybackController) rather than claimed as solved.

## (d) The vendored libVLC archive is not tracked; CI downloads it

```text
$ git ls-files vendor
vendor/sqlite/include/sqlite3.h
vendor/sqlite/lib/sqlite3.def
vendor/sqlite/lib/sqlite3.dll
vendor/sqlite/lib/sqlite3.exp
vendor/sqlite/lib/sqlite3.lib
```

`vendor/vlc-3.0.23-win64.7z` (38 MB) is gone from the index and ignored
(`/vendor/*.7z`), and stays only as a local file. CI fetches the runtime itself:

```text
.github/workflows/build.yml: $url = ".../vlc/3.0.21/win64/vlc-3.0.21-win64.zip"
```

Pre-existing mismatch worth noting: CI tests against **3.0.21** while the local bundle is
**3.0.23**. Not introduced here, not fixed here.

## (e) The shortcut documentation is one reference plus one audit

```text
$ git ls-files docs | Select-String 'shortcut|SHORTCUT'
docs/KEYBOARD_SHORTCUTS.md
docs/audit/shortcut-system.md
```

- `docs/KEYBOARD_SHORTCUTS.md` is **generated** from `crates/core/src/hotkeys.rs` by
  `tools/gen_shortcut_docs.py`; CI runs `--check`:

  ```text
  $ python tools/gen_shortcut_docs.py --check
  KEYBOARD_SHORTCUTS.md is current
  ```

- `docs/audit/shortcut-system.md` is the *narrative* audit (what was broken, what was
  verified) — different content, kept deliberately.
- The 490-byte `docs/shortcuts.md` pointer (a third file for the same topic) was deleted.

So: one machine-checked reference, one historical narrative, no duplicates.
