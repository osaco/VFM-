#!/usr/bin/env python3
"""Measure UI geometry from PNG exports without looking at them.

The Figma archive cannot be decoded and some models cannot view images, so layout facts are
extracted numerically: horizontal band boundaries, vertical region boundaries, and runs of
"ink" (non-background pixels) that correspond to icons or buttons.

Every measurement is reported in *logical* pixels (the export's scale is removed) and as a
fraction of the frame, so a 4x Figma export and a 1.6k screenshot are directly comparable.

Usage:
    python tools/figma_geometry.py design/Player.png
    python tools/figma_geometry.py design/Player.png docs/compare/phase-11-player-dark-en.png --compare
"""

from __future__ import annotations

import argparse
from pathlib import Path

import numpy as np
from PIL import Image

# Logical frame sizes this project's exports are multiples of.
KNOWN_FRAMES = [(1920, 1080), (1536, 864), (1078, 895), (1600, 900)]


def load(path: Path) -> tuple[np.ndarray, tuple[int, int], int]:
    """Return (rgb float array, logical size, integer scale factor)."""
    with Image.open(path) as im:
        im = im.convert("RGB")
        w, h = im.size
        rgb = np.asarray(im, dtype=np.float64)
    for fw, fh in KNOWN_FRAMES:
        if w == fw and h == fh:
            return rgb, (w, h), 1
        if w % fw == 0 and h % fh == 0 and w // fw == h // fh:
            k = w // fw
            return rgb, (fw, fh), k
    # Unknown export: treat as its own logical frame.
    return rgb, (w, h), 1


def to_logical(rgb: np.ndarray, size: tuple[int, int], scale: int) -> np.ndarray:
    if scale == 1:
        return rgb
    fw, fh = size
    return np.asarray(
        Image.fromarray(rgb.astype(np.uint8)).resize((fw, fh), Image.Resampling.LANCZOS),
        dtype=np.float64,
    )


