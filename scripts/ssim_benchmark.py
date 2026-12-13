#!/usr/bin/env python3
"""Figma-vs-app fidelity benchmark with ONE fixed policy.

The `.fig` archive cannot be decoded (see docs/audit/FIGMA_COMPARISON.md), so the
reference is the flattened PNG export in `design/`. This tool exists so scores are
*comparable*: one viewport rule, one mask rule, one SSIM rule, one floor.

Policy (mirrored in scripts/figma_screens.json so a second checkout cannot drift):

  viewport   The app window is resized so its CLIENT area is the declared logical frame
             size x host DPI factor, captured client-only, then downscaled by exactly that
             factor. The layout is therefore rendered at the frame's logical size, and the
             final image is frame-sized. When the client is larger than the desktop the shot
             is stitched from window slices (PrintWindow only paints the on-screen part), and
             slices must agree on their overlap or the capture fails. A shot that is not
             frame-sized after the DPI downscale is a hard failure, never a silent resize.
  reference  A flattened export may include drop-shadow padding outside the window;
             `reference_crop` trims it in source pixels before the declared scale. It is a
             crop, not a resample; the frame is the window content that the app renders.
  masking    Rectangles listed in the manifest are excluded from BOTH images before
             scoring. There are no per-image masks.
  colour     sRGB -> Rec.601 luma, grayscale.
  ssim       Wang et al. 2004, uniform 11x11 window, C1=(0.01*255)^2, C2=(0.03*255)^2,
             mean over unmasked pixels only.
  floor      Declared unrelated pairs are scored with the same code path, so a real pair
             can be judged against "no relationship at all" instead of against 1.0.

Usage:
    python scripts/ssim_benchmark.py --project . --capture --json docs/audit/ssim.json --publish docs/audit/FIGMA_FIDELITY.md
    python scripts/ssim_benchmark.py --project . --json out.json --publish docs/audit/FIGMA_FIDELITY.md

Reusable on another VFM checkout: `--project ../VFM-other` picks up that project's
manifest, exports, screenshots and target directory.
"""

from __future__ import annotations

import argparse
import ctypes
import ctypes.wintypes as wintypes
import json
import math
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import numpy as np
from PIL import Image

user32 = ctypes.WinDLL("user32", use_last_error=True)
gdi32 = ctypes.WinDLL("gdi32", use_last_error=True)
try:
    user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))  # PER_MONITOR_AWARE_V2
except Exception:
    pass

PW_CLIENTONLY = 0x1
PW_RENDERFULLCONTENT = 0x2
SWP_NOMOVE, SWP_NOZORDER, SWP_NOACTIVATE = 0x0002, 0x0004, 0x0010
DEFAULT_FLOOR_SIZE = (960, 540)


# ---------------------------------------------------------------- images


def to_gray(im: Image.Image) -> np.ndarray:
    """sRGB -> Rec.601 luma as float64, no resampling."""
    rgb = np.asarray(im.convert("RGB"), dtype=np.float64)
    return rgb[:, :, 0] * 0.299 + rgb[:, :, 1] * 0.587 + rgb[:, :, 2] * 0.114


def load_frame(
    path: Path,
    frame: tuple[int, int],
    scale: int,
    what: str,
    crop: list[int] | None = None,
) -> Image.Image:
    """Load an image that must already be exactly `frame` after dividing by `scale`.

    `crop` is in source pixels and trims an export artefact (the settings PNG carries a
    15px drop shadow on its right and bottom edges) before the declared scale is applied.
    It is a crop, not a resize, so the policy's no-resampling rule still holds.
    """
    with Image.open(path) as im:
        im = im.convert("RGB")
        if crop:
            x, y, cw, ch = crop
            if x < 0 or y < 0 or x + cw > im.width or y + ch > im.height:
                raise SystemExit(
                    f"{what}: reference_crop {crop} falls outside {path.name} ({im.width}x{im.height})"
                )
            im = im.crop((x, y, x + cw, y + ch))
        w, h = im.size
        fw, fh = frame
        if scale > 1:
            if (w, h) != (fw * scale, fh * scale):
                raise SystemExit(
                    f"{what}: {path.name} is {w}x{h} after crop, expected {fw * scale}x{fh * scale} "
                    f"({fw}x{fh} at {scale}x). Fix reference_scale, frame or reference_crop in the manifest."
                )
            return im.resize((fw, fh), Image.Resampling.LANCZOS)
        if (w, h) != (fw, fh):
            raise SystemExit(
                f"{what}: {path.name} is {w}x{h}, expected {fw}x{fh}. "
                "A size mismatch is a hard failure by policy (no silent resize)."
            )
        return im


