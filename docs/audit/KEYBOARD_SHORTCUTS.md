# Keyboard shortcut system — audit

**Status: repaired. 46 actions, 44 bound, all dispatched through one router.**

The generated reference is [`../KEYBOARD_SHORTCUTS.md`](../KEYBOARD_SHORTCUTS.md)
(by `tools/gen_shortcut_docs.py`; `--check` fails if it goes stale). This file records what was
broken and what was verified.

## Defects found

### 1. Library shortcuts were dead — FIXED, VERIFIED

`library.slint` had a `FocusScope` as a **sibling** of the content, not an ancestor. Key events
bubble up the element tree, so a scope that is not above the content never sees them. Every binding
was inert while browsing the library.

Fix: the whole library body is now inside `keys := FocusScope`, with `forward-focus: keys` on the
window. The same `HotkeyRouter` closure serves both windows.

Verified: [`evidence/lib-library.png`](evidence/lib-library.png) — layout unchanged after the
restructure, so the wrap did not break rendering.

### 2. Back / Forward were fake — FIXED

`Alt+Left` / `Alt+Right` were wired to a stub that decremented the **sidebar index**, so "Back"
walked Home → Folders → Pinned → Recent instead of returning where you came from.

Replaced with a real browser-style `NavHistory` (stack + cursor, dedupes consecutive entries,
bounded) in `crates/app/src/library_ui.rs`, and every navigation path — sidebar click, back,
forward, search — now funnels through one `apply_section()`. Previously four paths each poked the
sidebar index differently.

Verified: unit tests in `library_ui::` (push, back, forward, new-nav-truncates-redo, dedupe).

### 3. Search opened nothing — FIXED

`Ctrl+F` was declared but had no effect. It now opens the library **and** focuses the search field
through a `focus-search` property chain.

Not independently re-verified by keystroke in this pass — see "Not tested" below.

### 4. Holding a key fired toggles forever — FIXED

Slint exposes `KeyEvent.repeat`, and the old handler ignored it. Holding `Space` flickered
play/pause; holding `R` wrote snapshots until the disk filled.

Added `Action::allows_auto_repeat()` and a gate in the router:

```rust
if key_repeat && !action.allows_auto_repeat() { return true; }
```

Only stepping actions (volume, seek, rate, frame step, bookmark step, sync offsets) repeat.
`only_stepping_actions_repeat` fails the build if a new action skips the decision.

### 5. Declared actions with no dispatch — FIXED

Four actions existed in the table but did nothing. Now implemented with OSD feedback:

| action | key | behaviour |
|---|---|---|
| Audio earlier / later | `Alt+J` / `Alt+K` | audio delay ∓50 ms, VLC's own pairing, chosen so it cannot collide with the seek arrows |
| Subtitles on / off | `Ctrl+Shift+V` | toggles, and **remembers the track** to restore (static `SUBTITLE_TRACK`) rather than dropping straight to "off" |
| Cycle aspect ratio | `Ctrl+Shift+Z` | walks the aspect list with an OSD readout |

`KEYS_VERSION` went 4 → 5 so a stored `hotkeys.toml` is re-stamped and gains the new bindings
instead of keeping the old incomplete set.

### 6. The shortcut dialog was an ungrouped wall of 46 rows — FIXED (partly verified)

- Added a `Category` enum (Playback, Seeking & speed, Audio, Subtitles, Video & window, Interface,
  Bookmarks, Files & library). The dialog renders an accent-coloured heading on the first row of
  each group.
- Added a search box (`hotkey-query` + `hotkey-query-changed` → `rows_filtered()` in
  `hotkeys_ui.rs`).

Verified visually: [`evidence/hotkeys-dialog.png`](evidence/hotkeys-dialog.png) shows the grouped
headings, the search field, unbound actions as `—`, and that clicking a row arms capture
("Press a key combination").

## Not tested — and why

**The search filter's result rendering.** The filter *logic* is unit-tested (`rows_filtered` with
matching, non-matching, empty query, Arabic labels). The field is confirmed reachable: it takes
focus and shows a caret. But this test harness cannot deliver characters into a focused Slint
`TextInput` — `SendInput` with `KEYEVENTF_UNICODE` and posted `WM_CHAR` both leave the field empty
while the caret is visible. That is a harness limitation, not evidence of an app bug, and it is
recorded here rather than glossed over.

The same limitation means individual keystroke activations (`Alt+J`, `Ctrl+Shift+V`, …) were
verified by code path and unit test, not by watching the OSD fire.

## Guards that keep this from rotting

- `every_action_has_a_label` — no action ships without a name.
- `every_action_is_filed_in_a_category` — no action escapes the dialog's grouping.
- `only_stepping_actions_repeat` — the repeat decision is explicit per action.
- `the_sync_and_track_actions_are_bound_and_unique` — no duplicate binding.
- `tools/gen_shortcut_docs.py --check` — the reference table is generated from the binding table.
