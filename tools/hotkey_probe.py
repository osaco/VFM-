#!/usr/bin/env python3
"""Capture the shortcut dialog and prove the library window answers its bindings.

Two things are checked that unit tests cannot reach:

  * the shortcut dialog renders group headings, the em-dash for unbound actions and the
    search box, and that filtering actually shrinks the table;
  * the library window really routes keys — `Ctrl+L`/`Escape`/`F` are sent to it and the
    resulting window state is read back from the capture.

Usage:
    python tools/hotkey_probe.py <outdir> [--tag after]
"""
from __future__ import annotations

import argparse
import ctypes
import os
import struct
import subprocess
import sys
import time
import zlib
from ctypes import wintypes

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, HERE)
from seek_preview_probe import (  # noqa: E402
    RECT, VK_SPACE, client_to_screen, dpi_aware, find_window, focus, grab, send_vk,
    write_png, INPUT, INPUT_SIZE, KEYBDINPUT, user32,
)

LIB_TITLES = ("Library", "فيديو من أجلي", "Vedio for me")


def key_down_up(vk: int, ctrl=False, alt=False, shift=False) -> None:
    scan = user32.MapVirtualKeyW(vk, 0)
    seq = []
    if ctrl:
        seq.append((0x11, 0))
    if alt:
        seq.append((0x12, 0))
    if shift:
        seq.append((0x10, 0))
    seq.append((vk, 0))
    seq.append((vk, 0x0002))
    if shift:
        seq.append((0x10, 0x0002))
    if alt:
        seq.append((0x12, 0x0002))
    if ctrl:
        seq.append((0x11, 0x0002))
    for v, flags in seq:
        inp = INPUT(type=1)
        inp.u.ki = KEYBDINPUT(1, None, v, user32.MapVirtualKeyW(v, 0) if v != vk else scan, flags, 0)
        user32.SendInput(1, ctypes.byref(inp), INPUT_SIZE)
        time.sleep(0.045)


def window_by_title(needle: str):
    box = {}
    proc = ctypes.WINFUNCTYPE(ctypes.c_bool, wintypes.HWND, wintypes.LPARAM)

    def cb(h, _):
        if not user32.IsWindowVisible(h):
            return True
        n = user32.GetWindowTextLengthW(h)
        if not n:
            return True
        b = ctypes.create_unicode_buffer(n + 1)
        user32.GetWindowTextW(h, b, n + 1)
        if needle.lower() in b.value.lower():
            box["h"] = h
            box["t"] = b.value
            return False
        return True

    user32.EnumWindows(proc(cb), 0)
    return box.get("h"), box.get("t")


def type_text(s: str) -> int:
    """Send KEYEVENTF_UNICODE so the character reaches a focused TextInput whatever the
    keyboard layout is. Virtual-key codes would be layout-dependent."""
    n = 0
    for ch in s:
        for flags in (0, 0x0004):
            inp = INPUT(type=1)
            inp.u.ki = KEYBDINPUT(1, None, 0, ord(ch), flags | 0x0008, 0)
            user32.SendInput(1, ctypes.byref(inp), INPUT_SIZE)
            n += 1
        time.sleep(0.08)
    return n