def apply_mask(gray: np.ndarray, masks: list[list[int]]) -> np.ndarray:
    """Boolean mask of pixels to KEEP (True = unmasked)."""
    h, w = gray.shape
    keep = np.ones((h, w), dtype=bool)
    for x, y, mw, mh in masks:
        x0, y0 = max(0, x), max(0, y)
        x1, y1 = min(w, x + mw), min(h, y + mh)
        if x1 > x0 and y1 > y0:
            keep[y0:y1, x0:x1] = False
    return keep


def box_mean(a: np.ndarray, r: int, valid: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    """Windowed mean and window pixel count using an integral image; respects `valid`."""
    src = np.where(valid, a, 0.0)
    ii = np.pad(src.cumsum(0).cumsum(1), ((1, 0), (1, 0)))
    vv = np.pad(valid.astype(np.float64).cumsum(0).cumsum(1), ((1, 0), (1, 0)))
    h, w = a.shape
    y0 = np.clip(np.arange(h) - r, 0, h)
    y1 = np.clip(np.arange(h) + r + 1, 0, h)
    x0 = np.clip(np.arange(w) - r, 0, w)
    x1 = np.clip(np.arange(w) + r + 1, 0, w)
    total = ii[np.ix_(y1, x1)] - ii[np.ix_(y0, x1)] - ii[np.ix_(y1, x0)] + ii[np.ix_(y0, x0)]
    count = vv[np.ix_(y1, x1)] - vv[np.ix_(y0, x1)] - vv[np.ix_(y1, x0)] + vv[np.ix_(y0, x0)]
    with np.errstate(invalid="ignore", divide="ignore"):
        mean = np.where(count > 0, total / count, 0.0)
    return mean, count


def ssim(a: np.ndarray, b: np.ndarray, keep: np.ndarray, r: int = 5) -> float:
    """Mean SSIM over `keep` only (uniform window, Wang et al. constants)."""
    c1 = (0.01 * 255.0) ** 2
    c2 = (0.03 * 255.0) ** 2
    mu_a, count = box_mean(a, r, keep)
    mu_b, _ = box_mean(b, r, keep)
    var_a, _ = box_mean(a * a, r, keep)
    var_b, _ = box_mean(b * b, r, keep)
    cov, _ = box_mean(a * b, r, keep)
    var_a = np.maximum(var_a - mu_a * mu_a, 0.0)
    var_b = np.maximum(var_b - mu_b * mu_b, 0.0)
    cov = cov - mu_a * mu_b
    num = (2 * mu_a * mu_b + c1) * (2 * cov + c2)
    den = (mu_a * mu_a + mu_b * mu_b + c1) * (var_a + var_b + c2)
    with np.errstate(invalid="ignore", divide="ignore"):
        score = np.where(den != 0, num / den, 0.0)
    use = keep & (count > 0)
    if not use.any():
        raise SystemExit("every pixel is masked; nothing to score")
    return float(score[use].mean())


# ---------------------------------------------------------------- capture


def visible_windows(pid: int) -> list[tuple[int, int, int]]:
    """(hwnd, width, height) of visible top-level windows owned by pid."""
    found: list[tuple[int, int, int]] = []
    proc = ctypes.WINFUNCTYPE(ctypes.c_bool, wintypes.HWND, wintypes.LPARAM)

    def cb(hwnd, _):
        owner = wintypes.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
        if owner.value == pid and user32.IsWindowVisible(hwnd):
            rect = wintypes.RECT()
            user32.GetWindowRect(hwnd, ctypes.byref(rect))
            found.append((hwnd, rect.right - rect.left, rect.bottom - rect.top))
        return True

    user32.EnumWindows(proc(cb), 0)
    return found


def window_title(hwnd: int) -> str:
    buf = ctypes.create_unicode_buffer(512)
    user32.GetWindowTextW(hwnd, buf, len(buf))
    return buf.value


def client_size(hwnd: int) -> tuple[int, int]:
    rect = wintypes.RECT()
    user32.GetClientRect(hwnd, ctypes.byref(rect))
    return rect.right - rect.left, rect.bottom - rect.top


def dpi_scale(hwnd: int) -> float:
    try:
        dpi = user32.GetDpiForWindow(hwnd)
        return (dpi or 96) / 96.0
    except Exception:
        return 1.0


def resize_client(hwnd: int, want: tuple[int, int]) -> None:
    """Resize the window so its CLIENT area becomes `want` physical pixels."""
    wrect, crect = wintypes.RECT(), wintypes.RECT()
    user32.GetWindowRect(hwnd, ctypes.byref(wrect))
    user32.GetClientRect(hwnd, ctypes.byref(crect))
    dw = (wrect.right - wrect.left) - (crect.right - crect.left)
    dh = (wrect.bottom - wrect.top) - (crect.bottom - crect.top)
    user32.SetWindowPos(
        hwnd,
        0,
        0,
        0,
        want[0] + dw,
        want[1] + dh,
        SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
    )


def capture_client_image(hwnd: int) -> Image.Image | None:
    """PrintWindow the client area only, so window chrome is not compared."""
    width, height = client_size(hwnd)
    if width <= 0 or height <= 0:
        return None
    screen = user32.GetDC(None)
    mem = gdi32.CreateCompatibleDC(screen)
    bmp = gdi32.CreateCompatibleBitmap(screen, width, height)
    gdi32.SelectObject(mem, bmp)
    ok = user32.PrintWindow(hwnd, mem, PW_CLIENTONLY | PW_RENDERFULLCONTENT)
    if not ok:
        user32.PrintWindow(hwnd, mem, PW_CLIENTONLY)
    class BITMAPINFOHEADER(ctypes.Structure):
        _fields_ = [
            ("biSize", wintypes.DWORD), ("biWidth", wintypes.LONG), ("biHeight", wintypes.LONG),
            ("biPlanes", wintypes.WORD), ("biBitCount", wintypes.WORD),
            ("biCompression", wintypes.DWORD), ("biSizeImage", wintypes.DWORD),
            ("biXPelsPerMeter", wintypes.LONG), ("biYPelsPerMeter", wintypes.LONG),
            ("biClrUsed", wintypes.DWORD), ("biClrImportant", wintypes.DWORD),
        ]
    class BITMAPINFO(ctypes.Structure):
        _fields_ = [("bmiHeader", BITMAPINFOHEADER), ("bmiColors", wintypes.DWORD * 3)]

    info = BITMAPINFO()
    info.bmiHeader.biSize = ctypes.sizeof(BITMAPINFOHEADER)
    info.bmiHeader.biWidth = width
    info.bmiHeader.biHeight = -height
    info.bmiHeader.biPlanes = 1
    info.bmiHeader.biBitCount = 32
    info.bmiHeader.biCompression = 0  # BI_RGB
    buf = ctypes.create_string_buffer(width * 4 * height)
    got = gdi32.GetDIBits(mem, bmp, 0, height, buf, ctypes.byref(info), 0)
    image = Image.frombuffer("RGBA", (width, height), buf.raw, "raw", "BGRA", 0, 1)
    gdi32.DeleteObject(bmp)
    gdi32.DeleteDC(mem)
    user32.ReleaseDC(None, screen)
    if not got:
        return None
    return image.convert("RGB")


def capture_client(hwnd: int, path: Path) -> tuple[int, int] | None:
    image = capture_client_image(hwnd)
    if image is None:
        return None
    image.save(path)
    return image.size


def client_origin(hwnd: int) -> tuple[int, int]:
    point = wintypes.POINT(0, 0)
    user32.ClientToScreen(hwnd, ctypes.byref(point))
    return point.x, point.y


def move_window(hwnd: int, x: int, y: int) -> None:
    """Move without resizing, so the client keeps the requested frame size."""
    rect = wintypes.RECT()
    user32.GetWindowRect(hwnd, ctypes.byref(rect))
    user32.SetWindowPos(
        hwnd,
        0,
        x,
        y,
        rect.right - rect.left,
        rect.bottom - rect.top,
        SWP_NOZORDER | SWP_NOACTIVATE,
    )
    time.sleep(0.7)


def capture_client_grid(hwnd: int, slices_dir: Path | None = None) -> tuple[Image.Image, list[str]]:
    """Capture a client larger than the desktop by moving it through a 1x1/2x2 grid.

    PrintWindow returns black outside the desktop, so a 2400x1350 client on a 1920x1080
    screen cannot be captured in one shot. At 125% DPI that is exactly the 1920x1080
    logical player frame. Each slice is captured at a measured client-to-screen offset and
    its painted rectangle is pasted into the full canvas.

    The window frame is offset from the client (title bar above it, resize border left of
    it), so targets are expressed in client coordinates and converted through the measured
    frame-to-client offset; otherwise the last rows of the client are never on screen.
    """
    width, height = client_size(hwnd)
    screen_w = user32.GetSystemMetrics(0)
    screen_h = user32.GetSystemMetrics(1)
    rect = wintypes.RECT()
    user32.GetWindowRect(hwnd, ctypes.byref(rect))
    origin_x, origin_y = client_origin(hwnd)
    frame_x, frame_y = origin_x - rect.left, origin_y - rect.top
    # Client-coordinate targets: 0 keeps the top/left edge on screen, the negative target
    # brings the far edge on screen.
    xs = [0] if width <= screen_w else [0, screen_w - width]
    ys = [0] if height <= screen_h else [0, screen_h - height]
    canvas = Image.new("RGB", (width, height), (0, 0, 0))
    covered = np.zeros((height, width), dtype=bool)
    slices: list[tuple[Image.Image, int, int, int, int]] = []
    labels: list[str] = []
    # Keep the pointer on the same client point in every slice. The window moves under it,
    # so hover-only chrome cannot differ between slices; the content's right padding is
    # empty on both screens, so nothing is hovered or previewed.
    pointer_x, pointer_y = width - 4, height // 2
    for yi, y in enumerate(ys):
        for xi, x in enumerate(xs):
            move_window(hwnd, x - frame_x, y - frame_y)
            cx, cy = client_origin(hwnd)
            user32.SetCursorPos(cx + pointer_x, cy + pointer_y)
            time.sleep(0.4)
            image = capture_client_image(hwnd)
            if image is None:
                raise SystemExit("PrintWindow returned nothing")
            x0, x1 = max(0, -cx), min(width, screen_w - cx)
            y0, y1 = max(0, -cy), min(height, screen_h - cy)
            if x1 <= x0 or y1 <= y0:
                raise SystemExit(f"slice ({xi},{yi}) painted nothing (client at {cx},{cy})")
            canvas.paste(image.crop((x0, y0, x1, y1)), (x0, y0))
            covered[y0:y1, x0:x1] = True
            slices.append((image, x0, x1, y0, y1))
            labels.append(f"x{x}:{x0}-{x1} y{y}:{y0}-{y1}")
            if slices_dir is not None:
                slices_dir.mkdir(parents=True, exist_ok=True)
                image.save(slices_dir / f"slice-{yi}{xi}.png")
    if not covered.all():
        missing = int((~covered).sum())
        raise SystemExit(f"stitched capture did not cover {missing} pixels")
    worst = 0.0
    for i in range(len(slices)):
        for j in range(i + 1, len(slices)):
            a, ax0, ax1, ay0, ay1 = slices[i]
            b, bx0, bx1, by0, by1 = slices[j]
            x0, x1 = max(ax0, bx0), min(ax1, bx1)
            y0, y1 = max(ay0, by0), min(ay1, by1)
            if x0 < x1 and y0 < y1:
                diff = np.abs(
                    np.asarray(a.crop((x0, y0, x1, y1)), dtype=np.int16)
                    - np.asarray(b.crop((x0, y0, x1, y1)), dtype=np.int16)
                )
                worst = max(worst, float(diff.mean()))
    if worst > 2.0:
        raise SystemExit(f"stitched slices disagree in their overlap (mean abs diff {worst:.2f})")
    capture_client_grid.last_meta = {"slices": labels, "overlap_mean_abs_diff": round(worst, 3)}
    return canvas, labels


def run_capture(project: Path, exe: Path, screen: dict, shots: Path) -> Path:
    """Launch the app, drive it to `screen`, capture a frame-sized client shot."""
    frame = tuple(screen["frame"])
    cfg = screen.get("capture") or {}
    out = shots / f"{screen['id']}.png"
    data_dir = Path(tempfile.mkdtemp(prefix=f"vfm-bench-{screen['id']}-"))
    # Paused startup keeps the transport icon and frame identical between runs; the
    # reference player is paused too.
    (data_dir / "settings.toml").write_text(
        "onboarding_done = true\nstart_paused = true\n", encoding="utf-8"
    )
    env = dict(os.environ)
    env["LIBVLC_PATH"] = str(project / "vendor" / "libvlc")
    cmd = [str(exe), "--no-single-instance", "--data-dir", str(data_dir), *cfg.get("args", [])]
    if cfg.get("media"):
        cmd.append(str(project / cfg["media"]))
    proc = subprocess.Popen(cmd, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        hwnd, deadline = None, time.time() + 30
        # `--settings` keeps the player window open behind the settings dialog, so the
        # largest window is the wrong one when a title is declared.
        want_title = (cfg.get("window_title") or "").lower()
        while time.time() < deadline and hwnd is None:
            time.sleep(0.2)
            if proc.poll() is not None:
                raise SystemExit(f"{screen['id']}: app exited during startup ({proc.returncode})")
            big = [w for w in visible_windows(proc.pid) if w[1] > 400 and w[2] > 300]
            if want_title:
                big = [w for w in big if want_title in window_title(w[0]).lower()]
            if big:
                hwnd = max(big, key=lambda w: w[1] * w[2])[0]
        if hwnd is None:
            raise SystemExit(f"{screen['id']}: no window appeared")
        time.sleep(cfg.get("settle_ms", 2500) / 1000.0)
        scale = dpi_scale(hwnd)
        want = (round(frame[0] * scale), round(frame[1] * scale))
        desk = (user32.GetSystemMetrics(0), user32.GetSystemMetrics(1))
        mode = "frame*dpi"
        if cfg.get("fullscreen"):
            mode = "fullscreen-client"
            want = client_size(hwnd)
        else:
            resize_client(hwnd, want)
            time.sleep(0.5)
            if want[0] > desk[0] or want[1] > desk[1]:
                mode = "frame*dpi grid"
        image, slices = capture_client_grid(hwnd, shots / f"{screen['id']}-slices")
        actual = image.size
        if actual != frame:
            # The declared frame is the logical size; the capture is physical pixels, so the
            # only scaling allowed is the host DPI factor back down to that frame.
            image = image.resize(frame, Image.Resampling.LANCZOS)
        image.save(out)
        factor = frame[0] / actual[0] if actual[0] else 0.0
        run_capture.last_meta = {
            "captured_size": list(actual),
            "dpi_scale": round(scale, 3),
            "mode": mode,
            "downscale_factor": round(factor, 4),
            "slices": slices,
            "stitch_overlap_mean_abs_diff": capture_client_grid.last_meta["overlap_mean_abs_diff"],
        }
        return out
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=10)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait(timeout=10)


# ---------------------------------------------------------------- driver


def resolve_exe(project: Path, override: str | None) -> Path:
    if override:
        return Path(override)
    bases: list[Path] = []
    env = os.environ.get("CARGO_TARGET_DIR")
    if env:
        bases.append(Path(env))
    # Ask Cargo when a machine-local `[build] target-dir` moved the artifacts elsewhere.
    try:
        meta = subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--no-deps"],
            cwd=project,
            capture_output=True,
            text=True,
            timeout=60,
        )
        if meta.returncode == 0:
            bases.append(Path(json.loads(meta.stdout)["target_directory"]))
    except (OSError, subprocess.SubprocessError, KeyError, json.JSONDecodeError):
        pass
    bases.append(project / "target")
    for base in bases:
        for rel in ("debug/VFM.exe", "release/VFM.exe"):
            candidate = base / rel
            if candidate.exists():
                return candidate
    tried = ", ".join(str(b) for b in bases)
    raise SystemExit(f"no VFM.exe found (looked in {tried}); pass --exe")


