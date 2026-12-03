# VFM test checklist — current build

Phase 1 is engine-first, Phase 2 built the themed design system, and Phase 3 replaced the spike shell with the real player screen, measured against `design/Player.png`. Design-system captures and the Figma comparisons live under `docs/compare/`.

The editable design archive is preserved as `design/source.fig` (with `design/source-thumbnail.png`). The PNG exports remain the visual source of truth; Phase 2 generated tokens/components from the sampled PNGs and kept the `.fig` archive for later re-export.

## 1. Environment

From the workspace root:

```powershell
$env:LIBVLC_PATH = "$PWD\vendor\libvlc"
```

`vendor\libvlc` must contain `libvlc.dll`, `libvlccore.dll`, and `plugins\`. The wrapper also falls back to `<exe>\vlc\`, `<exe>\`, and `C:\Program Files\VideoLAN\VLC`, in that order. If discovery fails, the app exits with a typed error instead of showing a native loader popup.

Local build note: `.cargo\config.toml` links `tools\crt-math-shim` and points `rusqlite` at the system SQLite under `vendor\sqlite`. Keep `sqlite3.dll` beside `VFM.exe`.

## 2. Automated quality gates

Run all four; all must pass with zero warnings:

```powershell
cargo fmt --all -- --check
python tools\generate_theme.py --check
python tools\generate_strings.py --check
python tools\generate_icons.py --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release -p vfm-app
```

Expected counts after the smart-subtitle increment: **89 app + 187 core + 7 platform + 10 wrapper + 0 doc-test failures** (293 total). New core tests cover drop classification, natural episode ordering, playlist parsing, language ranking, CP1256 decoding and sync memory; new app tests cover the cancellable folder scan and language-ranked discovery. Cargo may print non-fatal `error deleting lock file for incremental compilation ... Access is denied` warnings on this host; the commands still exit 0.

## 3. Headless engine acceptance (two files, resume, persistence)

Use a fresh data directory for the first run:

```powershell
& .\target\release\VFM.exe `
  .\testdata\1080p60.mp4 .\testdata\sample1080p-b.mp4 `
  --engine-test 3 --width 1920 --height 1080 --chroma rv32 `
  --no-single-instance --data-dir .\testdata\engine-run-check
```

Expected shape:

```text
[0] play .\testdata\1080p60.mp4
[0] saved progress 0:02 / 0:35 (watched=false)
[1] play .\testdata\sample1080p-b.mp4
[1] saved progress 0:02 / 0:12 (watched=false)
engine test complete: 2 file(s), database at ...
```

Run the same command again with `--engine-test 2` and the **same** data directory. The first file must resume; the 12-second clip intentionally does not resume under the default `resume_min_remaining_ms = 30000` policy:

```text
[0] resume .\testdata\1080p60.mp4 at 0:02
[0] saved progress 0:04 / 0:35 (watched=false)
[1] play .\testdata\sample1080p-b.mp4
```

Verify persistence directly:

```powershell
python -c "import sqlite3; c=sqlite3.connect(r'.\testdata\engine-run-check\library.sqlite'); print(list(c.execute('SELECT path,position_ms,duration_ms,watched FROM media ORDER BY path')))"
```

Also confirm `settings.toml` exists and contains `version = 1`, `remember_position = true`, and `accent = "#D37918"`.

**Verified result:** `testdata\engine-run-verified` holds a SQLite row of `('./testdata/1080p60.mp4', 6135, 35000, 0)` after three runs, and its `settings.toml` contains the versioned defaults above.

## 4. Manual UI / Windows checks