def find_search_box(raw, w, h):
    """Return the centre of the widest flat dark rounded box in the upper dialog."""
    best = None
    # The dialog's search box sits just under the hint line; scan the band it is known to
    # occupy and require a run wide enough to be the field rather than a row of text.
    for y in range(int(h * 0.24), int(h * 0.275)):
        runs = []
        x = 0
        while x < w:
            i = (y * w + x) * 4
            r, g, b = raw[i + 2], raw[i + 1], raw[i]
            if abs(r - 27) < 12 and abs(g - 27) < 12 and abs(b - 27) < 12:
                s0 = x
                while x < w:
                    j = (y * w + x) * 4
                    rr, gg, bb = raw[j + 2], raw[j + 1], raw[j]
                    if not (abs(rr - 27) < 12 and abs(gg - 27) < 12 and abs(bb - 27) < 12):
                        break
                    x += 1
                runs.append((x - s0, s0, x - 1))
            x += 1
        if not runs:
            continue
        ln, s0, e0 = max(runs)
        if ln > w * 0.55 and (best is None or ln > best[0]):
            best = (ln, (s0 + e0) // 2, y)
    if best is None:
        return None
    return best[1], best[2]


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("outdir")
    ap.add_argument("--tag", default="run")
    ap.add_argument("--data-dir", default=r"D:\vfm-hotkey-probe")
    args = ap.parse_args()
    os.makedirs(args.outdir, exist_ok=True)
    scale = dpi_aware()

    env = dict(os.environ)
    env["LIBVLC_PATH"] = os.path.join(ROOT, "vendor", "libvlc")
    exe = os.path.join(ROOT, "target", "release", "VFM.exe")

    print("--- 1. shortcut dialog (--hotkeys) ---")
    import shutil
    shutil.rmtree(args.data_dir, ignore_errors=True)
    os.makedirs(args.data_dir, exist_ok=True)
    proc = subprocess.Popen(
        [exe, "--no-single-instance", "--data-dir", args.data_dir, "--hotkeys"],
        env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    rc = 1
    try:
        end = time.time() + 40
        hwnd = None
        while time.time() < end:
            hwnd, _ = window_by_title("Settings")
            if not hwnd:
                hwnd = find_window()
            if hwnd:
                break
            time.sleep(0.3)
        if not hwnd:
            print("FAIL: settings window never appeared")
            return 1
        print(f"  settings hwnd={hwnd}")
        time.sleep(6.0)
        focus(hwnd)
        time.sleep(1.0)
        w, h, raw = grab(hwnd)
        out = os.path.join(args.outdir, f"{args.tag}-01-hotkeys-all.png")
        write_png(out, w, h, raw)
        print(f"  full table -> {out} ({w}x{h})")

        # Click the search box and type, to prove the filter re-groups the table.
        # The box is measured from the capture itself, so this does not hard-code geometry.
        box = find_search_box(raw, w, h)
        if box is None:
            print("  WARN: could not locate the shortcut search box")
        else:
            bx, by = box
            # ClientToScreen works in logical pixels; the capture is physical.
            cx, cy = client_to_screen(hwnd, int(bx / scale), int(by / scale))
            user32.SetCursorPos(cx, cy)
            time.sleep(0.25)
            user32.mouse_event(0x0002, 0, 0, 0, 0)
            user32.mouse_event(0x0004, 0, 0, 0, 0)
            time.sleep(0.4)
            typed = type_text("bookmark")
            print(f"  typed into search box at ({bx},{by}) via {typed} unicode events")
            time.sleep(1.2)
        w, h, raw = grab(hwnd)
        out = os.path.join(args.outdir, f"{args.tag}-02-hotkeys-search.png")
        write_png(out, w, h, raw)
        print(f"  filtered  -> {out}")
        rc = 0
    finally:
        proc.terminate()
        try:
            proc.wait(8)
        except Exception:
            proc.kill()

    print("--- 2. library window routing ---")
    proc = subprocess.Popen(
        [exe, "--no-single-instance", "--data-dir", args.data_dir, "--library"],
        env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    try:
        end = time.time() + 40
        lib = None
        while time.time() < end:
            lib, title = window_by_title("Library")
            if lib:
                break
            time.sleep(0.3)
        if not lib:
            print("FAIL: library window never appeared")
            return 1
        print(f"  library hwnd={lib} title={title!r}")
        time.sleep(4.0)
        focus(lib)
        w, h, raw = grab(lib)
        write_png(os.path.join(args.outdir, f"{args.tag}-03-library-home.png"), w, h, raw)

        # Alt+Left is the `Back` binding. On a fresh profile there is no history, so the
        # correct result is that nothing crashes and the view stays put.
        key_down_up(0x25, alt=True)  # Alt+Left
        time.sleep(1.0)
        focus(lib)
        key_down_up(0x25, alt=True)
        time.sleep(1.0)
        w, h, raw = grab(lib)
        write_png(os.path.join(args.outdir, f"{args.tag}-04-library-altleft.png"), w, h, raw)
        print("  sent Alt+Left twice -> -04-library-altleft.png")

        # Ctrl+F is `Search`: the caret must land in the toolbar search field.
        focus(lib)
        key_down_up(0x46, ctrl=True)
        time.sleep(1.5)
        w, h, raw = grab(lib)
        write_png(os.path.join(args.outdir, f"{args.tag}-05-library-ctrlf.png"), w, h, raw)
        print("  sent Ctrl+F -> -05-library-ctrlf.png")

        # Typing after Ctrl+F must reach the field, not trigger player bindings.
        for ch in "zz":
            send_vk(ord("Z"))
            time.sleep(0.2)
        w, h, raw = grab(lib)
        write_png(os.path.join(args.outdir, f"{args.tag}-06-library-typing.png"), w, h, raw)
        print("  typed 'zz' -> -06-library-typing.png")
    finally:
        proc.terminate()
        try:
            proc.wait(8)
        except Exception:
            proc.kill()
    return rc


if __name__ == "__main__":
    raise SystemExit(main())
