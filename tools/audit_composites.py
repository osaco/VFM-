#!/usr/bin/env python3
"""Build the side-by-side evidence sheets for the Figma fidelity audit.

Inputs are exactly what the benchmark scores: the reference export (after its declared
reference_crop and scale) and the capture in docs/audit/shots. Nothing here resamples
except the reference's declared scale, so a sheet shows the same pixels the SSIM sees.

    python tools/audit_composites.py --project .
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

GAP = 12
LABEL = 22
BG = (40, 40, 40)
FG = (230, 230, 230)


def load_reference(project: Path, screen: dict) -> Image.Image:
    scale = int(screen.get("reference_scale", 1))
    frame = tuple(screen["frame"])
    with Image.open(project / screen["reference"]) as im:
        im = im.convert("RGB")
        crop = screen.get("reference_crop")
        if crop:
            x, y, w, h = crop
            im = im.crop((x, y, x + w, y + h))
        if im.size != (frame[0] * scale, frame[1] * scale):
            raise SystemExit(
                f"{screen['id']}: reference is {im.size} after crop, expected "
                f"{frame[0] * scale}x{frame[1] * scale}"
            )
        return im.resize(frame, Image.Resampling.LANCZOS)


def load_shot(project: Path, screen: dict) -> Image.Image:
    path = project / "docs" / "audit" / "shots" / f"{screen['id']}.png"
    with Image.open(path) as im:
        shot = im.convert("RGB")
    if shot.size != tuple(screen["frame"]):
        raise SystemExit(f"{screen['id']}: shot is {shot.size}, expected {tuple(screen['frame'])}")
    return shot


def labelled(im: Image.Image, text: str) -> Image.Image:
    out = Image.new("RGB", (im.width, im.height + LABEL), BG)
    out.paste(im, (0, LABEL))
    ImageDraw.Draw(out).text((6, 5), text, fill=FG)
    return out


def stack(pairs: list[tuple[Image.Image, str]], path: Path) -> None:
    width = max(im.width for im, _ in pairs)
    height = sum(im.height + LABEL for im, _ in pairs) + GAP * (len(pairs) - 1)
    sheet = Image.new("RGB", (width, height), BG)
    y = 0
    for im, text in pairs:
        sheet.paste(labelled(im, text), (0, y))
        y += im.height + LABEL + GAP
    sheet.save(path)
    print("wrote", path.relative_to(path.parents[2]))


def side_by_side(a: Image.Image, b: Image.Image, la: str, lb: str, path: Path) -> None:
    la_im, lb_im = labelled(a, la), labelled(b, lb)
    sheet = Image.new("RGB", (la_im.width + lb_im.width + GAP, max(la_im.height, lb_im.height)), BG)
    sheet.paste(la_im, (0, 0))
    sheet.paste(lb_im, (la_im.width + GAP, 0))
    sheet.save(path)
    print("wrote", path.relative_to(path.parents[2]))


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--project", default=".")
    args = ap.parse_args()
    project = Path(args.project).resolve()
    manifest = json.loads((project / "scripts" / "figma_screens.json").read_text(encoding="utf-8"))
    screens = {s["id"]: s for s in manifest["screens"]}
    out = project / "docs" / "audit" / "compare-r1"
    out.mkdir(parents=True, exist_ok=True)

    ref = load_reference(project, screens["settings-general"])
    app = load_shot(project, screens["settings-general"])
    side_by_side(ref, app, "Figma window (shadow cropped)", "VFM capture (@125%)",
                 out / "settings-sbs.png")
    diff = np.abs(
        np.asarray(ref, dtype=np.int16) - np.asarray(app, dtype=np.int16)
    ).astype(np.uint8)
    Image.fromarray(np.clip(diff * 4, 0, 255).astype(np.uint8)).save(out / "settings-diff.png")
    print("wrote settings-diff.png")

    player_ref = load_reference(project, screens["player"])
    player_app = load_shot(project, screens["player"])
    top = (0, 0, player_ref.width, 40)
    bottom = (0, player_ref.height - 54, player_ref.width, player_ref.height)
    stack(
        [(player_ref.crop(top), "Figma title bar (40px)"),
         (player_app.crop(top), "VFM title bar")],
        out / "player-top-sbs.png",
    )
    stack(
        [(player_ref.crop(bottom), "Figma control strip (54px)"),
         (player_app.crop(bottom), "VFM control strip")],
        out / "player-bottom-sbs.png",
    )
    rail = (0, 0, 60, 330)
    side_by_side(
        player_ref.crop(rail).resize((120, 660), Image.Resampling.NEAREST),
        player_app.crop(rail).resize((120, 660), Image.Resampling.NEAREST),
        "Figma rail top", "VFM rail top", out / "player-rail-sbs.png",
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