| # | Check | How | Expected | Status |
|---|-------|-----|----------|--------|
| 1 | Friendly libVLC discovery | Unset `LIBVLC_PATH`, run `VFM.exe <file>` | Typed “libVLC runtime not found” error; no Windows crash popup | Ready |
| 2 | Runtime discovery | Set `LIBVLC_PATH`, run with a media file | Prints plugin path, video appears in Slint `Image`, HUD composites over it | Ready |
| 3 | EN / عربي toggle | Press the language toggle in the HUD | Labels switch and control order mirrors for RTL | Ready |
| 4 | Keyboard shortcuts | Space, arrow keys, `F`, `M` in the spike `FocusScope` | Play/pause, seek, fullscreen/mute hooks respond without leaving UI thread | Ready |
| 5 | Coalesced frames | Watch HUD FPS/drop counters at 1080p60 | One UI upload per presented frame; no queue backlog | Ready |
| 6 | Single instance | Launch twice without `--no-single-instance` | Second launch exits with “already running”; lock file removed on exit | Ready |
| 7 | CLI / open-with | `VFM.exe .\testdata\1080p60.mp4` | File opens directly from argument | Ready |
| 8 | File associations | `--associate`, then `reg query HKCU\Software\Classes\VFM.Media /s`; then `--unassociate` | HKCU entries appear/disappear; no HKLM writes | Ready to validate |
| 9 | Window geometry | Resize/move/maximize, close, relaunch | Geometry restored and clamped to sane 640×360…8192×8192 bounds | Ready |
| 10 | Resume prompt | Play >5 s of a long file, quit, reopen same path | Resume policy offers the saved position; near-end media marked watched | Ready via engine test |
| 11 | Drag & drop | Drag media files onto the window | Drop hint appears; files are appended to the queue and the first one plays | Ready |
| 12 | Media keys / SMTC | Play/pause/stop/next/previous via system media controls | SMTC reports `SMTC attached`; button presses are handled on the UI thread | Ready |
| 13 | Snapshot / tracks / delays / A–B / frame-step | Exercise from UI | Wrapper + core APIs exist; UI controls arrive in Phases 5–7 | **Deferred** |
| 14 | RTL full layout | Compare with Figma RTL screens | Phase 1 spike shell only; full shell is Phase 3 | **Deferred** |

## 4b. Phase 2 design-system checks

```powershell
& .\target\release\VFM.exe --gallery
& .\target\release\VFM.exe --gallery --gallery-theme light
& .\target\release\VFM.exe --gallery --gallery-language ar
```

| # | Check | How | Expected | Status |
|---|-------|-----|----------|--------|
| 1 | Generator freshness | Run both generator `--check` commands | Both report current | Ready |
| 2 | Gallery opens headlessly | Run `--gallery` with no media / no libVLC | Gallery opens; no libVLC path printed | Ready |
| 3 | Theme switch | Click `Dark` / `Light` in gallery toolbar | All surfaces, text, borders, and overlays switch tokens | Ready |
| 4 | Language + RTL | Click `Language`; compare EN and AR | All Strings properties change; sliders, fills, breadcrumbs, and text align mirror | Ready |
| 5 | Accent runtime change | Click `Accent` repeatedly | Accent-driven controls update without restart | Ready |
| 6 | Component states | Review States section | Default/hover/pressed/focus/disabled/selected are visually distinct | Ready |
| 7 | Required component coverage | Review remaining sections | All 19 components from PHASES.md are present | Ready |
| 8 | Icon sets | Review Icon sets section | 39 monochrome and 39 two-tone SVGs render; no branded marks | Ready |
| 9 | Tooltip / dialog / toast | Hover icon buttons; click dialog button | Tooltips shown, modal opens/closes, toast visible | Ready |
| 10 | Design comparison | Compare `docs/compare/phase-2-gallery-*.png` to Figma exports | Accent, gray icons, radii, menu rhythm match sampled tokens | Ready |

## 4c. Phase 3 player checks

```powershell
$env:LIBVLC_PATH = "$PWD\vendor\libvlc"
& .\target\release\VFM.exe .\testdata\1080p60.mp4 --width 1920 --height 1080 `
  --chroma rv32 --no-single-instance --data-dir .\testdata\phase3-run
