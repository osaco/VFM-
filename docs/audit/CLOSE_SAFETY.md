# Close-safety investigation

> **2026-12-09 status note (merge/v2 tree).** This campaign does not cover the merged tree
> as it stood on 2026-12-09: `WM_CLOSE` on the visible player only hid the window and the
> process survived (every window hidden). Root cause and fix: F9 in
> [`PHASE1-2026-12-09.md`](PHASE1-2026-12-09.md) (`on_close_requested` now ends the loop).
> The method below still applies; re-run it after any close-path change. Post-fix run on
> this binary: 15/15 clean (playing/paused/ended, exit code 0).

**Question:** an earlier campaign saw 2 of 40 closes exit with `0xFFFFFFFF` — was that an
in-process crash, a teardown bug, or external interference? And is the
`SetWindowSubclass`/`RemoveWindowSubclass` rewrite needed?

**Answer:** not reproducible at 1,300 runs; the dump path is now proven to work, so "no
dump" is meaningful; and the proposed rewrite does not apply to this codebase because the
app never subclasses any window. One genuine anomaly surfaced (3 close stalls) and is
documented below with its evidence. No rewrite was performed.

---

## 1. Instrumentation added

| what | where | why |
|---|---|---|
| `lifecycle.log`, flushed per stage | `crates/app/src/logging.rs` (`stage()`), calls in `main()` | shows the last thing the process reached, without depending on the normal logger's mutex |
| unhandled-exception filter | `crates/platform/src/fatal.rs` | writes `dumps/fatal.log` (exception code + address) and a **full-memory** dump (`MiniDumpWithFullMemory`, WER `DumpType` 2) |
| dump size guard | same | refuses to write a dump when the volume has under 2 GiB free, so a diagnostic cannot fill a disk |
| `VFM_DUMP_DIR` override | same | dumps are large; a rig points them at a roomy volume |
| `--crash-test` (hidden) | `crates/app/src/main.rs` | raises a real access violation to prove the chain works |

**WER `LocalDumps` itself could not be enabled:** writing
`HKLM\SOFTWARE\Microsoft\Windows\Windows Error Reporting\LocalDumps\VFM.exe` returns
*access denied* because this session is not elevated. The in-app filter provides the same
`DumpType` 2 dumps and was validated instead (§2).

### 2. The dump chain is proven, not assumed

```text
$ VFM.exe --data-dir D:\vfm-tmp\crashtest --crash-test
[WARN] --crash-test: raising an unhandled access violation on purpose
=== fatal.log ===
1796326080239 pid=27276 tid=26620 exception=0xC0000005 address=0x00007FF738C87C79
=== dumps ===
fatal-27276-1796326080239.dmp   120.7 MB
=== exit code === 0xC0000005 (-1073741819)
```

So a real structured exception produces an exception code, a full dump, and the matching
exit code. **Absence of a dump is therefore evidence of absence of an in-process
structured exception.**

## 3. Does the harness force-kill?

Yes — by design, and it is now recorded so it can never be confused with an app exit:

| field | meaning |
|---|---|
| `outcome: exited` | the process left on its own; the exit code is the app's |
| `outcome: harness-kill`, `killed_by: startup-timeout` | no real window within 40 s |
| `outcome: harness-kill`, `killed_by: close-timeout` | still running 40 s after `WM_CLOSE` |
| `hang` | on a close timeout: `IsHungAppWindow`, CPU seconds + 1 s delta, visible windows |

A harness kill terminates with exit code 1, which is why `killed_by` is authoritative.

## 4. Campaign results

Method: `tools/close_stress.py`, 3 workers, `WM_CLOSE` (the same message as the title-bar
X), a fresh profile per run with `onboarding_done = true`, dumps directed to `D:\vfm-dumps`.

### Campaign A — 800 runs (200 per state)

| state | runs | clean | failed | failure rate | failure class |
|---|---|---|---|---|---|
| playing | 200 | 200 | 0 | 0.0 % | — |
| paused | 200 | 200 | 0 | 0.0 % | — |
| ended | 200 | 197 | 3 | **1.5 %** | `harness-kill: close-timeout` |
| mid-drag-and-drop | 200 | 200 | 0 | 0.0 % | — |

**`0xFFFFFFFF` occurred zero times in 800 runs.** No `fatal.log`, no `.dmp`, no panic in
`vfm.log`, no Windows Error Reporting event naming VFM.

### Follow-up — the `ended` stalls

The 3 stalls all stopped at `event-loop-start`, i.e. the close message was never processed
and the process never reached `event-loop-end`:

```text
1796324615477 player-ready
1796324615841 ui-created
1796324616055 event-loop-start      <-- last line; killed 40 s later
```

Hypothesis tested: after end-of-media the visible window changes (player → library), so the
harness closed the wrong window. **Rejected:**

- 200 further `ended` runs re-resolving the window immediately before closing: 200/200
  clean, and `window_changed` was **false in all 200** — the window was always
  `Video for me` and never changed.
- Direct observation over 9 s after end-of-media: the player window stays visible and the
  process stays alive (no library swap).
- 300 more `ended` runs: 300/300 clean.

Cumulative after the cluster: **500 consecutive clean `ended` runs**. If the rate were a
steady 1.5 %, the chance of 500 clean runs is ~0.05 %, so the 3 stalls were a **transient
cluster** (they occurred within a 3-minute window), not a steady rate. The cause is **not
identified**; it is a close that stopped being processed, not a crash, and it left no
exception or dump.

## 5. Why no `SetWindowSubclass` rewrite

1. **There are no saved `WndProc` pointers to restore.** The codebase never subclasses or
   replaces a window procedure:

   ```text
   $ grep -rn "SetWindowLongPtr|SetWindowLong|GetWindowLong|WndProc|SetWindowSubclass|CallWindowProc|DefWindowProc" crates/*/src
   (no matches)
   ```

   Slint owns its window procedure; the app talks to the window through Slint's API and
   `SetWindowPos`/`PrintWindow` for the test rig. The proposed mitigation would add a
   subclass the app does not have.

2. **The signature that motivated it did not reproduce.** `0xFFFFFFFF` appeared 2/40 once,
   early in the day, with no WER record; it has not appeared in 1,300 runs across four
   states, and the dump path is now proven to fire for real faults.

3. **The one real anomaly is not a crash** and would not be fixed by restoring a procedure:
   the window stopped processing messages for >40 s. A `catch_unwind` in an
   `extern "system"` callback only helps for panics that cross that boundary; there is no
   evidence of one (no panic logged, no exception code).

## 6. What should be done instead

| # | action | why |
|---|---|---|
| 1 | On a close timeout, capture a **dump of the live hung process** (the harness already records window-hang and CPU state) | this is the missing evidence: thread stacks at the moment of the stall |
| 2 | Keep `lifecycle.log` + the fatal filter permanently | they convert "mystery exit" into a classified event |
| 3 | Guard the reported context: the 2 early exits coincided with a **Defender full scan** (14:38:34–14:49:35) | a correlation, explicitly **not** proof; recorded so nobody repeats the guess as fact |
| 4 | Re-run this campaign on a release build and on a machine without an active scan | separates build-profile and AV effects from the app |

## 7. Threat to validity

- Debug build (`debug=0`), run on this host only.
- Single screen resolution, DPI factor 1.25.
- Three workers in parallel; the machine was otherwise lightly loaded.
- `ended` used a 0.6 s WAV, so end-of-media path is exercised with audio-only media.
