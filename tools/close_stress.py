#!/usr/bin/env python3
"""Close-safety stress test: close the VFM window in every playback state.

For each scenario the app is launched, driven into a state, and then closed with
WM_CLOSE - the same message the title-bar X sends. A run counts as a crash when the
process exits non-zero, writes a `crash.log`, or logs a panic.

Scenarios (default 10 runs each):
  playing   media is playing when the window closes
  paused    media is paused when the window closes
  finished  a very short clip has reached EndReached when the window closes
  mid-drop  a WM_DROPFILES is posted and the window is closed immediately after,
            so the close races the off-thread folder scan / playlist load

Usage:
    python tools/close_stress.py --exe target/debug/VFM.exe --runs 10
"""

from __future__ import annotations

import argparse
import ctypes
import ctypes.wintypes as wintypes
import math
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from ui_probe import force_foreground, send_key, vk_for, visible_windows  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
user32 = ctypes.WinDLL("user32", use_last_error=True)
kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)

WM_CLOSE = 0x0010
WM_DROPFILES = 0x0233
GMEM_MOVEABLE = 0x0002
GMEM_ZEROINIT = 0x0040


class DROPFILES(ctypes.Structure):
    _fields_ = [
        ("pFiles", wintypes.DWORD),
        ("pt", wintypes.POINT),
        ("fNC", wintypes.BOOL),
        ("fWide", wintypes.BOOL),
    ]


def post_drop(hwnd: int, path: Path) -> bool:
    """Post a WM_DROPFILES carrying one file path, as Explorer does on a drop."""
    files = str(path) + "\0\0"
    data = files.encode("utf-16-le")
    header = DROPFILES()
    header.pFiles = ctypes.sizeof(DROPFILES)
    header.fNC = False
    header.fWide = True
    total = ctypes.sizeof(DROPFILES) + len(data)
    handle = kernel32.GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, total)
    if not handle:
        return False
    ptr = kernel32.GlobalLock(handle)
    if not ptr:
        kernel32.GlobalFree(handle)
        return False
    ctypes.memmove(ptr, ctypes.byref(header), ctypes.sizeof(DROPFILES))
    ctypes.memmove(ptr + ctypes.sizeof(DROPFILES), data, len(data))
    kernel32.GlobalUnlock(handle)
    # The receiver owns the block and frees it with DragFinish.
    return bool(user32.PostMessageW(hwnd, WM_DROPFILES, handle, 0))


def main_window(pid: int) -> int | None:
    """The largest visible window of the process (the player or the library).

    Slint also creates tiny untitled helper windows during startup; requiring a
    real-sized window keeps the harness from closing one of those instead.
    """
    windows = [w for w in visible_windows(pid) if w[4] > 200 and w[5] > 200]
    if not windows:
        return None
    windows.sort(key=lambda w: w[4] * w[5], reverse=True)
    return windows[0][0]


def make_short_wav(path: Path, seconds: float = 0.6, rate: int = 8000) -> None:
    """Write a tiny valid mono 8-bit WAV so EndReached happens within a few seconds."""
    frames = int(rate * seconds)
    data = bytes(128 + int(40 * math.sin(i / 8.0)) for i in range(frames))
    header = b"RIFF" + struct.pack("<I", 36 + len(data)) + b"WAVEfmt "
    header += struct.pack("<IHHIIHH", 16, 1, 1, rate, rate, 1, 8)
    header += b"data" + struct.pack("<I", len(data))
    path.write_bytes(header + data)


