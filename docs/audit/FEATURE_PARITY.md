# Figma feature parity — audit and implementation record

**Reference:** `design/source.fig` (byte-identical to `C:\Users\M.S.I\Downloads\VLC Redesign (Community).fig`) plus its 26 PNG exports in `design/`.
**App:** this repository at `HEAD` (commits listed in §7).
**Date:** 2026-12-03.

---

## 0. How this audit was actually performed (read this first)

The task assumed three specific gaps. The honest starting point is that **this model cannot
view images**, and the `.fig` archive cannot be decoded (recorded in
[FIGMA_COMPARISON.md](FIGMA_COMPARISON.md): the canvas payload is a compressed `fig-kiwi`
chunk that no available tooling unpacks). So the design was not inspected by eye.

Three evidence sources were used instead, and every claim below says which one backs it:

| source | what it gives | confidence |
|---|---|---|
| **Pixel measurement** (`tools/figma_geometry.py`) | frame sizes, export scale, band heights, panel widths, icon centres, surface colours — read numerically from the PNGs | high for geometry, none for semantics |
| **Code** (`crates/app/ui/*.slint`, `main.rs`) | what exists, what is wired, what is a placeholder | high |
| **Prior audits written with sight** (`FULL_FIGMA_VS_APP_COMPARISON_AR.md`, `UI_AUDIT.md`, `FIGMA_COMPARISON.md`) | component-level descriptions and frame ids | medium — second-hand, quoted as such |

**What this means for the reader:** geometry claims are measured; *semantic* claims ("this
button means X") are either quoted from the prior audits or explicitly marked uncertain. No
intended behaviour was invented.

### Two premises corrected by measurement

1. **"The right-side sidebar is missing" — not reproduced.** It exists, is wired, and
   renders. `RightSidebar` is instantiated in `player.slint`, driven by `SidebarState` with
   five tabs, and toggled by the `toggle-sidebar` callback (`main.rs` flips
   `sidebar_state.show`). Measured: with the sidebar open, a `#181818` panel occupying
   **315 logical px** appears anchored to the right edge (right-edge coverage 0.66); with it
   closed, no such panel exists. What was genuinely missing was any **visible control** to
   open it — the only entry points were `Ctrl+E`, the context menu, and the `--sidebar` CLI
   flag. That is the defect fixed below.
2. **"Two top-right buttons are missing" — partly reproduced, partly resolved.** The
   app's top-right cluster held only window controls (PiP · minimize · maximize ·
   fullscreen · close; all five measured at their declared 36 px pitch). The prior audit
   records that the Figma bar carries a `⋯` app menu and a panel toggle. Both are now
   implemented (§4) as real controls over existing behaviour.

---

## 1. Status legend

| status | meaning |
|---|---|
| **Implemented + verified** | present in code *and* confirmed by a test, a measurement, or an interaction run |
| **Implemented, incomplete** | present but missing states/branches or only partly wired |
| **Visually present, non-functional** | drawn but no behaviour behind it |
| **Completely missing** | no counterpart in the app |
| **Not applicable** | Figma-only artefact (component sheet, tool canvas) |

---

## 2. Measured layout facts (both sides, same method)

| measurement | Figma export | app (this build) |
|---|---|---|
| frame | `Player.png` 7680×4320 = **1920×1080 @4×** | 1280×720 logical (1600×900 at 1.25 DPI) |
| top bar height | **40 px** | 50 px physical = **40 logical** ✓ |
| bottom bar | 1025→1080 = **55 px** | 67 physical = **54 logical** ✓ |
| panel with `#181818` in player frame | **left**, x 0–426 | **right**, 315 logical wide (only when open) |
| top-right icon pitch | 36 px | 36 px ✓ |

The Figma player frame carries its browse panel on the **left**; the app's adjustment panel
sits on the **right**. They are different components, which is why "the right sidebar is
missing from Figma's player frame" and "the app has no right sidebar" can both feel true and
be wrong: Figma's right-hand sheet exists as its own export (`Subtitles.png`, 1600×3784,
section boundaries at y=88/114/192/200/344/518/699/730/842/949), not inside `Player.png`.

---

## 3. Feature parity matrix

### 3.1 Player window — top bar

