# UI / UX audit

Scope: every screen in `crates/app/ui/*.slint` (14 files), checked against `design/*.png` and
`design/tokens.md`, plus live captures of the release build.

Markers used throughout:

| marker | meaning |
|---|---|
| **FIXED / VERIFIED** | root cause found, changed, and confirmed by capture or test |
| **FIXED / TEST-ONLY** | changed and covered by a unit test, not visually confirmed |
| **VERIFIED OK** | inspected and already correct — no change needed |
| **NOT TESTED** | could not be exercised in this pass, with the reason |
| **FOUND — NOT FIXED** | a real defect, left open deliberately (see rationale) |

---

## 1. Player

| item | status | note |
|---|---|---|
| Bottom bar layout: prev · play · next · elapsed · track · remaining · volume · 4 trailing icons | **VERIFIED OK** | matches `design/Player.png` ordering and spacing |
| Played fill in accent-soft, thumb as an accent vertical pill | **VERIFIED OK** | see [`evidence/band_warm-hover-50.png`](evidence/band_warm-hover-50.png) |
| Elapsed left / remaining right of the track | **VERIFIED OK** | reference shows `00:02:10` … `00:25:40`; ours matches |
| Volume rendered as a wedge that fills left-to-right | **VERIFIED OK** | the reference uses a cone-shaped meter; ours reproduces the shape |
| **Seek hover preview** | **FIXED / VERIFIED** | the P0 — full write-up in [`SEEK_PREVIEW.md`](SEEK_PREVIEW.md) |
| Chrome auto-hide + cursor fade in fullscreen | **VERIFIED OK** | `surface := TouchArea` comment documents the intent; behaviour present |
| Subtitle drag region, A-B loop handles, waveform scrub | **NOT TESTED** | needs a real subtitle file and a waveform-bearing clip; no automated driver exists |

## 2. Library

| item | status | note |
|---|---|---|
| Rendering intact after the shortcut restructure | **FIXED / VERIFIED** | [`evidence/lib-library.png`](evidence/lib-library.png) |
| Back / Forward were fake (they moved the sidebar index) | **FIXED / VERIFIED** | real `NavHistory`; see [`KEYBOARD_SHORTCUTS.md`](KEYBOARD_SHORTCUTS.md) |
| Back / Forward never showed a disabled state | **FIXED / VERIFIED** | the reference dims whichever arrow has nowhere to go. Added `can-go-back` / `can-go-forward`, set inside the same lock that mutates the history so the arrows cannot disagree with the controller. `VfmIconButton.disabled` already gave 0.45 opacity, so no new styling was invented. Capture: [`evidence/lib-library.png`](evidence/lib-library.png) — both arrows dimmed at Home |
| Empty state ("Nothing here yet" + Open Media / Add folder) | **VERIFIED OK** | present, correctly centred, actions visible |
| Icon rail on the far left (7 icons) separate from the sidebar | **FOUND — NOT FIXED** | ours merges the rail into one labelled sidebar. This is a structural difference from the reference, not a bug; changing it re-plans the whole screen and should be a design decision, not an audit side-effect |
| Top bar (`⋯` · panel toggle · folder breadcrumb · centred title) | **FOUND — NOT FIXED** | same reason as above |
| Sidebar rows: Home/Videos/Music/Network/Playlists/Recent/Pinned/Folders | **VERIFIED OK** | all reachable, selection highlight in accent |

## 3. Onboarding — three defects, two fixed

This is where the audit found the most real breakage, all of it pre-existing.

| item | status |
|---|---|
| Shortcut paragraph clipped mid-word by the card's `clip: true` | **FIXED / VERIFIED** |
| Third theme card ("Light") outside the window | **FIXED / VERIFIED** |
| **Skip / Start row never painted at all** | **FIXED / VERIFIED** |
| Brand mark was a VLC-style cone in `vfm-256.png` + `vfm.ico` | **FIXED / VERIFIED** — restored to the committed VFM wordmark; see [`FIGMA_COMPARISON.md`](FIGMA_COMPARISON.md) |

### The clipping, and why the obvious fix was wrong

The shortcuts paragraph is a `Flickable` whose `content-height` came from the inner layout's
`preferred-height`. A `Flickable` hands its child the child's *preferred width* — so the `Text`
with `wrap: word-wrap` never wrapped, ran past the card, and the card's `clip: true` cut it off.
Pinning `content-width` to the card makes wrapping happen at the real width.

The theme cards had the mirror-image problem: `horizontal-stretch: 1` only distributes **surplus**.
With no floor, each card kept its content width and the third landed outside the window. `min-width:
0px` lets the layout actually share.

Both confirmed in [`evidence/onboarding-fixed.png`](evidence/onboarding-fixed.png): all three cards visible, each previewing
its own theme, and the paragraph wraps inside the card.

