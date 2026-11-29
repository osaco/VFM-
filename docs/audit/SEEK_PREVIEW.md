# P0 — Timeline thumbnail preview

**Status: FIXED and VERIFIED live.**

## What was wrong

Hovering the seek bar showed the thumbnail and the timecode as **two unrelated elements**:

| | old code | coordinate space |
|---|---|---|
| time bubble | `VfmTooltip` inside `VfmSeekBar` | bar-local |
| thumbnail | a `Rectangle` overlay declared in `player.slint` | window-local |

They were positioned by different bindings from different parents, so they drifted apart as soon
as anything about the bar changed (window resize, RTL, chrome auto-hide, sidebar open). The
captured bug is in [`evidence/band_before-hover-50.png`](evidence/band_before-hover-50.png): the
time bubble sits on the bar while the thumbnail floats somewhere else entirely, with no shared
frame.

## Root cause

Not a maths error — an **ownership** error. There was no single element that owned "where the
preview goes", so there was nothing for the two halves to agree on. Any fix that only retuned one
of the two bindings would have re-drifted the moment the other changed.

## The fix

`VfmSeekPreview` (in `crates/app/ui/components.slint`) is **one Rectangle** that contains both the
thumbnail frame and the time label, and positions itself from one x value:

```
x: clamp(0px, hover-x - self.width / 2, track.width - self.width)
```

Because there is exactly one computed position and the time label is a child of the frame, the two
halves cannot separate — that is now a structural property of the UI, not an invariant someone has
to maintain.

Wiring: `player.slint` → `VfmSeekBar { thumbnail, has-thumbnail, preview-show, hover-x }` →
`VfmSeekPreview`. The old window-level overlay and the old `VfmTooltip` on the bar were both
deleted, so there is no second code path left to drift.

`hover-x` is the **raw pointer x in bar coordinates**, passed through unchanged. The bar no longer
converts it to a fraction and back, which is what made the card jump in RTL.

## Two Rust bugs behind the same feature

1. **`bucket_position()` returned the bucket's floor, not its centre**
   (`crates/core/src/seek_thumbs.rs`). The frame shown was from the start of the bucket while the
   timecode read the middle of it, so the picture was always up to half a bucket early. Now returns
   the centre, so frame and timecode describe the same instant.

2. **Late frames popped over the wrong bucket.** The grabber is single-flight; a frame decoded for
   an earlier hover position used to be posted after the pointer had moved on. Added a `hovering`
   guard plus a staleness check in the `invoke_from_event_loop` callback, so a frame is only posted
   if it belongs to where the pointer still is.

3. **Every hover re-decoded the PNG.** Added `decode_cached()`, a `thread_local` HashMap keyed by
   path, so a warm bucket is a memory read instead of a decode. (`slint::Image` is not `Send`, so
   the cache has to live on the UI thread — hence `thread_local`, not a shared `Mutex`.)

## Verified

Method: `tools/seek_preview_probe.py` launches the release build with `testdata/1080p60.mp4`,
drives the real cursor to fractions of the track, and captures the window.

| case | result | evidence |
|---|---|---|
| mid-track, warm cache | one card, frame above timecode, both on the pointer | [`evidence/band_warm-hover-50.png`](evidence/band_warm-hover-50.png) |
| quarter / three-quarter | card follows, no lag, no separation | probe `warm-hover-25`, `warm-hover-75` |
| **left edge** `f=0.03` | card pulled fully inside the track, not clipped | [`evidence/band_warm-hover-03.png`](evidence/band_warm-hover-03.png) |
| **right edge** `f=0.97` | same, clamped at the other end | [`evidence/band_warm-hover-97.png`](evidence/band_warm-hover-97.png) |
| pointer leaves the bar | card disappears | [`evidence/band_leave.png`](evidence/band_leave.png) |
| pointer re-enters | card returns | probe `reenter` |
| cold cache (no thumbs yet) | time-only card, no empty black frame | probe `before-hover-50` vs `after-hover-50` |
| **Arabic / RTL, mid** | card on pointer while the played fill mirrors to the right | [`evidence/band_rtl-hover-50.png`](evidence/band_rtl-hover-50.png) |
| **Arabic / RTL, right edge** | clamps inside the track in the mirrored layout | [`evidence/band_rtl-hover-97.png`](evidence/band_rtl-hover-97.png) |
| **final release build**, cached bucket | one card, frame + timecode agree | [`evidence/seek-preview-final.png`](evidence/seek-preview-final.png) |

The last capture is the headline result: elapsed reads `00:00:17` of `00:00:35` (48.6%), the card
sits at `f=0.5` over the thumb, the frame inside it is the 17-second frame, and the timecode reads
`0:17`. Frame, timecode and pointer are the same instant in one element — which is exactly what was
broken before.

### A probe-timing caveat that looks like a regression but is not

`--settle 8` captures a **time-only** card even though the grab succeeded, and the on-disk cache can
still be empty. That is not the guard discarding frames: `capture()` spins up a *second* libVLC
instance with two 6-second deadlines (wait for the vout, then wait for a newly decoded frame), so a
bucket needs roughly 15–20 s to land. Re-run with `--settle 20` and the PNGs appear, and the next
hover at that bucket shows the full card.

Anyone re-verifying this feature should use `--settle 20`, or hover the same fraction twice.
Reporting the 8-second capture as "thumbnails are broken" would be a measurement artefact.

RTL is the case that proves the design: the bar's *fill* is mirrored, but the card still tracks the
physical pointer. That only works because `hover-x` is raw pixels and the clamp is in bar space.

## Design tokens

Four metrics were added to `design/tokens.md` and regenerated into `theme.slint` so the geometry is
not hard-coded in the component: `preview.width`, `preview.time-height`, `preview.min-width`,
`preview.gap`. `tools/generate_theme.py` knows all four, so a token edit propagates.

## What is *not* claimed

The card's exact width/padding were matched to the existing token scale, not measured off
`source.fig` — see [`FIGMA_COMPARISON.md`](FIGMA_COMPARISON.md) for why the `.fig` could not be
decoded.