| Component | Figma reference | Current state | Missing behaviour | Priority |
|---|---|---|---|---|
| Brand mark | left of bar; opens the **app menu** (quote: "زر العلامة … يفتح نافذة الإعدادات مباشرة بدل القائمة الرئيسية") | **Implemented differently** — 22 px accent square, opens **Settings** | Should open the app menu instead | P2 (behaviour change, needs sign-off) |
| `⋯` app menu | top-right; quote: "شريط علوي يحوي `⋯` (قائمة التطبيق)" | **Implemented + verified** (new) — 36 px button at `w-234`, opens the existing menu at 218 logical px wide, inset from the edge | — | done |
| Panel toggle | top-right; "زر طي السايدبار" | **Implemented + verified** (new) — 36 px button at `w-198`, toggles the right sidebar (315 logical px) | Figma's toggle targets its left library panel, which the player window does not own (see 3.5) | done (mapped, documented) |
| Folder breadcrumb | centre-left of bar | **Completely missing** in the player bar (the library window has its own) | Would need the library tree inside the player | P3 |
| `↗` (open external) | right of breadcrumb | **Completely missing** | Meaning not verifiable from pixels; not implemented (no guessing) | P3 |
| PiP | — (app-only) | **Implemented + verified** — measured at `w-162` | — | — |
| Minimize / maximize / restore | window chrome | **Implemented + verified** — measured at `w-90` (icon pitch 36) | — | — |
| Fullscreen | — | **Implemented + verified** — measured at `w-54` | — | — |
| Close | — | **Implemented + verified** — measured at `w-18` | — | — |
| Title text | centred | **Implemented** — elided `filename`; its width is now derived from the button cluster (`width - 80px - 7*36px - space-4`) so it cannot overlap the buttons as the bar grows | — | — |
| Drag / double-click-to-maximize | — | **Implemented** — `WindowMoveArea`, now shrunk to `width - 7*36` so the two new buttons are not drag targets | — | — |

### 3.2 Player window — right sidebar (`RightSidebar`)

| Component | Figma reference | Current state | Missing behaviour | Priority |
|---|---|---|---|---|
| Sidebar shell | `Subtitles.png` / `Property 1=expanded*.png` | **Implemented + verified** — 315 logical px, anchored right, `bg.surface`, above the click-away layer | Figma's sheet is 1440–1600 wide; app panel is fixed-ish — proportions not compared (no view) | — |
| Tab switching (5 tabs: subtitles/audio/video/playback/presets) | `Property 1=expanded*.png` states | **Implemented** — `state.tab`, `--sidebar N`, per-tab screenshots `phase-11-sidebar0..4` | Per-state visual comparison unverified (no view) | — |
| Close button | sheet header | **Implemented** — `close => show=false` | — | — |
| Subtitles tab (track, language, delay, speed, duration, font, colours, size, position, outline, format) | `Subtitles.png` sections | **Implemented** — callbacks `sidebar-track-selected`, `sidebar-language-selected`, `sidebar-setting-changed` are all wired in `main.rs` | ASS styling is partial (documented in `SIDEBAR_ADVANCED_PLAN.md`) | P2 |
| Audio tab (device, delay, EQ presets, 10 bands, preamp) | `Settings - audio.png` | **Implemented** — `eq-band-changed`, `option-changed` wired | Two-pass / spatial / stereo widening are Figma-only and need `aout` filters that cannot load here (documented) | P3 |
| Video tab (crop, sharpen, posterize, sepia, grain, brightness/contrast/saturation/hue/gamma, zoom, aspect, rotate, flip) | `Settings - audio.png` (video controls) | **Implemented** — live look pipeline in `vfm-core::look` + presenter transform | — | — |
| Playback tab (speed, sleep timer, waveform, metadata) | `Player.png` metadata region | **Implemented** | Sleep timer semantics not verified end-to-end | P3 |
| Presets tab | `Property 1=expanded*.png` | **Implemented** — save/rename/delete/apply, scoped folder/global | — | — |
| Timeline (chapters/bookmarks) in sidebar | `Subtitles.png` timeline section | **Implemented** — `timeline-action` wired | — | — |
| **Visible entry point** | (Figma shows the panel persistently) | **Was missing** — now **Implemented + verified**: top-bar button toggles it, click test open→close→open | — | done |

### 3.3 Player window — transient panels

| Component | Figma reference | Current state | Missing behaviour | Priority |
|---|---|---|---|---|
| Context / app menu | `right-click menu.png` (frame 6065:13616) | **Implemented + verified** — opens on right-click *and* now from `⋯`; Esc closes it (verified: panel present → gone after Esc) | Menu item actions verified only for open/close (item-click path unchanged) | — |
| Audio popover | — | **Implemented** — `audio-popover-show`, live `audio_track_descriptions` | — | — |
| Subtitle popover | — | **Implemented** | — | — |
| Queue popover | `Player.png` queue region | **Implemented** — `queue-show`, move/clear callbacks wired | — | — |
| Continue-watching card | `Player.png` | **Implemented** — `continue-show` | — | — |
| Seek preview card | — | **Implemented** — headless grabber + cache | — | — |
| OSD | — | **Implemented** — `invoke_osd` | — | — |
| Hide-UI mode | `Player - hide UI` frame | **Implemented** — `chrome-hidden` | — | — |
| Music mode | `Player - Music` frame | **Implemented** — `music-mode` | — | — |
| Miniplayer / PiP window | `Miniplayer` frame | **Implemented** — `PipWindow` | — | — |

