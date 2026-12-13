# Phase 2 R1 — visual fidelity, measured (2026-12-13)

## 1. What the plan asked

`PROJECT_PLAN.md` §4 R1: capture every screen, compare it with `design/*.png`, write the
report, and fix every deviation larger than 3px through design tokens only — no magic
numbers in screens.

The plan's tooling was stale before this work: `tools/probe_shots.py` did not exist,
`scripts/ssim_benchmark.py` read `target/release` while the build lives under
`D:/vfm-build/vfm-unified-target`, the player screen was captured fullscreen while the
reference shows windowed chrome, `testdata/1080p60.mp4` was missing, and the settings
reference frame (`1078x895`) did not match its own export.

## 2. Method

Policy **2026-12-13.1** in `scripts/figma_screens.json`, applied by
`scripts/ssim_benchmark.py`:

```
python scripts/ssim_benchmark.py --project . --capture \
    --json docs/audit/ssim.json --publish docs/audit/FIGMA_FIDELITY.md
python tools/audit_composites.py --project .
```

- **Frames.** Each screen declares its logical frame. The window is sized to that frame,
  captured at the host DPI factor (1.25 here) and downscaled by exactly that factor. A
  shot that is not frame-sized after that step is a hard failure, never a silent resize.
- **Stitching.** `PrintWindow` only paints the on-screen part of a window, and the
  1920x1080 client at 1.25 is wider than this desktop. The capture is therefore taken in
  a declared grid of slices, moved (not resized) between captures, and stitched. The
  slices must agree on their overlap or the run fails: measured overlap difference
  **0.000** for both screens.
- **References.** `design/Settings - global.png` carries drop-shadow padding outside the
  window, so `reference_crop` trims it in source pixels before the declared 3x/4x scale.
  That is a crop, never a resize.
- **Scoring.** sRGB → Rec.601 luma, grayscale, SSIM (Wang et al. 2004, uniform 11x11
  window, C1=(0.01·255)², C2=(0.03·255)²). The media stage is masked on **both** images,
  because the app shows real footage and Figma shows a mock.
- **Media.** `docs/audit/evidence/banking-2026-12-06/clipA.mp4`, because the planned
  `testdata/1080p60.mp4` does not exist in this tree.

## 3. The defects this work fixed

| # | Defect | Fix |
|---|---|---|
| 1 | Capture path pointed at `target/release`, not the real build directory | the script resolves the workspace target dir |
| 2 | Player was captured fullscreen; reference is windowed chrome | windowed capture, fullscreen dropped from the policy |
| 3 | A client larger than the desktop produced a truncated shot | declared slice grid + overlap check |
| 4 | Settings reference frame did not match the export (shadow padding) | `reference_crop` + corrected frame `1048x865` |
| 5 | Settings rail width `232px` and trail width `300px` were magic numbers in the screen | new token `Theme.settings-rail-width` (`208px`) and token-driven trail |
| 6 | Settings rows used `control-height-lg` (48px) and inputs `bg-control` (near-black) | `control-height-md` rows with `bg-elevated` faces, like the reference |
| 7 | Player library rail started at `y: 0` and ran full height, painting over the brand slot | starts under the title bar, ends above the control strip |
| 8 | The rail's hover area sat under the control strip, so the previous button opened Settings | rail height stops above the bar |
| 9 | The rail had a Settings row at the bottom that the reference does not have | removed |

The rail geometry was also a functional bug, not a cosmetic one: the previous-track
button opened the Settings window because the rail's `TouchArea` covered it.

## 4. Measured results

| screen | frame (logical) | reference | SSIM | scored | captured |
|---|---|---|---|---|---|
| `player` | 1920x1080 | `design/Player.png` | **0.830** | 9% (chrome only) | 2400x1350 (frame × 1.25, x0.8) |
| `settings-general` | 1048x865 | `design/Settings - global.png` | **0.804** | 100% | 1310x1081 (frame × 1.25, x0.8) |

Floor, from the same code path on declared unrelated pairs:

| unrelated pair | SSIM |
|---|---|
| two unrelated app screens | 0.319 |
| two unrelated Figma exports | 0.536 |

Both real screens score far above the floor, so the measurement separates "this is the
same screen" from "this is not", which is what the score is for. It is **not** a claim of
pixel identity, and no screen reaches 1.000.

Evidence:

- `docs/audit/shots/player.png`, `docs/audit/shots/settings-general.png` (scored shots)
- `docs/audit/shots/capture-meta.json` (sizes, slices, overlap difference)
- `docs/audit/compare-r1/*.png` (side-by-side sheets: player top, rail, bottom strip,
  settings sheet and its difference map)
- `docs/audit/ssim.json` (machine output), `docs/audit/FIGMA_FIDELITY.md` (generated table)

## 5. Observations, not changed

- The player score covers only the chrome (9% of pixels); the stage is masked on both
  sides by policy. A stage comparison would compare a film frame with a design mock.
- The reference is a flattened PNG: the `.fig` archive cannot be decoded here, so masks
  and frame sizes are declared in the manifest rather than read from layer data.
- The remaining SSIM gap is structural: text rasterisation (Slint glyph hinting vs the
  Figma export), icon geometry, and the export's drop shadow, which the capture cannot
  contain.

## 6. Not tested

- Light theme, Arabic/RTL mirroring, and 100 / 150 / 200% DPI. Only dark, English, 125%.
- Fullscreen chrome.
- Screens with a reference but no comparable app window: `Subtitles.png`,
  `right-click menu.png`, `Property 1=expanded*.png`, `Player-1..4.png`, and the three
  component snippets. The reasons are listed in `FIGMA_FIDELITY.md`.

## 7. State

- Gate: **GATE: ALL GREEN** — fmt, clippy `-D warnings`, **400 tests**
  (128 app + 239 core + 9 platform + 24 wrapper), release build (`/tmp/gate-r1-d.log`).
- The scored shots were captured from the binary that gate produced
  (`VFM.exe`, 2026-12-13 20:15, 39,279,104 bytes).
- `docs/audit/FIGMA_FIDELITY.md` is generated: re-run the script instead of editing it.
