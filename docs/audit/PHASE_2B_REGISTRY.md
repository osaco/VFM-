# VFM Phase 1 — Issue Registry (historical record; Phase 2B closeout appended)

> Phase 1 and intermediate 2B notes below preserve the status as known at those checkpoints. The
> final `2B-1 closeout` section is authoritative for the current scoped checkpoint.

Status key: PASS / FAIL / INCONCLUSIVE / ACCEPTED / OPEN (not fixed in Phase 1).
Commits: 5919fe8 (baseline) · 6ff0bd5 (LibraryPanel extraction) · e908e30 (open-player order) · a77e80a (close-library order). HEAD = a77e80a.

## Accepted product decisions (window behavior)
- DEC-1: Ctrl+L transitions Player -> Library.
- DEC-2: Library X restores Player; app does NOT terminate.
- DEC-3: Player X terminates the app cleanly.
- Status: ACCEPTED (product decision). Lifecycle fixes accepted on runtime evidence.

## Lifecycle
- LIFECYCLE-1 — `on_open_player` hid Library before showing Player; zero visible windows; KeepAlive dropped; winit exited. Fixed in e908e30.
  - Evidence: before fix, `close` split 3/3 exited; `restore` split 2/3 exited; original build 3/3 valid restore runs exited.
  - After fix: restore-fix-1..3 PASS (player-visible-library-hidden, no exit); cycle-fix-1 PASS (3 transitions).
  - Status: PASS (fixed, verified).
- LIFECYCLE-2 — `on_close_library` hid the last visible window when Player was hidden; app exited. Fixed in a77e80a.
  - Evidence: closecyc-closecyc-1/2/3 PASS (3 Library open→X cycles each, player visible after every close); CLOSECYC-PLAYER-CLOSE-EXITS PASS in all 3 (process-exited-after-player-close). cycle-fix2-1 PASS (3 cycles, regression after fix).
  - Status: PASS (fixed, verified).
- LIFECYCLE-3 — Whether Library-only state should ever exit: resolved by DEC-2 (never exits; Player restored).
  - Status: ACCEPTED (decision recorded).

## Add to Queue
- QUEUE-SPLIT — Split build (queue3-fix-1, HWND/PID/exe-verified, final PNG viewed):
  - Startup media seeded the queue (initial capture: one entry, 1080p60).
  - Sequence: add A, re-add A, add B.
  - Final QueuePanel (05-player-final-queue.png) shows 4 rows: 1080p60 (current/highlighted, row 1 = seed), 1080p60 (row 2 = A), 1080p60 (row 3 = A re-add), 4k30 (row 4 = B).
  - Queue is in-memory (`queue.lock().enqueue`, main.rs ~1127); `library.sqlite` `queue` table is not the source of truth; `crates/core/src/queue.rs` enqueue is plain push (no dedup).
  - Status: PASS for the tested run (split build only).
- QUEUE-ORIG — Original build (queue3-orig-1): Library adds completed; process exited at open-player (LIFECYCLE-1); final queue not readable.
  - Status: INCONCLUSIVE. Not a Queue implementation failure. No Original/Split parity claimed.
- QUEUE-HARNESS-1 — queue3-fix-2 (split repeat): final Q missed; QueuePanel not open in 05 capture; Windows battery toast overlays bottom-left.
  - Status: INCONCLUSIVE (not evidence). Harness/focus issue, not an app result.
- QUEUE-HARNESS-2 — queue3-fix-3 (split): Library never shown; failed before any Add click.
  - Status: INCONCLUSIVE. Harness flake.
- QUEUE-DEDUP — Duplicate entries are allowed.
  - Status: OBSERVED BEHAVIOR (pre-existing; not a regression). Not fixed in Phase 1.

## Pre-existing findings (not caused by LibraryPanel extraction; same in both builds)
- PRE-GRID — Grid view does not switch views (`view-mode` wiring, main.rs ~875).
  - Status: OPEN / pre-existing. Not fixed.
- PRE-SEARCH — Search filtering not wired (core `LibraryFilter` exists at crates/core/src/library.rs:392; UI wiring missing).
  - Status: OPEN / pre-existing. Not fixed.
- PRE-PLAYLISTS — Playlists empty (`Section::Playlists` returns empty).
  - Status: OPEN / pre-existing. Not fixed.
- CB-SEARCH-CHANGED — `search-changed` declared library.slint:652, handled main.rs:850, never invoked.
  - Status: OPEN (static analysis; no runtime confirmation). Retain/wire/remove decision deferred.
- CB-PLAY-ALL — `play-all` declared library.slint:646, handled main.rs:1145, no invoking button.
  - Status: OPEN (static). Retain/wire/remove decision deferred.
- CB-OPEN-STREAM — `open-stream` declared library.slint:656, handled main.rs:983; live via "Open stream" button (library.slint:420).
  - Status: LIVE (confirmed by static wiring).
