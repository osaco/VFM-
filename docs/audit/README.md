# Engineering & design audit — status

Audit of the VFM player (Rust + Slint + libVLC). Every claim in these files is marked
**FIXED / VERIFIED**, **FIXED / TEST-ONLY**, **VERIFIED OK**, **NOT TESTED**, or
**FOUND — NOT FIXED**, with the evidence named next to it. Nothing here is described as fixed
because it compiled.

| file | covers |
|---|---|
| [`SEEK_PREVIEW.md`](SEEK_PREVIEW.md) | the P0: timeline thumbnail preview — root cause, fix, 9 live captures |
| [`KEYBOARD_SHORTCUTS.md`](KEYBOARD_SHORTCUTS.md) | shortcut routing, dead bindings, fake Back/Forward, key repeat, 4 new actions |
| [`UI_AUDIT.md`](UI_AUDIT.md) | screen-by-screen: player, library, onboarding, settings, RTL, hover, performance |
| [`FIGMA_COMPARISON.md`](FIGMA_COMPARISON.md) | design match, what could not be decoded and why, open differences |
| [`../KEYBOARD_SHORTCUTS.md`](../KEYBOARD_SHORTCUTS.md) | the generated reference table (46 actions) |

Reproduce any capture with `tools/seek_preview_probe.py` and `tools/hotkey_probe.py`.
Regenerate the reference with `python tools/gen_shortcut_docs.py`.

---

## Gates at the end of this pass

```
cargo test --workspace                       308 passed, 0 failed
cargo clippy --workspace --all-targets -- -D warnings   clean
cargo fmt --all --check                      clean
cargo build --release --bin VFM              succeeds
python tools/generate_theme.py --check       theme.slint is current
python tools/gen_shortcut_docs.py --check    KEYBOARD_SHORTCUTS.md is current
```

## Fixed and verified

1. **P0 — seek hover preview was two disconnected elements.** One `VfmSeekPreview` now owns a single
   x position for frame *and* timecode. Verified at 5 positions, both edges, leave, re-enter, cold
   and warm cache, in LTR and in Arabic/RTL.
2. **Timecode and frame disagreed** — `bucket_position()` returned the bucket floor, not the centre.
3. **Late thumbnails popped over the wrong bucket** — added a `hovering` guard and a staleness check.
4. **Every hover re-decoded the PNG** — `decode_cached()` thread-local cache.
5. **All library keyboard shortcuts were dead** — the `FocusScope` was a sibling, not an ancestor.
6. **Back / Forward were fake** — they moved the sidebar index. Replaced with a real `NavHistory`,
   and all four navigation paths now funnel through one `apply_section()`.
7. **Back / Forward never showed a disabled state** — added `can-go-back` / `can-go-forward`, set
   under the same lock that mutates the history.
8. **`Ctrl+F` did nothing** — now opens the library and focuses its search field.
9. **Holding a key fired toggles forever** — `Action::allows_auto_repeat()` gates OS key repeat to
   stepping actions only.
10. **4 declared actions had no dispatch** — audio delay ∓, subtitles on/off (with track memory),
    aspect-ratio cycle. `KEYS_VERSION` 4 → 5 so stored configs re-stamp.
11. **Shortcut dialog was an ungrouped wall of 46 rows** — 8 category headings + search box.
12. **Onboarding: shortcut paragraph clipped mid-word** — the `Flickable` never gave its child a
    width, so `word-wrap` had nothing to wrap against.
13. **Onboarding: third theme card outside the window** — `horizontal-stretch` only distributes
    surplus; added `min-width: 0px`.
14. **Settings rail had no group headings** — added App / Media / System to match the reference.
15. **12 redundant `LibraryStore::open()` calls** — one shared `Rc<LibraryStore>`.
16. **Brand mark was a VLC-style cone** in `vfm-256.png` and `vfm.ico`. `vfm-512.png` was the VFM
    wordmark in *both* the committed and working trees, which proved the cone was an uncommitted
    regression against the project's own asset rather than a design direction. Both files are now
    derived from `vfm-512.png`; the `.ico` is written as 7 explicit PNG frames because PIL's ICO
    writer kept emitting a single 16×16. [`evidence/onboarding-fixed.png`](evidence/onboarding-fixed.png)