### Skip / Start — closed

The earlier marker test was right: the row was laid out outside the window. The window is created
and immediately `hide()`-den at startup, so Slint sized it from `preferred-height` before it had a
monitor to read a scale factor from — 660 **physical** px for content laid out in **logical** px.
At 125% that is a window ~20% shorter than its own content, and the last row fell off the bottom.

What actually fixes it is making the body shrinkable instead of trying to guess the window size:
the choices now live in a `Flickable` with `min-height: 0px` (a `Flickable` reports its content's
min-height by default, so it never shrank and the outer layout overflowed), with `vertical-stretch: 1`,
while the Skip/Start row keeps its own height outside the scroll area. The row is therefore painted
whatever the DPI does, and the choices scroll if they do not fit.

The keyboard path was rebuilt at the same time. The window now carries a root `FocusScope` with
`forward-focus` — Escape fires Skip, Enter fires Start — and each theme card and accent swatch got
its own `FocusScope` so Tab reaches them. That scope is the fallback: a focused button accepts Enter
itself, so Start is not fired twice.

Verified live on this 125% display with `tools/ui_probe.py`, which starts the app on a throw-away
profile so first-run really appears:

| check | command | result |
|---|---|---|
| row painted | `--title VFM --out shot.png -- --onboarding` | [`evidence/onboarding-skip-start-125.png`](evidence/onboarding-skip-start-125.png) — both buttons visible |
| mouse | `--click-in-window 697,800 --expect-gone` | PASS — window hidden |
| Enter | `--send return --expect-gone` | PASS |
| Escape | `--send escape --expect-gone` | PASS |
| Arabic / RTL | `--language ar --out shot.png` | [`evidence/onboarding-arabic-125.png`](evidence/onboarding-arabic-125.png) — row mirrored to the left, still inside the window |

## 4. Settings & shortcut dialog

| item | status |
|---|---|
| Shortcut dialog: grouped by category with accent headings | **FIXED / VERIFIED** — [`evidence/hotkeys-dialog.png`](evidence/hotkeys-dialog.png) |
| Unbound actions show `—` rather than blank | **FIXED / VERIFIED** |
| Clicking a row arms capture ("Press a key combination") | **FIXED / VERIFIED** |
| Search box exists, is clickable, takes focus (caret visible) | **FIXED / VERIFIED** |
| Search **filters the list** | **FIXED / TEST-ONLY** — logic covered by `rows_filtered` tests; this harness cannot deliver characters into a focused `TextInput`, so the filtered render was not observed. Recorded rather than claimed. |
| Colour tokenisation | **VERIFIED OK** — every non-`#000000`/`#FFFFFF` hex in the UI lives in the generated `theme.slint`. The remaining literals are legitimate: subtitle colours (user data, not theme), alpha-black scrims, theme-preview swatches, toggle knobs |

## 5. Hover coverage — a non-finding, checked properly

A raw count suggested gaps (`player.slint`: 20 `TouchArea`s, 7 `has-hover`). Reading the sites
shows the count is misleading: the un-hovered ones are invisible click-catchers — the video surface,
overlay dismiss areas, subtitle drag hit-boxes, A-B loop tracks — which correctly have no hover
affordance. Reporting that as "13 missing hover states" would have been wrong. Genuine controls all
route through `VfmButton` / `VfmIconButton`, which implement default / hover / pressed / focus /
disabled.

## 6. RTL

| item | status |
|---|---|
| Seek preview in Arabic | **FIXED / VERIFIED** — [`evidence/band_rtl-hover-50.png`](evidence/band_rtl-hover-50.png), [`evidence/band_rtl-hover-97.png`](evidence/band_rtl-hover-97.png) |
| Bar fill mirrors, preview tracks the physical pointer | **VERIFIED OK** — falls out of passing raw `hover-x` |
| Chevron icons flip with `Theme.rtl` | **VERIFIED OK** |
| Library in Arabic | **NOT TESTED** — `--language` is not a CLI flag and the persisted `settings.toml` needs a full valid document; only the seek preview and onboarding were re-run in Arabic |

## 7. Performance

| item | status |
|---|---|
| Hover does not re-decode PNGs | **FIXED / VERIFIED** — `decode_cached()` thread-local; warm-cache captures are indistinguishable from cold in latency |
| Grabber is single-flight with a cancel/staleness check | **FIXED / VERIFIED** — no late frame pops over the wrong bucket (the `hovering` guard) |
| 12 redundant `LibraryStore::open()` calls → one shared `Rc<LibraryStore>` | **FIXED / TEST-ONLY** — `rusqlite::Connection` is not `Send`, so `Rc` not `Arc`; every use is a UI-thread Slint callback |
