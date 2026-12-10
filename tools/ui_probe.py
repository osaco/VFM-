#!/usr/bin/env python3
"""Launch VFM against a throw-away profile, capture one window, and measure it.

The audit reports were written partly from reasoning about layout code, and that missed
two things an auxiliary window can get wrong: a row can be laid out outside the window's
bounds (Slint sizes a window from `preferred-*` before it knows the monitor scale), and a
keyboard path can exist in the `.slint` file yet never fire because no `FocusScope` holds
focus. This tool closes that gap. It starts the app with a fresh `--data-dir` so
first-run screens appear, optionally sends real input through SendInput, and reports the
window's size plus the bounding box of any colour you ask for — so "is the bottom row
painted?" and "does Escape close it?" become measurements instead of arguments.

Usage:
    # is the Skip/Start row painted at this DPI?
    python tools/ui_probe.py --title VFM --out shot.png --find "#D37918" -- --onboarding

    # does Escape dismiss first-run?
    python tools/ui_probe.py --title VFM --send escape --expect-gone -- --onboarding

    # click the Start button, then assert the window is gone
    python tools/ui_probe.py --title VFM --click 1500,1290 --expect-gone -- --onboarding

Everything after `--` is passed to VFM.exe verbatim. `--find` takes a hex colour with an
optional `~tolerance` and may be repeated.
"""

from __future__ import annotations

import argparse
import ctypes
import os
import subprocess
import sys
import time
from ctypes import wintypes

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import print_window as pw  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE = os.environ.get("VFM_EXE", os.path.join(ROOT, "target", "release", "VFM.exe"))
LIBVLC = os.environ.get("LIBVLC_PATH", os.path.join(ROOT, "vendor", "libvlc"))

user32 = pw.user32


class KEYBDINPUT(ctypes.Structure):
    _fields_ = [
        ("wVk", wintypes.WORD),
        ("wScan", wintypes.WORD),
        ("dwFlags", wintypes.DWORD),
        ("time", wintypes.DWORD),
        ("dwExtraInfo", ctypes.POINTER(ctypes.c_ulong)),
    ]


class MOUSEINPUT(ctypes.Structure):
    _fields_ = [
        ("dx", ctypes.c_long),
        ("dy", ctypes.c_long),
        ("mouseData", wintypes.DWORD),
        ("dwFlags", wintypes.WORD),
        ("time", wintypes.DWORD),
        ("dwExtraInfo", ctypes.POINTER(ctypes.c_ulong)),
    ]


class _INPUTUNION(ctypes.Union):
    _fields_ = [("ki", KEYBDINPUT), ("mi", MOUSEINPUT), ("pad", ctypes.c_byte * 32)]


class INPUT(ctypes.Structure):
    _fields_ = [("type", wintypes.DWORD), ("u", _INPUTUNION)]


INPUT_SIZE = ctypes.sizeof(INPUT)
KEYEVENT_KEYUP = 0x0002
MOUSE_MOVE, MOUSE_DOWN, MOUSE_UP, MOUSE_ABSOLUTE = 0x0001, 0x0002, 0x0004, 0x8000

VK = {
    "return": 0x0D,
    "enter": 0x0D,
    "escape": 0x1B,
    "tab": 0x09,
    "space": 0x20,
    "backspace": 0x08,
    "delete": 0x2E,
    "left": 0x25,
    "up": 0x26,
    "right": 0x27,
    "down": 0x28,
}


def vk_for(name: str) -> int | None:
    """Named key, or a single letter/digit mapped to its US-layout virtual key."""
    key = name.lower()
    if key in VK:
        return VK[key]
    if len(key) == 1 and ("a" <= key <= "z" or "0" <= key <= "9"):
        return ord(key.upper()) if key.isalpha() else ord(key)
    return None


def rgb(hex_colour: str) -> tuple[int, int, int]:
    text = hex_colour.lstrip("#")
    return (int(text[0:2], 16), int(text[2:4], 16), int(text[4:6], 16))


def parse_find(spec: str) -> tuple[tuple[int, int, int], int]:
    colour, _, tol = spec.partition("~")
    return rgb(colour), int(tol) if tol else 12


def visible_windows(pid: int) -> list[tuple[int, str, int, int, int, int]]:
    found: list[tuple[int, str, int, int, int, int]] = []
    proc = ctypes.WINFUNCTYPE(ctypes.c_bool, wintypes.HWND, wintypes.LPARAM)

    def callback(hwnd: int, _) -> bool:
        owner = wintypes.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
        if owner.value != pid or not user32.IsWindowVisible(hwnd):
            return True
        length = user32.GetWindowTextLengthW(hwnd)
        buffer = ctypes.create_unicode_buffer(length + 1)
        user32.GetWindowTextW(hwnd, buffer, length + 1)
        rect = wintypes.RECT()
        user32.GetWindowRect(hwnd, ctypes.byref(rect))
        found.append(
            (hwnd, buffer.value, rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top)
        )
        return True

    user32.EnumWindows(proc(callback), 0)
    return found