def run_once(
    exe: Path,
    media: Path,
    scenario: str,
    data_dir: Path,
    drop_path: Path | None = None,
) -> dict[str, object]:
    data_dir.mkdir(parents=True, exist_ok=True)
    # A fresh profile would open the first-run onboarding window, which is not the
    # window under test. Settings deserialise with defaults for absent fields, so one
    # key is enough to skip it.
    (data_dir / "settings.toml").write_text("onboarding_done = true\n", encoding="utf-8")
    env = dict(os.environ)
    env["LIBVLC_PATH"] = str(ROOT / "vendor" / "libvlc")
    out = data_dir / "stdout.txt"
    err = data_dir / "stderr.txt"
    with open(out, "wb") as so, open(err, "wb") as se:
        proc = subprocess.Popen(
            [str(exe), "--no-single-instance", "--data-dir", str(data_dir), str(media)],
            stdout=so,
            stderr=se,
            env=env,
        )
        hwnd = None
        deadline = time.time() + 20
        while time.time() < deadline and hwnd is None:
            time.sleep(0.2)
            if proc.poll() is not None:
                break
            hwnd = main_window(proc.pid)
        if hwnd is None:
            proc.kill()
            proc.wait(timeout=10)
            return {"scenario": scenario, "result": "no-window", "exit": proc.returncode}

        time.sleep(1.5)  # let playback start
        if scenario == "paused":
            force_foreground(hwnd)
            send_key(vk_for("space"))
            time.sleep(0.5)
        elif scenario == "finished":
            time.sleep(3.0)  # the 0.6 s clip has ended by now
        elif scenario == "mid-drop":
            post_drop(hwnd, drop_path or media)
            user32.PostMessageW(hwnd, WM_CLOSE, 0, 0)
            time.sleep(0.05)
        if scenario != "mid-drop":
            user32.PostMessageW(hwnd, WM_CLOSE, 0, 0)
        try:
            code = proc.wait(timeout=25)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait(timeout=10)
            return {"scenario": scenario, "result": "hang", "exit": None}

    crash_log = data_dir / "crash.log"
    vfm_log = data_dir / "vfm.log"
    panic = crash_log.exists() and crash_log.stat().st_size > 0
    if not panic and vfm_log.exists():
        panic = "panicked at" in vfm_log.read_text(encoding="utf-8", errors="replace")
    if code != 0 or panic:
        result = "CRASH"
    else:
        result = "ok"
    return {"scenario": scenario, "result": result, "exit": code}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", default="target/debug/VFM.exe")
    parser.add_argument("--runs", type=int, default=10)
    parser.add_argument("--scenario", action="append", default=None)
    args = parser.parse_args()

    exe = (ROOT / args.exe).resolve() if not Path(args.exe).is_absolute() else Path(args.exe)
    if not exe.exists():
        raise SystemExit(f"missing executable: {exe}")
    media = ROOT / "testdata" / "1080p60.mp4"
    if not media.exists():
        raise SystemExit(f"missing media fixture: {media}")

    scratch = Path(tempfile.mkdtemp(prefix="vfm-close-"))
    short = scratch / "short.wav"
    make_short_wav(short)
    second = ROOT / "testdata" / "sample1080p-b.mp4"
    drop_media = second if second.exists() else media

    scenarios = args.scenario or ["playing", "paused", "finished", "mid-drop"]
    rows: list[dict[str, object]] = []
    try:
        for scenario in scenarios:
            for run in range(args.runs):
                data_dir = scratch / f"{scenario}-{run}"
                source = short if scenario == "finished" else media
                row = run_once(
                    exe,
                    source,
                    scenario,
                    data_dir,
                    drop_path=drop_media if scenario == "mid-drop" else None,
                )
                rows.append(row)
                print(f"{scenario:9} run {run + 1:2}/{args.runs}: {row['result']:9} exit={row['exit']}")
    finally:
        print("\n=== summary ===")
        for scenario in scenarios:
            subset = [r for r in rows if r["scenario"] == scenario]
            bad = [r for r in subset if r["result"] != "ok"]
            print(
                f"{scenario:9} runs={len(subset):2} ok={len(subset) - len(bad):2} failed={len(bad):2}"
                + (f"  -> {[r['result'] for r in bad]}" if bad else "")
            )
        if any(r["result"] != "ok" for r in rows):
            print(f"logs kept in {scratch}")
            return 1
        shutil.rmtree(scratch, ignore_errors=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