```

Theme and language come from `.\testdata\phase3-run\settings.toml`
(`theme = "dark" | "light"`, `language = "en" | "ar"`). For a 1:1 Figma capture also set
`$env:SLINT_SCALE_FACTOR = "1"` and use a 1920-wide window.

| # | Check | How | Expected | Status |
|---|-------|-----|----------|--------|
| 1 | Control strip geometry | Compare `docs/compare/phase-3-strip-vs-figma.png` | Bars, buttons, seek track, time labels and right cluster align with Figma within a few px | Ready |
| 2 | Transport clock | Play a file, watch the elapsed label | Clock advances as `HH:MM:SS`; duration shows the clip length | Ready |
| 3 | Play/pause glyph | Toggle playback | Button swaps pause/play and keeps its accent fill | Ready |
| 4 | Thick seek | Click and drag the track; hover it | Thumb follows, played pill grows, tooltip shows the hover time | Ready |
| 5 | Volume cone | Drag the wedge; scroll over the video | Cone fills green proportionally; wheel changes volume | Ready |
| 6 | Chrome auto-hide | Play, leave the mouse still 2 s; move again | Bars fade out while playing and come back on move | Ready |
| 7 | Hide UI | `Ctrl+\` | Both bars disappear; 8 px edge strips bring them back | Ready |
| 8 | Right-click menu | Right-click the video | Menu with icons and shortcuts; Escape dismisses | Ready |
| 9 | Shortcut OSD | Press Space / F / arrows | Key chip + action label appear, dismiss after ~0.9 s | Ready |
| 10 | Fullscreen | `F`, `Esc`, top-bar button, double-click video | Toggles fullscreen; bars still auto-hide | Ready |
| 11 | PiP window | Top-bar PiP button | 360×220 frameless window mirrors the live frame; close returns to the main window | Ready |
| 12 | Frameless title bar | Drag, double-click, snap to edge | Moves, maximises/restores, snaps without losing resize borders | Manual |
| 13 | Drag and drop | Drop a video file onto the window | File is enqueued and starts playing | Ready |
| 14 | Arabic RTL | Set `language = "ar"` | Transport mirrors right, seek fills from the right, volume and icons mirror left, Arabic text shapes correctly | Ready |
| 15 | Light theme | Set `theme = "light"` | Surfaces, bars, text and borders switch; accent and volume green stay legible | Ready |
| 16 | DPI scaling | Run at 100 / 125 / 150 / 200 % | Bars stay 40/54 logical px; no clipped or overlapping controls | Partial (125 % verified) |
| 17 | Multi-monitor | Move the window to a second display, restart | Geometry restored and rejected if offscreen | Partial |
| 18 | Taskbar icon | Start the player, look at the taskbar | Brand icon shown for the running window | Ready |

## 4d. Phase 4 queue & library checks

| # | Check | How | Expected | Status |
|---|---|---|---|---|
| 1 | Library-first launch | `vfm-spike --library --data-dir <dir>` | Full-screen library opens with no media loaded; sidebar shows eight sections | Ready |
| 2 | Open from player | Press `Ctrl+L` or choose Browse in the right-click menu | Player hides, library shows with the current section | Ready |
| 3 | Add a TV-show folder | Network/form → paste a folder path → submit | Folder is scanned; its video files appear in Folders and Videos | Ready |
| 4 | Browse without leaving video | Open a row from the library | Video plays in the shared player; mini-player keeps transport controls; player can be reopened | Ready |
| 5 | Queue panel | Click the queue button in the control bar | Panel shows now-playing + rows; play/remove/clear work and stay in sync with next/previous | Ready |
| 6 | Add to queue | Click the queue icon on a library row | Item appended without interrupting playback | Ready |
| 7 | Pinned / watched | Click pin on a row; toggle watched | Row moves into/out of Pinned and updates markers, persisted across restart | Ready |
| 8 | Search and sort | Type in search; change sort dropdown | Rows filter and reorder instantly | Ready |
| 9 | View modes | Toggle grid/list/detail | Content switches presentation; progress bars and thumbnails show when available | Ready |
| 10 | Network stream | Paste an `.m3u8` URL or local M3U file | Stream entries parsed (`#EXTINF` titles) and listed under Network | Ready |
| 11 | Arabic RTL | `--library` with `language = "ar"` | Sidebar mirrors right, toolbar/icons mirror, Arabic strings shape correctly | Ready |
| 12 | Persistence | Add folder/stream, restart with same `--data-dir` | Folders, streams, queue, pinned and watched flags all restored | Ready |

## 4e. Mouse UX group (expected-by-every-player behaviours)

Driven with real user32 mouse events against the running app (no test hooks); captures in
`docs/compare/mouse-*.png`. The decision rules live in `crates/core/src/pointer.rs` and are
unit-tested (5 tests); the UI calls them through `pure callback`s. The full behaviour ledger
is `docs/ACCEPTANCE-CRITERIA.md`.

```powershell
$env:LIBVLC_PATH = "$PWD\vendor\libvlc"
# A host-local driver sends real WM_MOUSEMOVE / click / wheel / menu events to the window
# and captures each state with tools/capture_window.py.
```

