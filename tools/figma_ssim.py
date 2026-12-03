#!/usr/bin/env python3
"""SSIM between the Figma exports and the matching VFM screenshots.

The .fig archive cannot be decoded (see docs/audit/FIGMA_COMPARISON.md), so the only
reference is the flattened PNG export. Those exports are 4K-8K while the app shots are
900-1920 px wide, so both are converted to grayscale and resized to a common size before
the comparison - the score is indicative of layout/colour fidelity, not pixel identity.

Pairing comes from the screen map documented in docs/audit/FIGMA_APP_AUDIT_AR.md and
FULL_FIGMA_VS_APP_COMPARISON_AR.md. Exports with no comparable app screen are listed as
unpaired instead of being compared against something unrelated.

Two calibration pairs are printed with every run: comparing two *different* screens
shows what a "no relationship at all" score looks like on the same metric, so a real
pair can be judged against that floor.

Usage:
    python tools/figma_ssim.py
"""

from __future__ import annotations

from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
CANONICAL = (960, 540)

# (label, figma export, app screenshot)
PAIRS = [
    ("player 1920x1080", "design/Player.png", "docs/compare/phase-3-player-dark-en-1920.png"),
    ("player 1600x900", "design/Player.png", "docs/compare/phase-11-player-dark-en.png"),
    ("settings global", "design/Settings - global.png", "docs/compare/phase-11-settings-dark-en.png"),
    ("settings audio", "design/Settings - audio.png", "docs/compare/phase-11-settings-dark-en.png"),
]

# No app screen matches these exports' content or aspect ratio.
UNPAIRED = [
    ("Subtitles.png", "1600x3784 portrait; the sidebar shots are 16:9"),
    ("right-click menu.png", "584x1366 portrait; a menu is a fragment, not a screen"),
    ("Property 1=expanded*.png", "1440xN sidebar states; no state-by-state app capture"),
    ("Player-1..4.png", "player variants; only the composite Player.png is mapped"),
    ("Frame 151/159, name=disc/ui", "24-124 px component snippets, not screens"),
]

CALIBRATION = [
    ("different app screens", "docs/compare/phase-11-player-dark-en.png", "docs/compare/phase-11-library-dark-en.png"),
    ("different figma exports", "design/Player.png", "design/Settings - global.png"),
]


def load_gray(path: Path) -> np.ndarray:
    with Image.open(path) as im:
        im = im.convert("L")
        im = im.resize(CANONICAL, Image.Resampling.LANCZOS)
    return np.asarray(im, dtype=np.float64)


def box_mean(a: np.ndarray, r: int) -> np.ndarray:
    """Mean over a (2r+1)^2 window, via an integral image."""
    ii = np.pad(a.cumsum(0).cumsum(1), ((1, 0), (1, 0)))
    h, w = a.shape
    y0 = np.clip(np.arange(h) - r, 0, h)
    y1 = np.clip(np.arange(h) + r + 1, 0, h)
    x0 = np.clip(np.arange(w) - r, 0, w)
    x1 = np.clip(np.arange(w) + r + 1, 0, w)
    total = ii[np.ix_(y1, x1)] - ii[np.ix_(y0, x1)] - ii[np.ix_(y1, x0)] + ii[np.ix_(y0, x0)]
    area = (y1 - y0)[:, None] * (x1 - x0)[None, :]
    return total / area


def ssim(a: np.ndarray, b: np.ndarray, r: int = 5) -> float:
    """Mean SSIM with a uniform window (the classic Wang et al. formula)."""
    c1 = (0.01 * 255.0) ** 2
    c2 = (0.03 * 255.0) ** 2
    mu_a, mu_b = box_mean(a, r), box_mean(b, r)
    var_a = box_mean(a * a, r) - mu_a * mu_a
    var_b = box_mean(b * b, r) - mu_b * mu_b
    cov = box_mean(a * b, r) - mu_a * mu_b
    num = (2 * mu_a * mu_b + c1) * (2 * cov + c2)
    den = (mu_a * mu_a + mu_b * mu_b + c1) * (var_a + var_b + c2)
    return float((num / den).mean())


def main() -> int:
    print(f"canonical size {CANONICAL[0]}x{CANONICAL[1]}, grayscale, uniform 11x11 window\n")
    print(f"{'pair':28} {'SSIM':>6}  figma -> app")
    results = []
    for label, fig, app in PAIRS:
        fp, ap = ROOT / fig, ROOT / app
        if not fp.exists() or not ap.exists():
            print(f"{label:28} {'skip':>6}  missing {fig if not fp.exists() else app}")
            continue
        score = ssim(load_gray(fp), load_gray(ap))
        results.append((label, score))
        print(f"{label:28} {score:6.3f}  {Path(fig).name} -> {Path(app).name}")

    print("\ncalibration (what 'unrelated' scores on this metric):")
    for label, a, b in CALIBRATION:
        if (ROOT / a).exists() and (ROOT / b).exists():
            print(f"{label:28} {ssim(load_gray(ROOT / a), load_gray(ROOT / b)):6.3f}")

    print("\nunpaired Figma exports:")
    for name, why in UNPAIRED:
        print(f"  {name:28} {why}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