- OPEN-ROW-1 — `lib.on_open_row` (main.rs ~1068–1126) does NOT hide Library or show Player, although the nearby comment (~1055) says it does. Plays item, enqueues if absent, sets current/now-playing/PiP. Identical in both builds (Open Media double-click, EN).
  - Status: OPEN / pre-existing doc-code mismatch. Not refactored.
- BLACK-STRIP — Bottom black strip in LibraryWindow mini-player area; 12 px strip seen in forced-position runs (split 1, orig 1, orig 2) at y=192; none in 9 default-position runs.
  - Status: INCONCLUSIVE. Monitor-edge capture artifact is a hypothesis only.
- HAREFS-1 — hover-row highlight differs in AR interactive run (split vs orig), not confirmed by rerun.
  - Status: INCONCLUSIVE.

## Documentation / evidence hygiene
- DOC-COMPARE-1 — `docs/compare/phase-1-library-before-en.png` and `docs/compare/phase-1-library-panel-after-en.png`, added by 6ff0bd5, are byte-identical (same MD5 8f927cbe0ff02b9ce3a1caefbf76974a). The "before" file is not a distinct before capture.
  - Status: OPEN (documentation defect). Not changed; accepted commit is immutable.

## Working-tree state (outside accepted commits)
- User-owned: `docs/audit/FIGMA_APP_AUDIT_AR.md` (modified, +27) — untouched.
- User-owned: `vlc-help.txt` (untracked) — untouched.

## Phase 1 verdict
- EXTRACTION ACCEPTED — FUNCTIONAL PARITY PARTIALLY VERIFIED.
- Lifecycle: PASS (LIFECYCLE-1, LIFECYCLE-2).
- Queue: PASS for split tested run; INCONCLUSIVE for original build.
- Phase 3 not started.

---
# Phase 2B — Library function parity (authorized, 3 checkpoints)

Naming: Phase 2A = audit (ACCEPTED). 2B-1 = seam+state. 2B-2 = view/search/open-row. 2B-3 = background scan.
T6 = rail + library panel inside PlayerWindow (Phase 2C/3). WP-7 Playlists deferred (PHASES.md Phase 4 is its brief).

## 2B-1 PRE-FLIGHT (done 2026-.., session 1)
- Independent agent spot-check (fresh agent, no prior context, deepai/claude-sonnet-5-5;
  first attempt on claudeAgent/claude-sonnet-5-5 failed with provider API errors):
  LIB-01 AGREE, LIB-02 AGREE, LIB-03 AGREE, LIB-04 AGREE (caveat: comment self-contradicts),
  LIB-05 AGREE (agent did not open core/playlist.rs), LIB-17 AGREE. 6/6 agree, 0 disagree.
  Extra findings adopted:
  - VfmSearchField has 5 call sites; library.slint:413 reuses it as a PATH box (network form).
    A new search callback would fire there too -> must be opt-in/guarded.
  - LibraryPanel does NOT declare search-changed at all (only LibraryWindow:652) -> WP-4 must add it to the panel.
  - No Slint `global` in library.slint; Strings/Theme are export globals in strings.slint/theme.slint.
  - No set_view_mode/view-mode writer exists anywhere.
- VFM-001: NOT FOUND. Repo-wide grep finds no work item "VFM-001" (only product version "VFM-1.0.0").
  Cannot confirm "closed in registry" — no such ID exists in /d/vfm-tmp/p1/registry.md or repo docs.
  Awaiting user to supply the item/location.
- Clean-checkout result: NOT run this session. BLOCKED by disk: D: 3.9 GB free, C: 3.0 GB free (99% used).
  A fresh CARGO_TARGET_DIR release build would likely exhaust the volume. Needs a decision.
- docs/testing.md is STALE: it states 293 total tests (89 app + 187 core + 7 platform + 10 wrapper);
  Phase 1 recorded 335 passing. Must be corrected at 2B-1 with exact totals.

## WP-1 DESIGN NOTE (status: awaiting approval; no code written)
Decision: trait-object sink `LibrarySink`, implemented directly on both generated window types.
Rejected: Slint global bridge (globals are per-window-instance, needs a window handle anyway,
adds shared mutable state, risks two divergent copies when both windows exist -> conflicts with
"one authoritative navigation state").
Key enabling fact: crate::{LibraryWindow, PlayerWindow} are both generated in this crate, so
`impl LibrarySink for LibraryWindow` / `for PlayerWindow` are legal local impls -> existing call
sites (goto_section &w, refresh_lib &w ...) keep compiling unchanged at 2B-1 = zero behaviour change.
Pitfall to encode: trait method names must not collide with generated inherent setters
(PlayerWindow already has `playing` -> `set_playing`); impl bodies must use type-qualified calls
(PlayerWindow::set_playing(self, v)) or recursion. Rust's unconditional_recursion lint is the backstop.
Retyped functions (complete list): library_ui::apply_section, library_ui::push_rows,
main::refresh_lib, main::goto_section, LibNav (lib field + shown()), plus trait impls on LibraryWindow.
NOT retyped at 2B-1: strings_ui::apply_library (per-window globals; revisit in 2C/3),
main.rs:761 LibraryWindow::new (construction), window show/hide call sites.