| # | Behaviour | How | Expected | Status |
|---|---|---|---|---|
| 1 | Move reveals bars | Move the pointer over the video | Title + transport bars fade in (`mouse-chrome-visible.png`) | Verified |
| 2 | Idle hides bars | Leave the pointer still 2.5 s while playing | Bars fade out to full-frame video (`mouse-chrome-hidden.png`) | Verified |
| 3 | Move restores bars | Move again after the fade | Bars return (`mouse-chrome-returned.png`) | Verified |
| 4 | Bars pinned by menu/hover | Open the context menu, wait 3 s | Menu stays open and bars do not fade (unit-tested rule) | Verified |
| 5 | Fullscreen cursor | Enter fullscreen, hold still 2 s | Cursor and bars hide together; any move restores | Code (binding) |
| 6 | Single click = play/pause | Click the picture once | Toggles after 200 ms; does not fire on a double-click's first half | Verified (code path) |
| 7 | Double-click middle | Double-click centre | Fullscreen toggles (client rect 1600×900 → 1920×1080) | Verified |
| 8 | Double-click zones | Double-click left third | Seek back 10 s (`00:00:08` → `00:00:00`), `-10s` bubble | Verified (seek + render) |
| 9 | Wheel = volume | Wheel up over video | Volume +5 % with `100%` OSD (`mouse-wheel-osd.png`) | Verified |
| 10 | Middle-click = mute | Middle-click the picture | Speaker icon toggles empty/filled (`mouse-middle-mute.png`, `mouse-middle-unmute.png`) | Verified |
| 11 | Right-click = context menu | Right-click the picture | Popup with Play/Stop/Tracks/Settings/etc. (`mouse-context-menu.png`) | Verified |

## 4f. Phase 5 tracks, thumbnails and subtitle checks

| # | Check | How | Expected | Status |
|---|---|---|---|---|
| 1 | Auto subtitle sidecar | Start with `testdata/phase5/Ep.mkv` | `Ep.srt` is discovered and rendered over the video | Ready |
| 2 | Explicit subtitle | Start with `--subtitle <file>` | Explicit cues replace auto-discovery | Ready |
| 3 | Live sync | Change `SubtitleSession.delay_ms` while playing | Cues shift without restarting playback | Ready |
| 4 | Audio/subtitle popovers | Click the equalizer / subtitle buttons or use the context menu | Track lists show human-readable names, active track accented | Ready |
| 5 | LibVLC fallback | Select a real subtitle track ≥ 0 | Our overlay switches off, no double subtitles | Ready |
| 6 | Seek preview | Hover uncached time buckets while a clip plays | Tooltip shows the hover time; a frame decoded headlessly at that time appears as a floating thumbnail and is cached under `seek-thumbs/` | Ready (verified with a 60 s four-colour clip: 7.5 s → blue, 37.5 s → red) |

## 4g. Phase 6 right sidebar & presets checks

| # | Check | How | Expected | Status |
|---|---|---|---|---|
| 1 | Open sidebar | Click the gear button or press `Ctrl+E` | Adjustment panel slides in from the correct side (RTL mirrored) | Ready |
| 2 | Tabs | Select Subtitles / Audio / Video / Playback / Presets | Each tab shows its own controls; values reflect live state | Ready |
| 3 | Live subtitle controls | Drag delay / size / position / outline sliders | Overlay updates on the next clock tick without a restart | Ready |
| 4 | Relative vs exact size | Toggle the size mode | Slider switches between `×` multiplier and `px` | Ready |
| 5 | Audio delay & EQ | Drag delay; choose an equalizer label | `libvlc` delay changes immediately; EQ preset applies | Ready |
| 6 | Video adjustments | Drag brightness/contrast/saturation/hue/gamma/zoom | Image changes live; preview shows the current frame | Ready |
| 7 | Aspect / rotation / flip | Choose aspect and rotation; toggle flips | Aspect applies to libVLC; rotation/flip transform the rendered frame and persist in presets | Ready (on-screen proof in `docs/compare/transform-*.png`) |
| 8 | Save preset | Name a preset on a show folder, click Save | Row appears with folder scope; payload persisted to SQLite | Ready |
| 9 | Auto-apply next episode | Play another episode from the same folder | Saved subtitle delay/style and audio/video settings apply automatically | Ready |
| 10 | Load / rename / delete | Double-click or Apply, rename, delete rows | State updates and survives restart with the same `--data-dir` | Ready |
| 11 | Arabic RTL | Switch language to Arabic and open the sidebar | Labels translate and the panel mirrors to the left edge | Ready |

## 4h. Smart drag & drop (groups 1-2 of the UX brief)

