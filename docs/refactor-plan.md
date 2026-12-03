# Refactor plan: splitting `main()`

Status: **step 1 of 6 done** (seek preview extracted). This file exists so the remaining
extractions have an ownership model agreed *before* code moves, and so the size numbers are
measured rather than quoted from memory.

## Measured size (reproduce with `python scripts/main_size.py --all`)

| revision | what | file lines | `main()` line span | `main()` body |
|---|---|---|---|---|
| `4a78f1e` | before the audit work | 6,044 | 542–5164 | **4,623** |
| `f8fb625` | checkpoint of pending WIP | 6,116 | 542–5217 | 4,676 |
| `8cde199` | after this round of fixes | 6,170 | 553–5271 | 4,719 |
| `0b95e50` | after extracting seek preview | 5,977 | 360–5078 | **4,719** |

Two facts worth stating plainly, because an earlier summary got them wrong:

1. The "4,676 to 5,828" sentence compared a *body* count with a *file* count. They are
   different quantities; the table above separates them.
2. **The seek-preview extraction did not shrink `main()` at all** (4,719 → 4,719). It moved
   193 lines that lived *above* `main()` in the same file. That is why `main()` still needs
   the five extractions below: only code *inside* it will move the number.

`main()` also grew by ~59 lines during the audit work (lifecycle stages, checked
event-loop posts), which is expected: instrumentation costs lines, and the extraction work
has not started in earnest.

## Why this is the top structural problem

`main()` is 4,719 lines with 130 Slint callbacks wired inside it and 109 `.lock().unwrap()`
calls. Because it is one function, none of its behaviour can be unit-tested: the 103 tests
in `vfm-app` all cover small free functions, and the wiring (open media, swap, resume,
queue advance, subtitle sync) has zero coverage. Every extraction below is therefore also a
testability project.

## Ownership model (applies to every extraction)

Today the shared state is a scatter of `Arc<Mutex<_>>` locals plus five process-wide
`static`s. The model these extractions move toward:

**One `AppContext`, created once in `main()`**, holding the handles that are genuinely
shared:

| field | type | owner |
|---|---|---|
| `settings` | `SettingsStore` (cloneable) | context |
| `db` | `Rc<LibraryStore>` | context (UI thread only) |
| `player` | `Arc<MediaPlayer>` | context |
| `instance` | `Arc<Instance>` | context |
| `current_path` | `Arc<Mutex<PathBuf>>` | context |
| `ui`, `pip`, `lib` | `slint::Weak<…>` | context |

**Controllers own their own mutable state.** They receive `&AppContext` at construction and
expose methods; they never reach into another controller's fields. Cross-controller effects
go through method calls, or a channel when the caller is a worker thread.

**No new process-wide `static`s.** The five that exist must migrate into the controller that
owns them:

| static | moves to | note |
|---|---|---|
| `AB_LOOP` | `PlaybackController` | the A–B watcher thread becomes a field-guarded loop |
| `SUBTITLE_TRACK` | `SubtitleController` | remembered track id for the toggle |
| `VIDEO_ASPECT` | `PlaybackController` | read by the presenter via the frame bridge |
| `VIDEO_LOOK` / `VIDEO_TRANSFORM` | `VideoLookController` (or playback) | written by sidebar callbacks |
| `FRAME_SEED` / `OPEN_GENERATION` | `PlaybackController` | generation counter already scoped to media opens |

**Threads get `Arc` of the data they need, never a UI handle**; results return through
`on_ui_thread()` (which now reports a dead event loop instead of swallowing it).

**Teardown has one order, owned by `WindowController`:** stop the player → detach event
subscriptions → drop the frame bridge → save window state/progress → exit. This is also the
place where the close-safety question from the audit is answered (see
`docs/testing.md`), so the ordering is written down in one place instead of being implied by
the tail of `main()`.

## The five extractions, in order

Each is **one commit**, must keep `fmt`, `clippy -D warnings`, `cargo test --workspace`
green, must not grow `main()`, and is measured with `scripts/main_size.py`.

| # | controller | takes over | risk |
|---|---|---|---|
| 2 | `PlaybackController` | `swap_media`, `swap_media_location`, resume/save progress, rate/volume/seek, A–B loop thread, `align_video_to_source`, engine-test helpers | **high** — touches libVLC lifecycle and the statics above |
| 3 | `SubtitleController` | discovery, encoding choice, `SyncMemory` persistence, track/language refresh, overlay timing | medium |
| 4 | `LibraryController` | nav history, search/sort/filter, folder scanner worker, thumbnails, playlists, recent list | medium — mostly already in `library_ui` |
| 5 | `WindowController` | window creation/show/hide, theme + language application, window-state persistence, idle watchdog, close teardown | high — this is where a close bug would live |
| 6 | `SettingsController` + `QueueController` | settings window wiring, presets, queue rows/advance | low |

**Definition of done:** `main()` under ~300 lines: parse args → build `AppContext` → build
controllers → wire callbacks → run event loop → call `WindowController::shutdown()`.

## What is explicitly *not* in scope

- No behaviour changes while extracting (a fix and a move never share a commit).
- No new dependencies to do it.
- The Slint side is untouched; the 121 properties of `PlayerWindow` stay as they are until
  the Rust side is small enough that a Slint refactor is reviewable.