## 2B-1 checkpoint history
- First WP-1 design note omitted `LibNav`'s concrete `ComponentWeak` strategy and overstated the
  trait surface. The provisional source changes were restored; the amended design note below was
  then accepted before implementation resumed. The restoration was temporary, not current status.
- Approved scope: panel property state only (not callback ingress or lifecycle); implement for
  `LibraryWindow` only in 2B-1. `LibNav` uses `LibraryHost::StandaloneLibrary(Weak<LibraryWindow>)`
  until T6 actually hosts the panel. Add `PlayerWindow` only at that later integration.
- Debug baseline captured before any source edit at HEAD a77e80ab98fdfcb37802f36a0018e8a6323e1e08:
  `/d/vfm-tmp/p2b/cap-base-en.png` sha256 d2f7ae5cfb560ae4e4a5391d100ba5a6544eac59cafdc5d2373abfc84a290433;
  `/d/vfm-tmp/p2b/cap-base-ar.png` sha256 6f99b6f8f5668973b4d296356d5cf1b241ec2f8ffde102a54920cc5db0f69bef.
  Both 1600x900, window origin (40,40), PID EN 26312 / AR 24656, `D:/vfm-build/vfm-2hy/debug/VFM.exe`, library.sqlite fixture
  SHA256 89a2318c76452be80e1d743f163f3dd96623b2b05604aa06985c6b5501238362, harness
  `/d/vfm-tmp/p2b/cap.py` derived from `/d/vfm-tmp/libcap.py`, PrintWindow(PW_RENDERFULLCONTENT)
  with normal fallback, top-down BGRA via GetDIBits, cursor moved to (1918,1078). A repeated EN
  capture was byte-identical (same SHA256). Capture timestamps available via file metadata.
  The first attempt using libcap.py copied a live SQLite WAL while another process held the DB,
  never reached event-loop-start, and produced no PNG; this was fixed by freezing the fixture.
- Debug binary build succeeded incremental (`cargo build -p vfm-app`; 16.12s), proving debug
  launch works on this host. PID 7112 was identified as user-owned desktop VFM and left untouched.
- During provisional WP-1/WP-2 edits (now reverted), generators PASS; fmt PASS; release clippy
  PASS; release tests PASS: 105 app + 213 core + 9 platform + 10 wrapper = 337 passed, 0 failed
  (up from stale README/testing.md 293 and Phase 1 335). sqlite3.dll copied to release/deps.
  These gates validated the provisional patch, not the current clean repo. No post-edit captures,
  pixel diff, T-07/T-08 runtime, or stream-add screenshot completed.
- Disk D: was 3.9GB before release gates, 2.0GB after (100%); no deletions. Clean checkout remains
  explicitly DEFERRED (release blocker) per user's instruction. No release build for 2B-1.
- VFM-001 reconciliation: `git ls-files crates/core/src/color.rs` empty; file absent; `git log -1
  -- <path>` empty; grep across crates found no `color.rs` or `mod color` references. N/A in this
  tree (recovery-track ID only; no item here to close).
- Spot-check succeeded (not blocked by concurrency cap after retry): six claim verdicts recorded
  above in PRE-FLIGHT; all six agree.

### WP-1 amended design note (approved conditional resolved before resuming code)
1. `LibrarySink` mirrors the complete LibraryPanel *property* API (state in/out surface), not
   LibraryWindow's whole API. T6 can host the same panel contract in PlayerWindow without trait
   redesign. It does not abstract panel callbacks, which are event ingress, nor window lifecycle.
2. In 2B-1, implement `LibrarySink` for LibraryWindow ONLY. No PlayerWindow impl/property yet;
   add it only when T6 actually hosts the panel. No dead implementation.
3. `LibNav` uses an enum host handle: `LibraryHost::StandaloneLibrary(Weak<LibraryWindow>)` only
   in 2B-1. ComponentWeak stays concrete inside the enum variant. Add `PlayerPanel(Weak<PlayerWindow>)`
   only when T6 hosts it, then route the host-specific lifecycle accordingly. `LibrarySink` remains
   the UI surface abstraction; host enum remains the lifecycle handle. This distinguishes their roles.
4. Replace "provably zero-behaviour-change" with "verified by gates + pixel-diff". WP-2's LIB-07/08/11
   fixes are intentional and separately proven by T-07/T-08 + stream-add capture.

