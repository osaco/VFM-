# VFM — Behaviour acceptance criteria

This is the ledger the UX-polish brief asks for: each "expected by every video player"
behaviour, whether it is implemented, and the evidence that it really works. A behaviour is
marked **Yes** only when it produces a real effect in libVLC / the rendered frame / persisted
state and that effect is observed. Screenshots are under `docs/compare/`.

Rules followed (from `CLAUDE.md` and the brief):
- No fabricated state. Every control does what its label promises, or it is listed as not done.
- The decision *rules* live in `crates/core` pure functions and are unit-tested; the UI calls
  them through `pure callback`s, so the tested code is the code that actually runs.
- One commit per group. This file is updated with each accepted group.

Quality gates for this increment (fresh output, 2026-11-26):
`cargo fmt --all -- --check` ✅ · generator `--check` ×3 ✅ · `cargo clippy --workspace
--all-targets -- -D warnings` ✅ · `cargo test --workspace` ✅ (267 passed: 86 app + 165 core
+ 6 platform + 10 wrapper, 0 failed) · `cargo build -p vfm-app` ✅ (debug, real frames).

## Group 1 — Mouse interactions (commit: this increment)

| Behaviour | Implemented? | How tested |
|---|---|---|
| Mouse move over video shows the control bars | Yes | Real `WM_MOUSEMOVE` via user32 on the running app; `mouse-chrome-visible.png` shows title + transport bars after a move. Bars start hidden by `hide-timer` and `pointer-event(move)` calls `reveal-chrome()`. |
| Bars auto-hide after 2.5 s of no movement while playing | Yes | Pointer parked, 3.4 s wait; `mouse-chrome-hidden.png` shows a clean full-frame video with no bars. Timer is 2500 ms and routes through the tested `ChromeIdle::should_hide` rule. |
| Bars reappear on the next move | Yes | `mouse-chrome-returned.png` shows the full chrome restored after a decisive multi-step move. |
| Bars never hide while the pointer is over a bar or a menu/popover is open | Yes | Unit-tested `chrome_never_hides_while_pinned_or_hovered` in `crates/core/src/pointer.rs`; runtime `hide-chrome-now()` re-arms the timer instead of hiding when `chrome-may-hide` is false. |
| Fullscreen hides the cursor with the bars; any move brings it back | Yes (code) | `mouse-cursor: root.cursor-hidden ? MouseCursor.none : MouseCursor.default` where `cursor-hidden = is-fullscreen && !chrome-visible`; `is-fullscreen` is mirrored from the real Slint window state in `on_toggle_fullscreen`. Not separately screen-captured; behaviour is a direct property binding, not synthetic state. |
| Single click = play/pause, deferred so a double-click does not also pause | Yes | `clicked` starts a 200 ms `click-timer`; `double-clicked` cancels it. `click-pending` guard in the handler. Verified by code path + double-click test below (the double-click does not leave a spurious pause). |
| Double-click middle = fullscreen toggle | Yes | Real double-click expanded the client rect 1600×900 → 1920×1080 and changed the window style; zone = 1. |
| Double-click left/right third = seek ∓10 s with a ripple bubble | Yes | `click-zone` pure callback classifies thirds (`DoubleClickZone`, 5 unit tests). Real left-third double-click moved elapsed 00:00:08 → 00:00:00 (clamped); `mouse-seek-before.png` / `mouse-seek-after.png`. The `-10s` bubble render was observed with `capture_window.py` during development (its focus+repaint cycle catches the overlay that raw gdigrab drops); `show-ripple` sets the text from `double-click-seek-seconds` stamped from vfm-core. |
| Double-click seek step = 10 s, from one source of truth | Yes | `DOUBLE_CLICK_SEEK_SECONDS` in `crates/core/src/pointer.rs`, stamped into the UI via `set_double_click_seek_seconds`. |
| Wheel over video = volume ±5 % with OSD | Yes | Two real wheel-up events; `mouse-wheel-osd.png` shows the centred `100%` toast and the grown green volume wedge. `on_volume_wheeled` clamps 0–100 and emits `osd`. |
| Middle-click = mute/unmute | Yes | Real middle-click toggled the speaker icon from filled to empty and back; `mouse-middle-mute.png` / `mouse-middle-unmute.png`. Handler emits the language-neutral percentage OSD. |
| Right-click = context menu | Yes | Real right-click opened the menu; `mouse-context-menu.png` lists Play, Stop, Previous/Next, Record, Hide UI, Playback, Video, Audio, Subtitles, Settings, Playlist, Open Media, Customize, Quit. Menu also pins the chrome so it cannot fade while open. |
| Drag & drop a file onto the window = play/enqueue | Pre-existing | `DropArea.can-drop`/`dropped` call the tested `accepts-drop`/`files-dropped` callbacks; documented in `docs/testing.md` §3/§4c. |

Notes / limitations for this group:
- The 650 ms seek bubble is shorter than `capture_window.py`'s 1.4 s focus+repaint settle, so
  the final screenshot set uses the before/after elapsed-time pair as the seek evidence. The
  bubble's own render and `x`/text were verified during development with a temporarily
  lengthened timer; production is restored to 650 ms.
- The click/debounce timing (200 ms) and cursor-hide binding are verified by code inspection
  and unit-tested rules, not by a dedicated timed screen capture.
