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

## Group 2 — Smart drag & drop (commit: `Group 1 (smart drop)`)

The brief calls drag & drop group 1; this ledger keeps the older mouse group as group 1, so the
new increment is numbered 2 here.

| Behaviour | Status before | Status after | How tested |
|---|---|---|---|
| Single video/audio plays immediately | Yes (raw `DropArea`) | Yes | Shared handler receives `plan_drop`; `a_single_video_plays_immediately` asserts `DropAction::Play` and the `drop.play` overlay key. Player and library now register the same handler. |
| Multiple files play first, enqueue the rest | Yes (lexicographic) | Yes | `natural_cmp`/`sort_natural` in `crates/core/src/drop.rs`; `natural_order_puts_episode_2_before_episode_10` and `several_videos_queue_in_natural_order` assert `ep2 < ep10` and the `drop.queue` hint. Queue rows are refreshed after the swap. |
| Folder → scan, enqueue, play first | Partial (synchronous, no feedback) | Yes | `drop_ui::FolderScan` walks on a worker thread, publishes `found`, supports `cancel()` and delivers results once; two app tests cover natural order/non-media filtering and cancellation. A UI-thread timer shows a progress panel with a working Cancel button. |
| Subtitle file loads immediately with a toast | Missing | Yes | `plan_drop` separates subtitles; `load_dropped_subtitle` calls `SubtitleController::load_with_encoding`, enables the Slint overlay and emits `drop.subtitle-added: <name>`. |
| Video + subtitle dropped together are paired | Missing | Yes | `video_and_subtitle_are_kept_separate_for_pairing` asserts both lists survive; the Play arm applies the paired subtitle to the first media. |
| URL / dropped link text opens as a stream | Missing | Yes | `accepts-drop` now checks `has_plain_text()`; `classify` maps text to a location; `plan_and_link_get_their_own_actions` asserts `DropAction::OpenLink`; `swap_media_location` opens it on the existing player. |
| Playlist file loads as a playlist | Missing | Yes | `parse_pls` + existing `parse_m3u`; tests cover PLS entry order and duplicates; queue entries use `stream:<url>` and `skip_media` opens them as locations. |
| Unsupported file → clear message, no black screen | Partial (generic message) | Yes | `unsupported_input_is_reported_without_touching_playback` asserts the plan carries no media; the handler only emits `drop.unsupported` and never calls `swap_media`. |
| Subtitle dropped with no video is kept for next media | Missing | Yes | `a_subtitle_attaches_now_only_when_media_is_playing`; the handler stores it in `pending_subtitle` and consumes it on the next Play drop. |
| Translucent overlay names the action during drag | Broken (`drag-hover` never bound) | Yes | `drag-hover <=> dropper.has-drag` in player/library; `drop-hovered` sets the translated `drop_overlay_hint`; one key per action plus `drop.queue` for multi-file drags. |
| Elevated process / HiDPI drag | Missing | Partial | `vfm_platform::allow_low_integrity_drop_messages()` installs the process-wide UIPI filter before window creation (tested for totality). Overlay geometry is window-relative, so Slint handles DPI scaling. Real Explorer drag at 125/150/200 % and elevated remains a manual check below. |

Notes / limitations:
- Slint's `DropArea` owns native drop registration; no second Win32 drop target was added. The
  elevation mitigation is the documented UIPI message filter, not a replacement `IDropTarget`.
- Drag overlays are transient by nature. There is no synthetic Explorer-drag harness in this
  repo, so overlay wording is verified by the tested classifier and the live `has-drag` binding,
  while the actual Explorer drag is a manual checklist item. No fake/forced overlay state was
  added to produce a screenshot.
- Quality gates after that increment: `cargo fmt --all -- --check`, generator `--check` ×3,
  `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` — all green
  (88 app + 178 core + 7 platform + 10 wrapper = 283 tests).

## Group 3 — Smart subtitles (commit: `Group 2 (smart subtitles)`)

| Behaviour | Status before | Status after | How tested |
|---|---|---|---|
| Same-folder subtitle matched by name | Yes | Yes | `subtitle_matches_video` and `discover_subtitles_preferred` (core + app tests). |
| Arabic preferred over English | Missing | Yes | `subtitle_language`, `language_order`, `rank_subtitles`; `ranks_arabic_before_english_regardless_of_alphabetical_order` and `discovery_prefers_arabic_over_english`. Default order is `ar,en`, editable in Settings → Subtitles. |
| Encoding UTF-8 / UTF-16 / Windows-1256 | Partial (BOM only) | Yes | Exact CP1256 table generated from the Unicode mapping; `detects_and_decodes_windows_1256_arabic` decodes real Arabic bytes (`E3 D1 CD C8 C7` → `مرحبا`). |
| Manual encoding override | Inert setting | Yes | `decode_subtitle_bytes_with` / `SubtitleSession::from_bytes_with_encoding` / `SubtitleController::load_with_encoding`; all load paths pass `settings.subtitle_encoding`. Test asserts override beats detection. |
| G/H keys shift 100 ms with OSD | Missing | Yes | `Action::SubtitleEarlier/Later` bound to G/H (shuffle moved to K, no conflicts); handler changes `session.delay_ms`, shows the signed value via `format_subtitle_delay` and persists it. `subtitle_sync_keys_are_bound_without_conflicts` + `delay_osd_shows_signed_seconds`. |
| Remember sync per media / show | Partial (saved presets only) | Yes | `SyncMemory` stores per-file delay with a folder fallback; 3 tests cover file, next-episode inheritance and JSON round-trip. The ticker restores it when the file changes; G/H writes `subtitle-sync.json`. |
| Friendly empty state with Search | Missing | Yes | `on_load_subtitles` sets `subtitle-empty` when no match; player shows a quiet hint with a Search button wired to the real OpenSubtitles dialog. |
| Remember selected subtitle track id | Missing | Partial | Presets remember a preferred subtitle *language* and apply it on media open, but libVLC track ids are session-specific and are not persisted per file. No fake track id is stored. |

Notes / limitations:
- G/H replaced the old H = Shuffle default; shuffle moved to K and `KEYS_VERSION` is 4 so stored
  key files are re-stamped. All defaults remain remappable in the shortcuts dialog.
- CP1256 detection is a heuristic for files without a BOM that are not valid UTF-8; the manual
  override is the authoritative path when the guess is wrong.
- Quality gates: fmt clean, three generators current, clippy `-D warnings` clean,
  `cargo test --workspace` **89 app + 187 core + 7 platform + 10 wrapper = 293 tests**, 0 failed.