### 2B-1 resumed implementation checkpoint (not accepted; no commit)
- Current edits: `crates/app/src/library_ui.rs` adds the full LibraryPanel property contract to
  `LibrarySink` and implements it only for `LibraryWindow`; `push_rows` clears both controller and
  widget selection. `crates/app/src/main.rs` uses the standalone enum handle and applies refresh/
  navigation helpers to `dyn LibrarySink`. Stream submission rejects an empty parse result and,
  after at least one successful store insert, visits Network through `goto_section`, refreshing
  rows/sidebar/breadcrumb/history and hiding the form. `library.slint` is unchanged.
- Current-tree checks PASS: generators (`python tools/generate_strings.py --check`,
  `python tools/generate_theme.py --check`, `python tools/generate_icons.py --check`),
  `cargo fmt --all -- --check`, `git diff --check`, and
  `TMP=D:/tmp TEMP=D:/tmp CARGO_TARGET_DIR=D:/vfm-build/vfm-2hy CARGO_INCREMENTAL=0 cargo check --offline -p vfm-app -j 1`
  (dev check finished in 35.05 s with no warnings). The first check run had a temporary
  `dead_code` warning for reserved trait members; the trait now has an intentional allow and the
  clean check was repeated successfully.
- D: free space was 385 MB after debug check (100% used); no release clippy, tests, release build,
  or runtime captures attempted. Mandatory `cargo clippy --release --workspace --all-targets -- -D warnings`
  and `cargo test --release --workspace` remain unverified on this working tree. No T-07/T-08
  runtime or post-edit EN/AR pixel-diff/stream-add evidence. `docs/testing.md` records this honestly.
- Therefore 2B-1 is INCOMPLETE / NOT ACCEPTED. Clean-checkout/release integrity remains a deferred
  release blocker. No cleanup or commit. User-owned `docs/audit/FIGMA_APP_AUDIT_AR.md` and
  `vlc-help.txt` remain untouched.

### Resumed 2B-1 execution (after the explicitly approved cleanup; still NOT ACCEPTED)
- Disk gate: D: began at 223 MB free. The sole approved deletion was
  `D:\\vfm-build\\vfm-2hy\\debug\\incremental` (reported 2.40 GB); D: then had 2,545 MB free.
  No other cleanup path was touched. The active other-project
  `cargo build --release -p player-app -j 1` remained on `D:\\vfm-build\\target` and was not stopped
  or modified. Before the current debug workspace tests D: had 2,467 MB free; after them 2,466 MB.
- LIB-08 closed in source: removed the inert `LibraryPanel.section` property and its forwarded
  `LibraryWindow.section` property in `crates/app/ui/library.slint`; sidebar click/key handlers no
  longer write `sidebar-index`. Rust navigation owns the index through `apply_section`.
  `push_rows` now clears both `LibraryController.selected` and widget selected-index (-1).
- Added windowless seam tests in `crates/app/src/library_ui.rs`:
  `apply_network_syncs_sidebar_breadcrumb_and_history_without_a_window` and
  `push_rows_clears_controller_and_widget_selection_without_a_window` (T-07/T-08 coverage).
- Current-tree gates PASS (debug profile): generators; cargo fmt/check; git diff --check;
  `CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=D:/vfm-build/vfm-2hy cargo clippy --offline --workspace --all-targets -- -D warnings`;
  `CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=D:/vfm-build/vfm-2hy cargo test --offline --workspace -j 1`
  (337 passed, 0 failed: 105 app + 213 core + 9 platform + 10 wrapper); and
  `CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=D:/vfm-build/vfm-2hy cargo build --offline -p vfm-app -j 1`.
  All cargo invocations also set `TMP=D:/tmp TEMP=D:/tmp`. The tested profile is debug, not the
  deferred README release gates.
- Test-count reconciliation: the a77e80a source has 103 app test attributes; the current tree has
  105, including exactly the two tests above. The current 337 count is therefore 335 baseline tests
  plus these two. The earlier provisional 337-test log remains unsubstantiated as to which tests it
  ran; it is not retroactively attributed to T-07/T-08.
- Recovery artifacts and their provenance are archived under
  `docs/audit/evidence/recovery-clean/README.md`; they belong to a detached clean checkout of the
  separate `D:/تجاربي/VLC MAINE` project at `7e8ce839`, not this VFM 2 HY tree. No explicit
  VFM-001 cross-track linkage was found; VFM-001 remains N/A in this tree, not closed by those logs.
  Proposed later cleanup candidates are listed in that README only; no further deletion was done.
- Baseline PNGs and capture provenance are archived under `docs/compare/phase-2b-1/`. Current-tree
  EN/AR captures and pixel diffs, stream-add runtime evidence, and final docs/testing.md update
  remain pending. Phase 2B-1 remains NOT ACCEPTED; no commit or later-phase work.

### 2B-1 closeout (scoped checkpoint accepted; no commit)
- The T-07 test now seeds one stored stream and asserts `apply_section(Network)` delivers one row to
  the sink while syncing controller section/history, sidebar index, translated breadcrumb, and
  network form state. T-08 asserts both controller selection is `None` and widget selected-index is
  `-1` after `push_rows`.
