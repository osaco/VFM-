#!/usr/bin/env python3
"""Seed a VFM profile for the F5 library-panel probe.

Plays each media file for a few seconds through the real binary so the library rows are
created by the app itself (not by writing the database), then closes the window with
`WM_CLOSE` - the same message the title-bar X sends - and waits for the process to exit.

Usage:
    python tools/f5_seed.py --profile D:\\vfm-tmp\\f5\\profile D:\\vfm-tmp\\f5\\media\\alpha.mp4 ...
"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, HERE)

import ui_probe as up  # noqa: E402

EXE = os.path.join(ROOT, "target", "release", "VFM.exe")
LIBVLC = os.path.join(ROOT, "vendor", "libvlc")
WM_CLOSE = 0x0010


def seed(exe: str, profile: str, media: str, seconds: float) -> int:
    env = dict(os.environ)
    env["APPDATA"] = profile
    env["LOCALAPPDATA"] = profile
    env["LIBVLC_PATH"] = LIBVLC
    env["PATH"] = LIBVLC + os.pathsep + env.get("PATH", "")
    log = open(os.path.join(profile, "seed-" + os.path.basename(media) + ".log"), "w", encoding="utf-8")
    proc = subprocess.Popen(
        [exe, "--data-dir", profile, "--no-single-instance", media],
        env=env,
        cwd=ROOT,
        stdout=log,
        stderr=subprocess.STDOUT,
    )
    try:
        player = None
        deadline = time.time() + 40
        while time.time() < deadline and player is None:
            for hwnd, title, _l, _t, w, h in up.visible_windows(proc.pid):
                if w >= 600 and "welcome" not in title.lower():
                    player = hwnd
                    break
            if player is None:
                time.sleep(0.3)
        if player is None:
            print(f"FAIL: {media}: no player window")
            return 1
        time.sleep(seconds)
        up.user32.PostMessageW(player, WM_CLOSE, 0, 0)
        try:
            code = proc.wait(timeout=15)
        except subprocess.TimeoutExpired:
            print(f"FAIL: {media}: the process did not exit after WM_CLOSE")
            return 1
        print(f"seeded {os.path.basename(media)}: exit={code} after {seconds:.0f}s of playback")
        return 0 if code == 0 else 1
    finally:
        if proc.poll() is None:
            proc.kill()
        log.close()


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--exe", default=EXE)
    ap.add_argument("--profile", required=True)
    ap.add_argument("--seconds", type=float, default=6.0)
    ap.add_argument("media", nargs="+")
    ns = ap.parse_args()
    if not os.path.exists(ns.exe):
        print(f"FAIL: player not built: {ns.exe}")
        return 2
    os.makedirs(ns.profile, exist_ok=True)
    for path in ns.media:
        if not os.path.exists(path):
            print(f"FAIL: media not found: {path}")
            return 2
        code = seed(ns.exe, ns.profile, path, ns.seconds)
        if code != 0:
            return code
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