### 3.4 Player window — control strip

| Component | Figma reference | Current state | Missing behaviour | Priority |
|---|---|---|---|---|
| Transport (prev/play/next), time, seek, duration, volume cone, 4 trailing icons | `Player.png` bottom bar (55 px in Figma, 54 in app) | **Implemented** — order matches the prior audit's quote: `Previous · Play · Next · Elapsed · Seek · Duration · Speaker · Volume cone · Audio/Subtitles/Settings/Queue` | Verified structurally; SSIM chrome score is 0.346 (see [FIGMA_FIDELITY.md](FIGMA_FIDELITY.md)) | P2 for visual polish |
| Customizable bar + profiles | `Player - customize`, `Profiles` | **Implemented** — `CustomizeWindow`, layout engine in `vfm-core::layout` | — | — |
| All states (hover/pressed/focus/disabled) | Figma component states | **Implemented** — `VfmIconButton` carries them; gallery exposes `state.*` | Expanded/selected states are per-component, not systematically audited | P3 |

### 3.5 Library and the missing left rail (largest remaining gap)

| Component | Figma reference | Current state | Missing behaviour | Priority |
|---|---|---|---|---|
| Left icon **rail** (7 icons) inside the player | `Player.png` / `Player-1.png` (left panel measured **0–427 px** and **0–236 px** in the two frames) | **Completely missing** — the app uses a separate `LibraryWindow` for navigation | Would require hosting library navigation inside `PlayerWindow` | **P1** (largest, architectural) |
| Library browse panel beside the video | same frames; quote: "شريطًا جانبيًا من طبقتين (Rail من 7 أيقونات + لوحة تصفح المكتبة)" | **Completely missing** in the player; equivalent exists as its own window | Same as above | **P1** |
| Library window itself (grid/list/detail, search, sort, breadcrumb, playlists, streams, queue) | `Player.png` / `sidebar` regions | **Implemented** — `LibraryWindow` + `library_ui` controller + tests | Structural difference: Figma merges, the app splits | P1 |
| Sidebar collapse | `Player-3/4` variants | **Completely missing** (no library sidebar to collapse) | Depends on P1 | P1 |

### 3.6 Other windows

| Component | Figma reference | Current state | Missing behaviour | Priority |
|---|---|---|---|---|
| Settings — 13 categories, search, groups | 13 `Settings - *` frames; `Settings - global.png` measured 3234×2685 = 1078×895 @3× | **Implemented + verified** — schema tests cover every setting round-trip; SSIM **0.641** (best screen) | — | — |
| Keyboard shortcuts window | frame 2437:14832 | **Implemented** — 46 actions, 44 bound; `gen_shortcut_docs.py --check` passes | — | — |
| Add subtitles to playlist/folder | 4 frames | **Implemented, incomplete** — `subs_search` dialog + OpenSubtitles client exist | Batch "add to folder" flow not verified end-to-end | P2 |
| Onboarding | 11 frames | **Implemented, incomplete** — known defect: Skip/Start may not paint on first run (documented in `UI_AUDIT.md`); keyboard works | Mouse-only users cannot finish first run | **P1** |
| Open media / convert / stream / capture | `Open network stream` | **Implemented** — 8 modes in `open_dialog`, DirectShow enumeration verified | — | — |
| Customize controls + profiles | `Player - customize`, `Profiles` | **Implemented** — import/export verified by tests | — | — |
| Gallery `--gallery` | design-system sheets (`Frame 151/159`, `name=disc/ui`) | **Implemented** — dev-only window | Not applicable to end users | — |

### 3.7 Keyboard and contextual interactions

| Component | Figma reference | Current state | Missing behaviour | Priority |
|---|---|---|---|---|
| 46 actions / 44 default bindings, one router for both windows | shortcut reference | **Implemented + verified** — `KEYS_VERSION = 5`, generated doc is current | — | — |
| `Ctrl+E` sidebar toggle | — | **Implemented + verified** — same state as the new button | — | — |
| Mouse: click-pause, double-click, wheel, middle-click mute, A-B loop | — | **Implemented** — rules in `vfm-core::pointer/hotkeys` with unit tests | — | — |
| Drag & drop (files, folders, playlists, subtitles, URLs) | `VLC Redesign` drop hints | **Implemented** — off-thread scan, pair-subtitles; stress-tested for close-while-dropping | — | — |

---

## 4. Implementation plan and what was built

Tasks were grouped so each is independently verifiable, with ownership kept out of `main.rs`.

