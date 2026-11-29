# Figma comparison

Reference: `design/` — 31 PNG exports plus `design/tokens.md`. Source document:
`design/source.fig`, `meta.json` → **"VLC Redesign (Community)"**, exported 2026-11-20, canvas
46980 × 15745.

## Why the `.fig` was not used as ground truth

It could not be decoded, and the attempt is recorded rather than hidden:

- `source.fig` is a ZIP (`PK\x03\x04`), not raw fig-kiwi — an earlier note in this project said
  otherwise, and that was wrong.
- `canvas.fig` inside it carries the magic `fig-kiwi` followed by two length-prefixed chunks
  (106 B and 1 888 821 B).
- Neither chunk is plain zlib (`78 9c`/`78 01`), nor raw deflate at any 0–7 byte offset. A
  plaintext scan of the large chunk returns 3205 ASCII runs that are all high-entropy noise, so the
  string table — which would have held every layer name — is compressed.
- `pip install fig-kiwi` provides no importable module; `npm install fig-kiwi` was blocked by the
  sandbox's install-script policy.

**Consequence:** geometry could only be compared against the PNG exports, which are lossy
(flattened, no inspectable spacing values, no node hierarchy). Every claim below is therefore
either (a) readable off a PNG, or (b) checked against `tokens.md`, which is the one machine-readable
part of the design. No claim in this file is based on node data.

## What matches

| area | reference | implementation | status |
|---|---|---|---|
| Settings pages | 13: General, Interface, Privacy, Controls, Playback, Video, Audio, Subtitles, Library, Network, Performance, Recording, Extensions | `settings_schema::Category::ALL` — same 13, same order | **VERIFIED OK** |
| Settings page groups | App (4) · Media (5) · System (4) | was a flat list of 13 | **FIXED / VERIFIED** — [`evidence/settings-groups.png`](evidence/settings-groups.png) |
| Accent default | `#D37918` | `settings.rs` default accent `#D37918` | **VERIFIED OK** |
| Seek bar | brown/accent-soft played fill, accent vertical-pill thumb, elapsed left / remaining right | matches | **VERIFIED OK** |
| Bottom bar order | prev · play · next · time · track · time · volume · eq · subtitles · settings · queue | matches | **VERIFIED OK** |
| Volume control | cone/wedge-shaped meter filling left→right | matches | **VERIFIED OK** |
| Sidebar selection | accent text on an accent-soft rounded row | matches | **VERIFIED OK** |
| Back / Forward | whichever arrow has nowhere to go is dimmed | both arrows always looked armed | **FIXED / VERIFIED** — [`evidence/nav-arrows-disabled.png`](evidence/nav-arrows-disabled.png) |
| Empty state | icon + heading + one-line help + two actions | "Nothing here yet" + Open Media / Add folder | **VERIFIED OK** |
| Colour discipline | — | every non-`#000000`/`#FFFFFF` hex in the UI lives in the generated `theme.slint`; the literals that remain are subtitle colours (user data), alpha-black scrims, theme-preview swatches and toggle knobs | **VERIFIED OK** |

## Differences found, left open on purpose

### 1. Brand mark was a traffic cone — FIXED / VERIFIED

`assets/branding/vfm-256.png` and `vfm.ico` in the working tree were a three-band traffic cone with
a smiley face, used as the window icon and the onboarding hero, against the project rule *zero VLC
name or cone in the UI*.

The first read of this was wrong, and the correction is what made it fixable. It looked like a brand
decision the audit had no mandate to make. Comparing against the committed assets showed otherwise:

| asset | committed | working tree |
|---|---|---|
| `vfm-512.png` | VFM wordmark | VFM wordmark — **unchanged** |
| `vfm-256.png` | VFM wordmark | **cone** |
| `vfm.ico` | VFM wordmark | **cone** |

`vfm-512.png` was never a cone in either tree, so the cone was not a design direction — it was an
**uncommitted regression that contradicted the project's own largest asset**. Restoring consistency
is a defect repair, not a taste call, so it was done: `vfm-256.png` and every `.ico` frame are now
derived from `vfm-512.png`.

The `.ico` needed care. PIL's ICO writer emitted a single 16×16 frame (22 bytes) for both attempts,
so the container is now written explicitly: 7 PNG-compressed frames at 16/24/32/48/64/128/256,
verified by parsing the directory and by `Image.open(...).load()`.

Confirmed in the running app — [`evidence/onboarding-fixed.png`](evidence/onboarding-fixed.png)
shows the wordmark in the title bar and the onboarding hero, no cone anywhere. Flagged for that decision.

### 2. Library chrome

The reference has a narrow **7-icon rail** (home, playlists, media, network, queue, history, add)
*separate from* a wider sidebar panel, plus a top bar of `⋯` · panel-toggle · folder breadcrumb ·
centred title · window controls.

Our library merges the rail into one labelled sidebar (Home/Videos/Music/Network/Playlists/Recent/
Pinned/Folders) with a `VFM | Library` header. All the destinations exist; the structure differs.

Not rebuilt: this is a layout redesign of the app's largest screen, and doing it as an audit
side-effect would be a bigger change than the audit is authorised to make.

### 3. Accent palette is 8, reference shows 9

Reference row: orange, red, **olive/yellow**, green, cyan, blue, purple, pink, **grey**.
`settings_ui::ACCENTS`: `#D37918 #C0392B #2E9E5B #2D7FF9 #7C5CE6 #D6336C #0E9AA7 #8D6E63` —
no olive, and brown where the reference has grey.

Adding a colour is trivial; *choosing* one is not. Left as a question.

### 4. Toggle presentation

The reference puts the state word inside the switch (`OFF` / `ON`, ON in accent). Ours uses a plain
switch. Cosmetic; the state is legible either way.

## Token discipline

`design/tokens.md` is the machine-readable half of the design, and it is enforced:

```
python tools/generate_theme.py --check    # theme.slint is current
```

Four preview metrics were added during this audit (`preview.width`, `preview.time-height`,
`preview.min-width`, `preview.gap`) so the seek-preview geometry in `VfmSeekPreview` reads from
tokens instead of hard-coded numbers — see [`SEEK_PREVIEW.md`](SEEK_PREVIEW.md).

66 token rows in `tokens.md`, 87 `out property` declarations in `theme.slint` (the difference is
derived properties such as `accent-soft` and RTL helpers, which are computed, not authored).

## Micro-interactions

| interaction | status | note |
|---|---|---|
| Button hover / pressed / focus / disabled | **VERIFIED OK** | implemented once in `VfmButton` / `VfmIconButton`, used by every real control |
| Seek preview follow, clamp, leave, re-enter | **FIXED / VERIFIED** | 9 captures in [`SEEK_PREVIEW.md`](SEEK_PREVIEW.md) |
| Chrome auto-hide + cursor fade in fullscreen | **VERIFIED OK** | |
| Settings rail hover | **VERIFIED OK** | `cat-touch.has-hover → bg-elevated` |
| "13 missing hover states in player.slint" | **NOT A DEFECT** | a raw `TouchArea` vs `has-hover` count suggested this; reading the sites shows they are invisible click-catchers (video surface, overlay dismiss, subtitle drag hit-box, A-B loop tracks) which correctly have no affordance. Reported so the next audit does not re-chase it |
| Transitions/animations | **NOT TESTED** | no capture path can observe timing; would need frame-by-frame recording |