Automated coverage: `crates/core/src/drop.rs` (11 classifier/plan/natural-sort tests),
`crates/app/src/drop_ui.rs` (2 background-scan tests), `open_media::parse_pls` (2 tests) and the
platform message-filter totality test. Run the full gate block in §2; after this increment the
expected total is **88 app + 178 core + 7 platform + 10 wrapper = 283 tests**.

Manual / Windows checks (real Explorer drag — no synthetic drop harness exists here):

| # | Check | How | Expected | Status |
|---|---|---|---|---|
| 1 | One video drop | Drag `testdata/1080p60.mp4` onto the player | Translucent overlay reads "Drop to play" during the drag; file plays immediately | Manual |
| 2 | Several episodes | Drag `Ep2.mkv`, `E10.mkv`, `E1.mkv` together | Overlay reads "Drop to add to queue"; `E1` plays first, queue order is `E1, Ep2, E10` | Unit-tested order + Manual |
| 3 | Subtitle on playing video | Drag `Movie.ar.srt` over a playing film | Overlay reads "Drop to load subtitle"; OSD `Subtitle added: Movie.ar.srt`, cues render | Manual |
| 4 | Video + subtitle | Drag `Movie.mkv` and `Movie.ar.srt` together | Video plays with that subtitle active | Unit-tested pairing + Manual |
| 5 | Subtitle with no video | Drop `Movie.srt` on the library home screen | OSD "Subtitle kept for the next video"; next dropped video loads it | Manual |
| 6 | Link text | Copy `https://example.test/live.m3u8`, drop the selection | Overlay "Drop to open stream"; stream opens in the same window | Manual |
| 7 | Playlist | Drop `channels.m3u` / `radio.pls` | Overlay "Drop to load playlist"; first entry plays, queue holds the rest | Manual |
| 8 | Unsupported file | Drop `notes.txt` | Overlay "This file type is not supported"; current video keeps playing | Manual |
| 9 | Folder | Drop a TV-show folder over the player | Scan panel shows a live file count with a working Cancel; when done, the first episode plays in natural order | Manual |
| 10 | Elevated process | Right-click `VFM.exe` → Run as administrator, drag from a normal Explorer | Drop is accepted. Startup prints no UIPI warning | Manual — needs admin on this host |
| 11 | HiDPI | Repeat checks 1–3 at 125 %, 150 %, 200 % system scaling | Overlay covers the whole window and text stays centred (window-relative layout) | Manual |

## 4i. Smart subtitles

Automated coverage: `crates/core/src/subtitles.rs` (language detection/ranking, CP1256 decode,
override, delay formatting), `crates/core/src/subtitle_sync.rs` (per-file + per-show memory and
JSON round-trip), `crates/core/src/hotkeys.rs` (G/H bindings and no conflicts), and
`crates/app/src/subtitles_ui.rs` (Arabic-beats-English discovery).

| # | Check | How | Expected | Status |
|---|---|---|---|---|
| 1 | Arabic sidecar wins | Put `Ep.mkv`, `Ep.ar.srt`, `Ep.en.srt` in one folder and open the video | OSD reads `Subtitle loaded: Ep.ar.srt`; Arabic cues render | Unit-tested ranking + Manual |
| 2 | Preferred order editable | Settings → Subtitles → Subtitle language order = `en,ar`, reopen | `Ep.en.srt` is chosen instead | Manual |
| 3 | Windows-1256 file | Save an Arabic `.srt` in Windows-1256 (no BOM) and drop it | Arabic renders without replacement characters | Unit-tested with real bytes + Manual |
| 4 | Manual override | Settings → Subtitles → Encoding = Windows-1256, reload a mis-detected file | Text becomes readable | Manual |
| 5 | G / H sync | Press G then H while subtitles are on | OSD shows `-0.1 s` then `0.0 s`; cues move live without a restart | Unit-tested rules + Manual |
| 6 | Remember per show | Set G/H on `S01E01`, close, open `S01E02` in the same folder | OSD restores the saved sync; `subtitle-sync.json` exists in the data dir | Unit-tested memory + Manual |
| 7 | Empty state | Play a video with no sidecar, choose Load subtitles | Quiet hint with a Search button; clicking it opens the OpenSubtitles dialog | Manual |
| 8 | Shortcuts dialog | Open F1, confirm G/H and Shuffle = K | No conflict warning; defaults can still be remapped | Unit-tested + Manual |