| # | task | depends on | ownership | acceptance criteria | state |
|---|---|---|---|---|---|
| T1 | `sidebar` icon | — | `tools/generate_icons.py` (the one place icons come from) | 24×24 stroke glyph, regenerated for both sets, `--check` passes | **done** |
| T2 | `action.toggle-sidebar` string | — | `i18n.rs` (EN + AR) + generated bridge | both languages present; `every_key_has_both_languages` passes | **done** |
| T3 | Top-bar sidebar toggle | T1, T2; existing `toggle-sidebar` callback | `player.slint` only — **no new Rust state** | 36 px button at `w-198`, 36 px pitch preserved, RTL-mirrored via `mx()`, drag area shrunk, click toggles panel (verified 315 px open → closed → open) | **done** |
| T4 | Top-bar `⋯` app menu | T2 (reuses `action.more`); existing context menu | `player.slint` only | 36 px button at `w-234`, opens the existing menu anchored under the button (measured 218 logical px, inset from edge), Esc/click-away closes | **done** |
| T5 | Brand mark → app menu | T4 | `player.slint` | Figma's brand opens the app menu; changing it alters existing behaviour | **deferred** (needs sign-off) |
| T6 | Left rail + library panel in the player | — | new controller + `player.slint` | Out of this pass: it is a screen-level restructure, and `UI_AUDIT.md` already records it as beyond an audit's mandate | **P1 backlog** |
| T7 | Breadcrumb + `↗` in the player bar | T6 | `player.slint` | Needs the library tree inside the player; `↗` semantics unverifiable from pixels | **P3 backlog** |

**Deliberate non-goals:** no restyle of existing components, no new Rust state, no changes to
playback paths, no placeholder controls (each new button performs an existing action).

---

## 5. Verification evidence

All on this host, `target/debug` build, 1600×900 client (1280×720 logical, DPI 1.25).

| check | result |
|---|---|
| `cargo fmt --all -- --check` | clean |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| `cargo test --workspace` | **335 passed** (103 + 213 + 9 + 10) |
| `python tools/generate_icons.py --check` | current (40 control + 40 menu + 2 on-accent) |
| `python tools/generate_strings.py --check` | current |
| top-right icon centres (measured, from right) | 198 · 162 · 90 · 54 · 18 logical → sidebar · PiP · maximize · fullscreen · close; the `⋯` glyph is 3 dots and falls below the brightness detector, so it is verified by click instead |
| click `w-198` → sidebar | panel `x 1176–1589`, **315 logical wide**, right-edge coverage **0.66** (anchored) |
| click `w-198` again | panel gone |
| click `w-234` → menu | panel `x 1316–1588`, **218 logical wide**, right-edge coverage **0.00** (inset by `space-2`) |
| `Esc` after opening the menu | panel gone |
| baseline (no clicks) | no panel of either shape |

Screenshots (before/after, both open states, both closed states, plus 2× crops of the
top-right corner): `docs/audit/evidence/topbar-before.png`,
`topbar-after.png`, `topbar-sidebar-open.png`, `topbar-menu-open.png`,
`topbar-closed-again.png`, `topbar-menu-escaped.png`, and `…-crop2x.png` for each.

One regression was introduced and fixed during this work, recorded here because it is the
kind of thing an audit should own: growing the cluster from five to seven buttons left
`title-width` at `width - 276px`, which made the elided title overlap the buttons by 56 px.
It is now computed from the pitch count.

Fidelity after the change, same fixed policy as before
([FIGMA_FIDELITY.md](FIGMA_FIDELITY.md)): player chrome **0.346** (was 0.351 — the added
buttons are inside the scored chrome strip, hence the small move), settings **0.641**,
unrelated-screen floor **0.320**.

---

## 6. Remaining differences and unresolved ambiguities

| # | item | why it remains |
|---|---|---|
| 1 | Left rail + in-player library panel | screen-level restructure; tracked as P1 |
| 2 | Player bar breadcrumb, `↗` | depend on #1; `↗` meaning not derivable from pixels |
| 3 | Brand mark opens Settings, not the app menu | matches the prior audit's finding; changing it is a behaviour change, deferred |
| 4 | Top-right toggle mapped to the *right* sidebar | Figma's toggle appears tied to its left library panel; the app has no such panel, so the only collapsible panel was wired. **Documented interpretation, not a guess about intent** |
| 5 | Panel-toggle glyph | drawn to match the existing icon set; Figma's exact glyph is not verifiable without decoding/vision |
| 6 | Player chrome SSIM 0.346 vs floor 0.320 | the app's composition differs structurally (separate windows); visual polish is P2 |
| 7 | Onboarding mouse-only completion | pre-existing defect, unchanged by this work |
| 8 | ASS styling depth, Figma-only audio filters (two-pass/spatial) | engine limits, documented in prior audits |

**Uncertainty statement:** every *visual* judgement in this document is indirect. A reviewer
with an image-capable client (or a decoded `.fig`) should confirm items 2, 5 and 6 before
calling parity complete. Nothing here claims complete Figma parity.