- Final current-tree gates PASS on the debug profile: generators, fmt check, `git diff --check`,
  `TMP=D:/tmp TEMP=D:/tmp CARGO_TARGET_DIR=D:/vfm-build/vfm-2hy CARGO_INCREMENTAL=0 cargo clippy --offline --workspace --all-targets -- -D warnings`,
  `TMP=D:/tmp TEMP=D:/tmp CARGO_TARGET_DIR=D:/vfm-build/vfm-2hy CARGO_INCREMENTAL=0 cargo test --offline --workspace -j 1`
  (337 passed, 0 failed: 105 app + 213 core + 9 platform + 10 wrapper), and the debug build
  `TMP=D:/tmp TEMP=D:/tmp CARGO_TARGET_DIR=D:/vfm-build/vfm-2hy CARGO_INCREMENTAL=0 cargo build --offline -p vfm-app -j 1`.
  No release-profile command was run.
- Runtime evidence is documented in `docs/compare/phase-2b-1/README.md`: fresh EN/AR initial-state
  captures are byte-identical to their pre-edit baselines (0 changed pixels); sidebar clicks update
  Network selection/breadcrumb and show the translated URL form; successful submission of
  `https://example.test/live.m3u8` stores one `('https://example.test/live.m3u8', 'live')` row per
  fresh profile, hides the form, and shows the Network row. Back returns Home and Forward returns
  Network in both languages. No playback or external stream fetch was attempted.
- Debug executable used for runtime capture: `D:/vfm-build/vfm-2hy/debug/VFM.exe`, SHA-256
  `0bc1e116f6e0f9adbaa486725132743e756fe59dcbc578db5a154a8117578155`.
- `docs/testing.md` and this registry now record the 337-test current-tree result, named T-07/T-08
  tests, runtime evidence, profile deviation, and deferred release blocker. At the final status
  check, D: had 2,518,159,360 bytes free (~2,402 MiB; this can vary while the other build runs).
  The concurrent other-project release-build runner remained active on `D:/vfm-build/target`
  (`cargo build --release -p player-app -j 1`; runner PID 10004, pwsh PID 4504); it was not stopped
  or modified.
- **Status: Phase 2B-1 scoped checkpoint ACCEPTED.** This does not complete T6: the library panel is
  still standalone and is not hosted in PlayerWindow. Clean-checkout/release integrity remains a
  deferred release blocker. No staging, commit, Phase 2B-2, Phase 2B-3, or later-phase work was
  performed. Preserve user-owned `docs/audit/FIGMA_APP_AUDIT_AR.md` and `vlc-help.txt`.

## Read-only closure round + WP-3/WP-4/WP-6 design note (approval required; no code)

### A. Closure answers

1. **LIB-08 — CLOSED.** `crates/app/ui/library.slint` was edited. Its exact scoped diff is
   `1 file changed, 1 insertion(+), 4 deletions(-)` (`git diff --stat -- crates/app/ui/library.slint`):
   the inert `LibraryPanel.section` and `LibraryWindow.section` forwarding property are removed;
   both Slint writes to `sidebar-index` are removed (keyboard activation and click), with click
   now emitting only `sidebar-clicked(i)`. No-open-state EN/AR captures remain byte-identical to
   their baselines (0 changed pixels); interactive Network clicks visibly highlight Network in
   both EN and AR (`docs/compare/phase-2b-1/network-{en,ar}.png`), and T-07 asserts the Rust sink
   receives `Section::Network.index()`. Sidebar-click highlight regression: **not reproduced**.
2. **T-07/T-08 — PRESENT as automated windowless seam/integration tests, not end-to-end window
   tests.** Exact test names are
   `apply_network_syncs_sidebar_breadcrumb_and_history_without_a_window` and
   `push_rows_clears_controller_and_widget_selection_without_a_window`, both in
   `crates/app/src/library_ui.rs`. T-07 seeds a stream and checks row delivery, Network/controller
   state, history, sidebar index, breadcrumb, and network form; T-08 checks the controller and
   widget selection reset.
3. **335 → 337 — RECONCILED BY NAME; the 2-test hypothesis is confirmed.** Baseline `a77e80a`
   contains 103 app `#[test]` attributes and the current source contains 105; a recursive source
   count shows the only two added app test attributes are precisely T-07 and T-08 above, with no
   count change in the other app test files. Core/platform/wrapper remain 213/9/10. Thus the
   documented full workspace result 337 = 335 + those two tests. Caveat: the requested
   `docs/audit/evidence/2b-1-tests.log` does **not** exist in this checkout, so there is no archived
   raw test listing to cite; the previous “unsubstantiated” count entry is closed by this named
   source-delta reconciliation, not by pretending that missing log was read.