## Found and deliberately left open

| issue | why it is open |
|---|---|
| **Onboarding Skip/Start never paint** — the highest-value remaining bug. A marker test proves the row is laid out outside the window: a magenta square as the first child renders (1444 px), the same square in the action row renders 0 px. Cause: the window is `hide()`-den at startup, so Slint sizes it before it has a monitor to read a scale factor from — 660 *physical* px for content laid out in logical px. Two fixes were tried and rejected on evidence (`set_size` after `show()` shrank it further because `scale_factor()` returned ≈0.82 here; `min-height: 0px` on the Flickable helped but was not sufficient). Not fixed because the correct change is about *when* the window is realised, which touches the lifecycle of every auxiliary window. Not silent: `Enter` = Start and `Escape` = Skip still work, so first-run is completable by keyboard — but a mouse-only user cannot finish it. |
| **Library chrome differs structurally** — reference has a 7-icon rail separate from the sidebar, plus a `⋯` / panel-toggle / breadcrumb top bar. Ours merges them. All destinations exist; rebuilding the app's largest screen is beyond an audit's mandate. |
| **Accent palette is 8, reference shows 9** — ours omits the olive and ends in brown where the reference ends in grey. Adding a colour is trivial; choosing one is not. |
| **Settings toggles lack the reference's in-switch ON/OFF label** — cosmetic, state is legible either way. |

## Not tested, and the reason

- **Shortcut-dialog search filtering.** Logic is unit-tested (`rows_filtered`: match, non-match,
  empty query, Arabic). The field is confirmed reachable — it takes focus and shows a caret. But this
  harness cannot deliver characters into a focused Slint `TextInput`: `SendInput` with
  `KEYEVENTF_UNICODE` and posted `WM_CHAR` both leave it empty. A harness limitation, not app
  evidence, recorded rather than glossed over.
- **Individual keystroke activations** (`Alt+J`, `Ctrl+Shift+V`, …) — same input limitation; verified
  by code path and unit test, not by watching the OSD fire.
- **Subtitle drag, A-B loop handles, waveform scrub** — need a real subtitle file and a
  waveform-bearing clip; no driver exists.
- **Library in Arabic** — `--language` is not a CLI flag and a partial `settings.toml` is rejected and
  reset, so only the seek preview and onboarding were re-run in Arabic.
- **Transition timing** — no capture path observes animation.

## One non-finding worth keeping

A raw count suggested "13 missing hover states in `player.slint`" (20 `TouchArea`s, 7 `has-hover`).
Reading the sites shows the un-hovered ones are invisible click-catchers — video surface, overlay
dismiss, subtitle drag hit-box, A-B loop tracks — which correctly have no hover affordance. Every
genuine control goes through `VfmButton` / `VfmIconButton`, which implement default / hover / pressed
/ focus / disabled. Recorded so the next audit does not re-chase it.

## Note on the working tree

`git status` shows changes to files this audit never opened — `sidebar.slint`, `customize.slint`,
`open.slint`, `pip.slint`, `gallery.slint`, `spike.slint`, `Cargo.toml` (~227 insertions). That is
**pre-existing uncommitted work**, not audit output; the cone in the branding assets came in with it.
Nothing was reverted to restore earlier expectations.

One thing that looks like concurrent editing is not: `git status`/`git diff` refresh mtimes when the
repo has `core.autocrlf` warnings ("LF will be replaced by CRLF the next time Git touches it"), so
`sidebar.slint` appeared to change at 23:51 while its content was untouched.

The audit's own edits are in: `components.slint`, `player.slint`, `library.slint`, `settings.slint`,
`onboarding.slint`, `strings.slint`, `theme.slint`, `main.rs`, `library_ui.rs`, `hotkeys_ui.rs`,
`i18n.rs`, `strings_ui.rs`, `hotkeys.rs`, `lib.rs`, `seek_thumbs.rs`, `tokens.md`, `assets/branding/*`,
`tools/generate_theme.py`, `tools/gen_shortcut_docs.py`, `tools/seek_preview_probe.py`,
`tools/hotkey_probe.py`, `docs/`.

Everything in this tree builds and passes together: 308 tests, clippy `-D warnings` clean, `fmt`
clean, release binary links.