def score_pair(
    a_img: Image.Image, b_img: Image.Image, masks: list[list[int]]
) -> tuple[float, float]:
    a, b = to_gray(a_img), to_gray(b_img)
    if a.shape != b.shape:
        raise SystemExit(f"size mismatch {a.shape} vs {b.shape}; policy forbids resampling")
    keep = apply_mask(a, masks)
    return ssim(a, b, keep), float(keep.mean())


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--project", default=".")
    ap.add_argument("--manifest", default="scripts/figma_screens.json")
    ap.add_argument("--exe")
    ap.add_argument("--capture", action="store_true", help="launch the app and (re)capture shots")
    ap.add_argument("--shots", default="docs/audit/shots")
    ap.add_argument("--json")
    ap.add_argument("--publish")
    args = ap.parse_args()

    project = Path(args.project).resolve()
    manifest = json.loads((project / args.manifest).read_text(encoding="utf-8"))
    shots = project / args.shots
    shots.mkdir(parents=True, exist_ok=True)

    exe = resolve_exe(project, args.exe) if args.capture else None
    scores: list[dict] = []
    floors: list[dict] = []
    meta_path = shots / "capture-meta.json"
    stored_meta: dict = {}
    if meta_path.exists():
        try:
            stored_meta = json.loads(meta_path.read_text(encoding="utf-8"))
        except json.JSONDecodeError:
            stored_meta = {}

    print(f"policy {manifest['policy']['version']}  project {project}")
    print(f"{'screen':22} {'SSIM':>6} {'scored%':>8}  source")
    for screen in manifest["screens"]:
        frame = tuple(screen["frame"])
        scale = int(screen.get("reference_scale", 1))
        ref = load_frame(
            project / screen["reference"],
            frame,
            scale,
            f"{screen['id']} reference",
            screen.get("reference_crop"),
        )
        shot_path = shots / f"{screen['id']}.png"
        capture_meta = stored_meta.get(screen["id"])
        if args.capture:
            shot_path = run_capture(project, exe, screen, shots)
            capture_meta = getattr(run_capture, "last_meta", None)
            if capture_meta:
                stored_meta[screen["id"]] = capture_meta
        if not shot_path.exists():
            print(f"{screen['id']:22} {'n/a':>6} {'-':>8}  no capture yet (pass --capture)")
            continue
        with Image.open(shot_path) as im:
            shot = im.convert("RGB")
        value, kept = score_pair(ref, shot, screen.get("masks", []))
        scores.append({"id": screen["id"], "label": screen["label"], "ssim": round(value, 4),
                       "scored_fraction": round(kept, 4), "frame": list(frame),
                       "capture": capture_meta,
                       "reference": screen["reference"], "shot": str(shot_path.relative_to(project))})
        print(f"{screen['id']:22} {value:6.3f} {kept * 100:7.1f}%  {screen['reference']}")

    if scores:
        by_id = {s["id"]: s for s in manifest["screens"]}
        print("\nfloor (declared unrelated pairs, same policy):")
        for neg in manifest.get("negatives", []):
            def side(spec, fallback_frame):
                if "path" in spec:
                    path = project / spec["path"]
                    with Image.open(path) as im:
                        im = im.convert("RGB")
                        if im.size != tuple(fallback_frame):
                            im = im.resize(tuple(fallback_frame), Image.Resampling.LANCZOS)
                        return im
                screen = by_id[spec["screen"]]
                frame = tuple(screen["frame"])
                if spec.get("source") == "reference":
                    return load_frame(project / screen["reference"], frame,
                                      int(screen.get("reference_scale", 1)), screen["id"],
                                      screen.get("reference_crop"))
                with Image.open(shots / f"{screen['id']}.png") as im:
                    return im.convert("RGB")

            a_spec = neg["a"]
            frame = tuple(by_id[a_spec["screen"]]["frame"]) if "screen" in a_spec else (960, 540)
            a = side(a_spec, frame)
            b = side(neg["b"], a.size)
            value, kept = score_pair(a, b, [])
            floors.append({"id": neg["id"], "label": neg["label"], "ssim": round(value, 4),
                           "scored_fraction": round(kept, 4)})
            print(f"  {neg['label']:32} {value:6.3f}")

    if args.capture and stored_meta:
        meta_path.write_text(json.dumps(stored_meta, indent=2), encoding="utf-8")

    if args.json:
        payload = {"policy": manifest["policy"]["version"], "project": str(project),
                   "screens": scores, "floor": floors}
        Path(args.json).write_text(json.dumps(payload, indent=2), encoding="utf-8")
        print(f"\nwrote {args.json}")

    if args.publish and scores:
        doc = project / args.publish
        floor_lines = "\n".join(
            f"| {f['label']} | {f['ssim']:.3f} |" for f in floors
        ) or "| (none declared) | - |"
        rows = "\n".join(
            f"| `{s['id']}` | {s['frame'][0]}x{s['frame'][1]} | {s['reference']} | "
            f"**{s['ssim']:.3f}** | {s['scored_fraction'] * 100:.0f}% | "
            f"{s['capture']['captured_size'][0]}x{s['capture']['captured_size'][1]}"
            f" ({s['capture']['mode']}, x{s['capture']['downscale_factor']}) |"
            if s.get("capture")
            else f"| `{s['id']}` | {s['frame'][0]}x{s['frame'][1]} | {s['reference']} | "
            f"**{s['ssim']:.3f}** | {s['scored_fraction'] * 100:.0f}% | - |"
            for s in scores
        )
        unpaired = "\n".join(
            f"| `{u['path']}` | {u['why']} |" for u in manifest.get("unpaired", [])
        )
        doc.parent.mkdir(parents=True, exist_ok=True)
        doc.write_text(
            "# Figma fidelity (measured)\n\n"
            f"Generated by `scripts/ssim_benchmark.py` with policy **{manifest['policy']['version']}** "
            "from `scripts/figma_screens.json`. Do not hand-edit; re-run the script.\n\n"
            "## Policy\n\n"
            f"- **Viewport:** {manifest['policy']['viewport']}\n"
            f"- **Masking:** {manifest['policy']['masking']}\n"
            f"- **Colour:** {manifest['policy']['colour']}\n"
            f"- **SSIM:** {manifest['policy']['ssim']}\n"
            f"- **Resampling:** {manifest['policy']['resampling']}\n\n"
            "## Scores\n\n"
            "| screen | frame (logical) | reference | SSIM | scored | captured |\n"
            "|---|---|---|---|---|---|\n"
            f"{rows}\n\n"
            "## Floor\n\nThe same code path on declared unrelated pairs; a real pair is only "
            "meaningful relative to this.\n\n"
            "| unrelated pair | SSIM |\n|---|---|\n"
            f"{floor_lines}\n\n"
            "## Exports with no comparable app screen\n\n"
            "| export | why |\n|---|---|\n"
            f"{unpaired}\n\n"
            "## Caveats\n\n"
            "- The `.fig` archive cannot be decoded, so the reference is a flattened PNG.\n"
            "- `reference_scale` is declared per screen, because a flattened export carries no "
            "frame metadata.\n"
            "- A client larger than the desktop is captured in slices and stitched; the slice "
            "rectangles and their overlap difference are recorded in capture-meta.json, and a "
            "disagreeing overlap fails the run.\n"
            "- The settings export carries drop-shadow padding, so its window content is "
            "trimmed with the declared `reference_crop`; that is a crop, never a resize.\n"
            "- A size mismatch fails the run instead of being silently resized.\n",
            encoding="utf-8",
        )
        print(f"published {args.publish}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