## 4j. Layout polish: fullscreen fill and window sizing

Automated coverage: `tools/audit_screens.py` captures every screen and all three fullscreen
entry points; `tools/probe_shots.py` measures black edge bands and pure-black coverage, so a
letterboxing regression fails numerically instead of needing an eye on the image. The
fullscreen captures are committed as `docs/compare/phase-11-fullscreen-*.png`.

| # | Check | How | Expected | Status |
|---|---|---|---|---|
| 1 | Fullscreen fills, 16:9 | Open a 16:9 file, press F | Video reaches every edge; probe reports `top=0 bottom=0 left=0 right=0` | Measured (`phase-11-fullscreen-16x9.png`) |
| 2 | Fullscreen fills, 4:3 | Open `testdata/fourthree-test.png`, press F | No side bars; probe reports zero bands | Measured (`phase-11-fullscreen-4x3.png`) |
| 3 | Fullscreen fills, portrait | Open `testdata/portrait-test.png`, press F | No side bars; probe reports zero bands | Measured (`phase-11-fullscreen-portrait.png`) |
| 4 | Every entry point agrees | Compare double-click, the F hotkey, and `--fullscreen` | All three reach monitor size at 0,0 with no bands | Measured (3 routes) |
| 5 | Windowed aspect preserved | Play 4:3 in a window, resize wide and tall | Picture keeps 4:3 and stays centred; no stretch | Manual |
| 6 | Window resize is honoured | Maximise, then restore, then drag the window smaller | UI fills the window at every size; no corner-painted layout | Manual |
| 7 | Minimum size | Drag the window as small as it goes | Stops at 640x360; controls stay reachable | Manual |
| 8 | F11 does nothing | Press F11 | No fullscreen change (the shipped binding is F) | Manual |



1. Never call libVLC from a video or event callback; callbacks only swap buffers or `try_send` an `i32` event type.
2. Never block the UI thread on libVLC state queries; presenters coalesce uploads via `invoke_from_event_loop`.
3. `EventHub` detaches all callbacks before the user-data box or player handle is released.
4. `MediaPlayer::drop` order is: stop → detach events → release player → drop frame buffers.

## 6. Known limitations at end of Phase 1

* File-association helper is implemented with `reg.exe` but has not been validated through the Windows shell UI.
* SMTC attachment was verified headlessly; actual button-press routing still needs a manual check on the target machine.
* The spike video callback assumes one fixed width/height per player; the engine harness does not render UI, but the 4K CPU copy path remains too slow for presentation (see `docs/spike.md`).
* `design/SPEC.md` has not been supplied; `CLAUDE.md` lists it as a source of truth for behavior. Phase 2 used the approved redesign brief in `design/tokens.md` instead.
* Phase 3 added full-screen Figma comparisons in `docs/compare/` (`phase-3-vs-figma.png`, `phase-3-strip-vs-figma.png`).
* The supplied app icon (`assets/branding/vfm.ico`) is a traffic cone with a smiley; that conflicts with the project's "no VLC cone branding" rule and needs a product decision.
* The `.exe` file icon is not embedded (no `rc.exe` on this toolchain); the runtime window/taskbar icon is set from `Window.icon`.

## Close safety (automated)

`tools/close_stress.py` launches the app, drives it into a state, and closes the window with
`WM_CLOSE` - the same message the title-bar X sends - counting a run as a crash when the
process exits non-zero, writes `crash.log`, or logs a panic.

| scenario | what the close races |
|---|---|
| `playing` | libVLC vout + presenter thread while a frame is being copied |
| `paused` | a stopped-but-live vout |
| `finished` | EndReached handling (auto-advance, progress save) |
| `mid-drop` | `WM_DROPFILES` posted, then the window closed immediately (off-thread folder scan) |

Result (2026-12-03, `target/debug/VFM.exe`, 10 runs per scenario): **38/40 clean**.
Two runs (`playing` #9, `finished` #9) exited with `0xFFFFFFFF` but produced **no**
`crash.log`, **no** panic in `vfm.log`, and **no** Windows Error Reporting event naming
VFM. A re-run of those two scenarios was **20/20 clean** (60 launches in total). The exit
is therefore unexplained and not reproduced; a possible external cause (security software
terminating a freshly built unsigned binary) is unverified. Re-run before a release and
treat a recurrence with a WER dump as the trigger for the `SetWindowSubclass` +
`catch_unwind` teardown rework.