4. **Disk/process —** Current D: free at this read-only check: **2,564,386,816 bytes** (~2.39 GiB).
   The approved incremental cleanup was already executed before this round: D: was 223 MB free;
   only `D:\vfm-build\vfm-2hy\debug\incremental` was deleted (reported 2.40 GB), leaving 2,545 MB
   free. An external harness pipeline on protected `D:/vfm-build/target` is active: its `cargo
   build --release -p player-app -j 1` step is **running**, not finished (observed cargo PIDs 4396 /
   19236 and rustc PID 21620). This checkout did not touch the target or process. Current free
   space is not blanket authorization/headroom assurance for the 10k fixture plus captures plus
   deferred release gates: recheck before every heavy step, maintain the 500 MB hard stop, and
   plan/sequence those gates without interfering with that external pipeline.
5. **Recovered `vfm-clean` harvest —** The archived checkout is clean, detached HEAD
   `7e8ce839da31b3763a405443086204bdc0916445` (`VLC MAINE`, a separate project/remote, not VFM 2 HY).
   Its recovered gate log reports 165 passing tests (13 GPU + 35 subclass teardown + 105 app + 12
   wrapper, 0 failures); its release log reports a successful release build in 59m54s. Provenance
   and hashes are in `docs/audit/evidence/recovery-clean/README.md`. These artifacts do **not**
   satisfy VFM's clean-checkout gate. Registry disposition: **VFM clean-checkout/release integrity
   remains OPEN; there is no qualifying evidence in any tree.** No explicit VFM-001 linkage was found;
   VFM-001 remains N/A in this tree, not closed by the harvest. The former cleanup proposal for
   `D:\tmp\vfm-clean` and `D:\tmp\vfm-verify` is **WITHDRAWN**: ownership is unconfirmed and either
   directory may contain active work. Do not delete them; Osama will decide later.

### B. Amended design note — WP-3 / WP-4 / WP-6 (approved; implementation split below)

#### WP-3 — Views, virtualization first

- **Choice: (i), a Slint `ListView` of Rust-chunked grid rows.** Phase 4 explicitly requires 10k+
  items with virtualized lists; capped paging would postpone that requirement and introduce page
  navigation/state. Slint 1.19's ListView repeater materializes viewport rows, unlike the current
  `Flickable` + flat `for row[i] in root.rows` grid, which creates one card delegate per item.
- Rust owns layout calculation and supplies `GridRow` chunks. For usable logical viewport width W,
  card minimum width M=`Theme.thumbnail-width`, horizontal gap G=`Theme.space-3`, and side padding
  P, compute `columns = max(1, floor((W - 2P + G)/(M + G)))`; chunk the filtered/sorted rows into
  that many cells. Slint reports viewport width changes; Rust rechunks only when `columns` changes,
  preserving the selected/scroll anchor item index. Slint renders the received chunks; it does not
  compute filtering, sorting, or column layout. Prototype/validate ListView behavior with the
  project's pinned Slint 1.19 renderer before implementation.
- **Expected delegate/memory shape:** at a representative 1600×900 capture with ~600 logical px
  content height, current card geometry is ~106 px high plus a 12 px row gap (118 px pitch), so
  about 6 visible rows. At 6 columns, allow at most 8 realized grid-row delegates (visible rows
  plus one partially visible row at each edge), i.e. **≤48 card delegates**, rather than 10,000.
  Delegate memory is O(columns × visible rows); row metadata remains O(10,000). Do not eagerly
  decode/cache all thumbnails in `to_slint`: request image data as cells materialize and cap decoded
  thumbnails at a proposed 64-entry LRU. At 132×74 RGBA this is approximately 2.5 MB decoded image
  payload, plus metadata/framework overhead. T-28 records actual private bytes and peak; this is a
  budget proposal to verify, not a measured claim.
- **T-28 acceptance harness:** create a deterministic 10,000-row fixture, exercise grid/list/detail,
  change viewport widths across at least three column counts, scroll top→middle→bottom and back,
  and record realized row/card delegate high-water count, private-bytes delta/peak, loaded thumbnail
  cache count, and per-frame scroll timings. Require delegate count to remain within
  `columns × (ceil(viewport_height / row_pitch) + 2)` (or document a measured ListView-specific
  bound), thumbnail cache ≤64, p95 scroll-frame time ≤33 ms, and no frame >100 ms. Add a
  test-only delegate-count probe (not model length) and record fixture generator, app hash, window/
  DPI geometry, harness, timing, and captures under `docs/`. Run the scenario in its own harnessed
  process with a hard 60-second watchdog; timeout is a failure and may terminate only that test's
  child process, never the unrelated player-app process. This protects the host from a non-virtualized
  regression.
- Rust is the single writer of `view-mode`: buttons emit `view-changed(mode)` only; no local Slint
  property mutation. Rust updates `LibraryController.view` and sinks the new view-mode to Slint,
  making the toolbar active state and rendered view projections of controller state. Persist view
  mode in `Settings` (`settings.rs`; default List and serde default for old files; bump the settings
  schema version per its existing versioning rule). Load/restore it at startup. Existing
  `library_sort` setting is already present; wire controller sort to it rather than inventing a
  second persistence path.