def modal_colour(rgb: np.ndarray, region: slice) -> np.ndarray:
    """Most common colour in a region, quantised to 8 levels per channel."""
    q = (rgb[region] // 32).astype(np.int32)
    flat = q.reshape(-1, 3)
    keys = flat[:, 0] * 64 + flat[:, 1] * 8 + flat[:, 2]
    values, counts = np.unique(keys, return_counts=True)
    key = values[counts.argmax()]
    return np.array([key // 64, (key // 8) % 8, key % 8], dtype=np.float64) * 32 + 16


def band_edges(rgb: np.ndarray, kind: str, min_delta: float = 8.0) -> list[int]:
    """Positions where the mean colour changes sharply, along rows or columns."""
    data = rgb.mean(axis=(1, 2)) if kind == "rows" else rgb.mean(axis=(0, 2))
    delta = np.abs(np.diff(data))
    return [i + 1 for i in np.where(delta > min_delta)[0]]


def region_colour(rgb: np.ndarray, y0: int, y1: int, x0: int, x1: int) -> np.ndarray:
    """Most common colour in a rectangular region, quantised."""
    q = (rgb[y0:y1, x0:x1] // 32).astype(np.int32)
    flat = q.reshape(-1, 3)
    keys = flat[:, 0] * 64 + flat[:, 1] * 8 + flat[:, 2]
    values, counts = np.unique(keys, return_counts=True)
    key = values[counts.argmax()]
    return np.array([key // 64, (key // 8) % 8, key % 8], dtype=np.float64) * 32 + 16


def ink_runs(
    rgb: np.ndarray, y0: int, y1: int, x0: int, x1: int, threshold: int = 6
) -> tuple[np.ndarray, np.ndarray]:
    """Background colour of the band and a per-column mask of 'has ink'."""
    sub = rgb[y0:y1, x0:x1]
    bg = region_colour(rgb, y0, y1, x0, x1)
    diff = np.abs(sub - bg).max(axis=2) > 24
    counts = diff.sum(axis=0)
    return bg, counts >= threshold


def runs_from_mask(mask: np.ndarray) -> list[tuple[int, int]]:
    out, start = [], None
    for i, on in enumerate(mask):
        if on and start is None:
            start = i
        elif not on and start is not None:
            out.append((start, i - 1))
            start = None
    if start is not None:
        out.append((start, len(mask) - 1))
    return out


def describe(path: Path) -> dict:
    rgb, size, scale = load(path)
    logical = to_logical(rgb, size, scale)
    h, w = logical.shape[:2]
    bg = modal_colour(logical, np.s_[:, : w // 3])

    rows = band_edges(logical, "rows", min_delta=6.0)
    cols = band_edges(logical, "cols", min_delta=6.0)

    # Top bar: the first strong horizontal boundary from the top.
    top_bar = next((r for r in rows if 8 <= r <= h // 4), None)
    # Bottom bar: height of the last strong horizontal band from the bottom.
    bottom_bar = next((h - r for r in reversed(rows) if h // 2 <= r <= h - 8), None)

    right_cols = [c for c in cols if c > w * 0.55]

    icon_runs: list[tuple[int, int, int]] = []
    left_runs: list[tuple[int, int, int]] = []
    if top_bar:
        x0 = int(w * 0.55)
        _, mask = ink_runs(logical, 0, top_bar, x0, w)
        for a, b in runs_from_mask(mask):
            if b - a >= 3:
                icon_runs.append((x0 + a, x0 + b, b - a + 1))
        x1 = int(w * 0.45)
        _, mask = ink_runs(logical, 0, top_bar, 0, x1)
        for a, b in runs_from_mask(mask):
            if b - a >= 3:
                left_runs.append((a, b, b - a + 1))

    return {
        "path": str(path),
        "logical": (w, h),
        "scale": scale,
        "bg": tuple(int(v) for v in bg),
        "top_bar": top_bar,
        "bottom_bar": bottom_bar,
        "row_edges": rows[:12],
        "col_edges_right": right_cols[:12],
        "top_right_icons": icon_runs,
        "top_left_icons": left_runs,
    }


def report(info: dict) -> None:
    w, h = info["logical"]
    print(f"\n{info['path']}")
    print(f"  logical frame {w}x{h} (export scale {info['scale']}x), background {info['bg']}")
    print(f"  top bar height    : {info['top_bar']} px")
    print(f"  bottom bar height : {info['bottom_bar']} px")
    print(f"  horizontal edges  : {info['row_edges']}")
    print(f"  vertical edges >55% width: {info['col_edges_right']}")
    print(f"  top-left ink runs : {len(info['top_left_icons'])} -> {info['top_left_icons']}")
    print(f"  top-right ink runs: {len(info['top_right_icons'])}")
    for a, b, width in info["top_right_icons"]:
        print(f"      x={a:4}-{b:4}  (w={width:3}, right margin {w - b - 1:3})  centre x={((a + b) // 2)}")


def profile(rgb: np.ndarray, rows: list[int], step: int = 40) -> None:
    """Print a coarse colour profile across x at selected y rows.

    This is the vision-free way to see panel boundaries: a sidebar or rail shows up as a
    run of columns whose colour differs from the video stage.
    """
    h, w = rgb.shape[:2]
    for y in rows:
        if not (0 <= y < h):
            continue
        samples = []
        for x in range(step // 2, w, step):
            r, g, b = (int(v) for v in rgb[y, x])
            samples.append(f"{x}:{r:02x}{g:02x}{b:02x}")
        print(f"  y={y:4}  " + "  ".join(samples))


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("images", nargs="+")
    ap.add_argument("--compare", action="store_true")
    ap.add_argument("--profile", action="store_true", help="colour profile across x")
    args = ap.parse_args()
    infos = []
    for name in args.images:
        info = describe(Path(name))
        infos.append(info)
        report(info)
        if args.profile:
            rgb, size, scale = load(Path(name))
            logical = to_logical(rgb, size, scale)
            h = logical.shape[0]
            print("  --- colour profile (x:rrggbb) ---")
            profile(logical, [h // 8, h // 2, h - h // 8])
    if args.compare and len(infos) == 2:
        a, b = infos
        print("\n=== normalised comparison (fraction of frame) ===")
        for label, key in (("top bar", "top_bar"), ("bottom bar", "bottom_bar")):
            va, vb = a[key], b[key]
            if va and vb:
                print(
                    f"  {label:11}: A {va / a['logical'][1]:.4f}  B {vb / b['logical'][1]:.4f}"
                    f"  delta {(vb - va) / a['logical'][1]:+.4f}"
                )
        print(
            f"  top-right icons: A {len(a['top_right_icons'])}  B {len(b['top_right_icons'])}"
        )
        ma = [a["logical"][0] - (x[0] + x[1]) / 2 for x in a["top_right_icons"]]
        mb = [b["logical"][0] - (x[0] + x[1]) / 2 for x in b["top_right_icons"]]
        print(f"  A icon centres from right edge (px): {[round(v) for v in ma]}")
        print(f"  B icon centres from right edge (px): {[round(v) for v in mb]}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