def force_foreground(hwnd: int) -> None:
    """SendInput lands on the foreground window, and Windows refuses the call to a
    background process, so attach to the thread that owns the foreground first."""
    mine = ctypes.windll.kernel32.GetCurrentThreadId()
    fg = user32.GetForegroundWindow()
    other = user32.GetWindowThreadProcessId(fg, None) if fg else 0
    attached = bool(other) and other != mine
    if attached:
        user32.AttachThreadInput(mine, other, True)
    try:
        user32.ShowWindow(hwnd, 9)
        user32.BringWindowToTop(hwnd)
        user32.SetForegroundWindow(hwnd)
        user32.SetFocus(hwnd)
    finally:
        if attached:
            user32.AttachThreadInput(mine, other, False)


def send_key(vk: int) -> None:
    """Down+up for `vk`, exactly as a physical keyboard produces it.

    Slint's Windows backend derives `event.text` from WM_KEYDOWN/WM_CHAR, which the OS
    builds from the scan code. Adding a second event with KEYEVENTF_EXTENDEDKEY injects a
    *different* character (measured: pressing R also opened the queue, because the extended
    form decoded as Q), so only the plain scan-code form goes out.
    """
    scan = user32.MapVirtualKeyW(vk, 0)
    for flags in (0, KEYEVENT_KEYUP):
        inp = INPUT(type=1)
        inp.u.ki = KEYBDINPUT(vk, scan, flags, 0, None)
        user32.SendInput(1, ctypes.byref(inp), INPUT_SIZE)
        time.sleep(0.05)


def click_at(x: int, y: int) -> None:
    """Click at physical screen coordinates (absolute, normalised to 0..65535)."""
    screen_w = user32.GetSystemMetrics(0)
    screen_h = user32.GetSystemMetrics(1)
    move = INPUT(type=0)
    move.u.mi = MOUSEINPUT(
        int(x * 65535 / screen_w), int(y * 65535 / screen_h), 0, MOUSE_MOVE | MOUSE_ABSOLUTE, 0, None
    )
    user32.SendInput(1, ctypes.byref(move), INPUT_SIZE)
    time.sleep(0.15)
    for flag in (MOUSE_DOWN, MOUSE_UP):
        btn = INPUT(type=0)
        btn.u.mi = MOUSEINPUT(0, 0, 0, flag, 0, None)
        user32.SendInput(1, ctypes.byref(btn), INPUT_SIZE)
        time.sleep(0.06)


def grab_image(hwnd: int):
    """PrintWindow the whole window (frame included) into an RGBA image.

    `grab` is the same capture written to disk. Polling a window for "did this input
    change anything" needs the pixels without the PNG round-trip, so that path stays
    in memory.
    """
    from PIL import Image

    g = pw.gdi32
    rect = wintypes.RECT()
    user32.GetWindowRect(hwnd, ctypes.byref(rect))
    width, height = rect.right - rect.left, rect.bottom - rect.top
    if width <= 0 or height <= 0:
        return None
    screen = user32.GetDC(None)
    mem = g.CreateCompatibleDC(screen)
    bmp = g.CreateCompatibleBitmap(screen, width, height)
    g.SelectObject(mem, bmp)
    if not user32.PrintWindow(hwnd, mem, pw.PW_RENDERFULLCONTENT):
        user32.PrintWindow(hwnd, mem, 0)
    info = pw.BITMAPINFO()
    info.bmiHeader.biSize = ctypes.sizeof(pw.BITMAPINFOHEADER)
    info.bmiHeader.biWidth = width
    info.bmiHeader.biHeight = -height
    info.bmiHeader.biPlanes = 1
    info.bmiHeader.biBitCount = 32
    info.bmiHeader.biCompression = pw.BI_RGB
    buf = ctypes.create_string_buffer(width * 4 * height)
    got = g.GetDIBits(mem, bmp, 0, height, buf, ctypes.byref(info), pw.DIB_RGB_COLORS)
    pixels = Image.frombuffer("RGBA", (width, height), buf.raw, "raw", "BGRA", 0, 1)
    g.DeleteObject(bmp)
    g.DeleteDC(mem)
    user32.ReleaseDC(None, screen)
    if not got:
        return None
    return pixels


def grab(hwnd: int, path: str) -> tuple[int, int] | None:
    """PrintWindow the whole window (frame included) into `path`; returns (w, h)."""
    pixels = grab_image(hwnd)
    if pixels is None:
        return None
    width, height = pixels.size
    pixels.convert("RGB").save(path)
    return width, height