- Replace flat grid repeater with an explicit Rust `GridRow` wrapper/chunk model. Draw cached
  thumbnails inside the existing grid thumbnail area, with a localized/theme-styled fallback;
  preserve progress overlay. Add keyboard/mouse-accessible Add-to-queue and Pin controls in grid
  cells, routed through the existing Rust callbacks. Make tooltip flipping geometry-aware at the
  viewport/window edges for EN and RTL, not merely a fixed `!Theme.rtl` choice. Replace the literal
  9 px type size in `library.slint` with the closest semantic `Theme.text-*` scale token (proposed
  `Theme.text-1`), then compare at the existing capture DPI.

#### WP-4 — Search

- Add additive user-input events to `VfmSearchField`: edited text and explicit clear. The library
  toolbar opts into these events; preserve `text` two-way binding. Explicit clear must update query
  exactly once (no duplicate edited-empty + cleared refresh), and programmatic Rust text changes
  (including approved section-change clears) must not masquerade as user edits.
- Current `VfmSearchField` call sites (five): (1) `gallery.slint:202`, demo `search-text`; (2)
  `settings.slint:505`, settings `search-text`; (3) `settings.slint:814`, hotkeys `hotkey-query`
  (the existing `changed hotkey-query` → `hotkey-query-changed` path must remain); (4)
  `library.slint:357`, target Library toolbar; (5) `library.slint:411`, Network URL/M3U input,
  which must **not** feed library filtering. The four non-target fields retain their bindings and
  existing parent behavior; only the library-toolbar instance connects the new search callbacks.
  Add regression checks for typing/clear and bound text at every consumer, and verify the network
  URL never changes the library query. Note: settings root's `search-changed` is declared and
  handled in Rust but has no current Slint emission found; do not claim that path is working merely
  from the declaration—decide separately if wiring it is in scope.
- `LibraryFilter` remains the one search/sort/filter point: edited/cleared callback updates
  `LibraryController.query`, then invokes normal reload/`LibraryFilter::apply`; no Slint filtering.
  On a section change, clear both controller query and visible search text (approved behavior),
  including navigation through Back/Forward, without creating an edit loop. Do not add debounce
  pre-emptively: measure 10k search latency first; only propose debounce if profiling shows a
  material UI-blocking delay.

#### WP-6 — Open row

- After a row's media open/play and queue/current/now-playing state succeed, show PlayerWindow first,
  then hide LibraryWindow, preserving the established `e908e30` lifecycle order. If the player
  handle is unavailable or media open fails, do not hide the still-useful LibraryWindow. Fix the
  stale `main.rs` comment claiming Back/Forward use a widget `section` property and cycle the
  sidebar; history is controller-owned and that comment contradicts the implemented path. Add a
  runtime order/lifecycle regression check in addition to the test seam.

#### Riders / explicit decision

- **Sort surface:** exactly PHASES.md Phase 4's six dimensions—name, date, duration, size,
  unwatched-first, watched-first—with supported directions represented by all ten existing
  `SortMode` variants (name asc/desc; date newest/oldest; duration desc/asc; size desc/asc; the two
  watched orders). Labels are i18n EN+AR. T-04 exhaustively asserts a one-to-one label↔variant/index
  mapping over `SortMode::ALL`, including no missing/duplicate labels and that every UI option
  selects the expected variant.
- **`play-all` — DEFERRED.** Keep the existing Slint callback and Rust handler untouched; do not
  add a toolbar button or otherwise surface it in 2B-2. Owner: Playlists phase/workstream owner
  (WP-7). Trigger: when the Playlists phase defines the user-visible play-all flow against the
  approved `design/*.png` visual source of truth; revisit the existing handler then. The current
  Figma toolbar has no Play-all element.

### C. Amendments and authorized implementation boundary

- **T-28 delegate instrumentation:** use a test-only live-delegate counter in `VfmGridItem`, increment
  on initialization and decrement on destruction; this directly counts mounted card delegates,
  unlike thumbnail requests which can be cache hits/misses and are only a proxy. Keep the counter
  inaccessible in production UI. Measure memory as Windows process Private Bytes via
  `GetProcessMemoryInfo` for the dedicated test child, recording idle baseline, peak after fixture
  load, and peak while scrolling; separately record row metadata size and decoded thumbnail-cache
  bytes.
- **Flat-index mapping:** define one Rust helper `grid_position(index, columns) -> (row, column)` as
  `(index / columns, index % columns)` after guarding `columns > 0`; inverse helper
  `grid_index(row, column, columns, item_count) -> Option<usize>` rejects invalid columns and cells
  in the partial final row. Unit-test round trips across rows and the partial last row. Selection,
  keyboard navigation, and open-row must all use this mapping; retain stable flat item indices so
  LIB-11/T-08 selection-clear semantics remain unchanged.
- **RTL grid flow:** order each Rust chunk logically by increasing source index; in EN render column 0
  at visual left, in AR render column 0 at visual right (mirror row layout using `Theme.rtl`) while
  keeping the same flat item index. Capture and inspect AR grid as mandatory T-28 evidence.
- **Resize coalescing / fixed row height:** calculate columns after a coalesced 100 ms quiet period
  (cancel/replace the pending timer) and skip work if the resulting column count is unchanged. Set
  one fixed grid-row height from Theme-backed card metrics for ListView so its scroll estimator is
  stable across all rows.
- **LIB-18 — DEFERRED, library-only scope for 2B-2:** Settings root declares and Rust handles
  `search-changed`, but the Settings search field does not emit it. Do not broaden WP-4 or change
  Settings consumers in 2B-2. Fix recipe when Settings search is scheduled: wire the settings-header
  `VfmSearchField` user-edited/cleared callbacks to `root.search-changed` (programmatic query sync
  must remain silent), preserve the hotkey-query path, add EN/AR settings filtering and clearing
  regression tests, and verify every settings category. Owner: Settings workstream.
- **Phase split:** 2B-2a is authorized now: WP-4 library search, WP-6 open-row lifecycle/comment,
  sort surface/T-04 exhaustive guard, LIB-15 and LIB-16; add full sidebar-section EN+AR click/highlight
  verification because the LIB-08 local writers were removed. Complete gates and runtime evidence,
  then STOP at the 2B-2a checkpoint. 2B-2b is NOT authorized to start in this turn: WP-3 grid
  virtualization, thumbnails, queue/pin cards, view-mode persistence (LIB-01/12/13/14), and T-28
  10k fixture remain a later STOP checkpoint.

**STOP after 2B-2a.** No 2B-2b work, staging, or commit. Clean-checkout/release integrity is OPEN;
release-profile gates remain required before any commit.

### 2B-2a closeout (authorized slice recorded; no commit)

- **Implemented scope:** WP-4 library-only edited/cleared search callbacks and section-change query/text
  clearing; WP-6 Player-before-Library open-row order; all ten localized sort choices and persisted
  `Settings.library_sort`; T-04 exhaustive EN/AR sort-option/index coverage; LIB-15/16; eight-section
  sidebar interaction verification in EN and AR. The Arabic dropdown follow-up replaces the old
  in-window overflow menu with a clipped Slint `PopupWindow` above content and sizes the menu to show
  all ten sort options at the tested window size. `play-all` remains untouched/deferred.
- **Final debug-profile gates PASS:** string/theme/icon generator checks; `cargo fmt --all -- --check`;
  `git diff --check`; offline workspace Clippy with `-D warnings`; offline workspace tests (**340
  passed, 0 failed: 108 app + 213 core + 9 platform + 10 wrapper**); debug `vfm-app` build. Transcript:
  `docs/audit/evidence/2b-2a-dropdown-final-gates.log` (SHA-256
  `123d428a18190f9f0fd9925b5115a1c4e5157a42875741bfb0cad7e0a083038c`). The test/UI process added
  the installed VFM directory to PATH to resolve `sqlite3.dll`, which is absent from this working
  tree; the DLL is byte-identical to the tracked HEAD version. No vendor or protected build-target
  files were changed. No release-profile gate was run.
- **Runtime:** disposable profile `D:/vfm-tmp/2b2a-interactive`, local fixture
  `testdata/aspect/circle-4x3.mp4`; dropdown follow-up profile `D:/vfm-tmp/2b2a-clip-validation-ar`;
  final debug executable `D:/vfm-build/vfm-2hy/debug/VFM.exe` (SHA-256
  `8f307dd9fe2efeec2b02fa4f9c0705b56b90b723c36e4b45ead497471a58aaf1`). Search match/non-match,
  explicit clear, section-change clear, and opening the fixture row (Player shown before Library
  hidden) passed. The previous menu paint-over was reproduced in Arabic and fixed; fresh Arabic
  captures show the popup above content and all ten choices within its bounds at 1600×900. A real-
  mouse runtime pass selected each sort index and verified the corresponding persisted
  `library_sort` value; Down×9 + Enter also highlighted and persisted `watched_first`. All eight
  sidebar sections visually select exclusively when clicked: 8/8 EN and 8/8 AR. Capture hashes and
  runtime details are in `docs/compare/phase-2b-2a/README.md` and
  `docs/audit/evidence/2b-2a-dropdown-popup-runtime.log`.
- **Checkpoint: Phase 2B-2a scoped ACCEPTED.** This is not T6 completion: the Library panel remains
  standalone. Clean-checkout/release integrity remains OPEN. 2B-2b (virtualization, thumbnails,
  queue/pin cards, view-mode persistence, 10k T-28 fixture) is still unauthorized and was not started.
  No staging or commit. Preserve user-owned `docs/audit/FIGMA_APP_AUDIT_AR.md` and `vlc-help.txt`.