def bbox(pixels, target: tuple[int, int, int], tol: int) -> tuple[int, tuple[int, int, int, int]]:
    """Count pixels within `tol` of `target` and report their bounding box."""
    import numpy as np

    data = np.asarray(pixels.convert("RGB")).astype(int)
    near = np.all(np.abs(data - np.array(target, dtype=int)) <= tol, axis=2)
    hits = int(near.sum())
    if not hits:
        return 0, (0, 0, -1, -1)
    ys, xs = np.nonzero(near)
    return hits, (int(xs.min()), int(ys.min()), int(xs.max()), int(ys.max()))


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--title", required=True, help="window title substring to capture")
    ap.add_argument("--out", default=None, help="PNG destination (omit to skip capture)")
    ap.add_argument("--find", action="append", default=[], help="hex colour to locate, e.g. #D37918~20")
    ap.add_argument("--data-dir", default=None, help="profile dir (default: testdata/_probe)")
    ap.add_argument("--exe", default=EXE)
    ap.add_argument("--wait", type=float, default=6.0, help="seconds to wait for the window")
    ap.add_argument("--send", action="append", default=[], help="key to send: named, or a single letter/digit")
    ap.add_argument("--click", default=None, help="physical screen x,y to click before capturing")
    ap.add_argument(
        "--click-in-window",
        default=None,
        help="x,y inside the captured window to click (frame included); avoids guessing where "
        "the window manager placed it",
    )
    ap.add_argument(
        "--expect-gone", action="store_true", help="after --send/--click, assert the window is hidden"
    )
    ap.add_argument("args", nargs="*", help="extra arguments for VFM.exe (after --)")
    ns = ap.parse_args()

    data_dir = ns.data_dir or os.path.join(ROOT, "testdata", "_probe")
    os.makedirs(data_dir, exist_ok=True)
    if ns.out:
        os.makedirs(os.path.dirname(os.path.abspath(ns.out)) or ".", exist_ok=True)
    env = dict(os.environ, LIBVLC_PATH=LIBVLC, PATH=LIBVLC + os.pathsep + os.environ.get("PATH", ""))
    argv = [ns.exe, "--data-dir", data_dir, "--no-single-instance"] + ns.args
    proc = subprocess.Popen(argv, env=env, cwd=ROOT)
    pw.dpi_aware()
    try:
        picked = None
        deadline = time.time() + ns.wait
        while time.time() < deadline:
            for hwnd, title, l, t, w, h in visible_windows(proc.pid):
                if ns.title.lower() in title.lower():
                    picked = (hwnd, title, l, t, w, h)
                    break
            if picked:
                break
            time.sleep(0.3)
        if not picked:
            print(f"FAIL: no window matching {ns.title!r} within {ns.wait}s; visible windows:")
            for hwnd, title, _l, _t, w, h in visible_windows(proc.pid):
                print(f"  {title!r} {w}x{h}")
            return 1
        hwnd, title, left, top, width, height = picked
        print(f"window rect left={left} top={top} size={width}x{height}")
        force_foreground(hwnd)
        time.sleep(0.6)
        for name in ns.send:
            vk = vk_for(name)
            if vk is None:
                print(f"FAIL: unknown key {name!r}; known: {', '.join(sorted(VK))} or a single letter")
                return 1
            send_key(vk)
            time.sleep(0.8)
        if ns.click:
            x, _, y = ns.click.partition(",")
            click_at(int(x), int(y))
            time.sleep(0.8)
        if ns.click_in_window:
            x, _, y = ns.click_in_window.partition(",")
            click_at(left + int(x), top + int(y))
            print(f"clicked window-local ({x}, {y}) -> screen ({left + int(x)}, {top + int(y)})")
            time.sleep(0.8)
        if ns.expect_gone:
            still = bool(user32.IsWindowVisible(hwnd))
            print(
                f"after send={ns.send} click={ns.click} click-in-window={ns.click_in_window}: "
                f"visible={still} -> {'PASS' if not still else 'FAIL'}"
            )
            return 0 if not still else 1
        if not ns.out:
            print(f"window {title!r} outer={width}x{height}; no --out, skipping capture")
            return 0
        if not grab(hwnd, ns.out):
            print("FAIL: PrintWindow produced nothing")
            return 1
        from PIL import Image

        image = Image.open(ns.out)
        print(f"window {title!r} outer={width}x{height} capture={image.width}x{image.height}")
        print(f"wrote {ns.out}")
        for spec in ns.find:
            target, tol = parse_find(spec)
            hits, (x0, y0, x1, y1) = bbox(image, target, tol)
            if hits:
                print(
                    f"  {spec}: {hits}px bbox x[{x0}..{x1}] y[{y0}..{y1}] "
                    f"({x1 - x0 + 1}x{y1 - y0 + 1}) bottom-gap={image.height - 1 - y1}px"
                )
            else:
                print(f"  {spec}: 0px NOT PAINTED")
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
