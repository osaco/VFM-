#!/usr/bin/env python3
"""Drive the real cursor over the seek bar and capture the hover preview.

The seek preview only exists as an interaction, so auditing it means moving the hardware
pointer over the bar and grabbing the window. Sequence:

  1. launch VFM on one fixture in its own data dir;
  2. park the pointer in the bottom strip immediately — `ChromeIdle::should_hide()` keeps
     the bars up while the pointer is over them, which is what makes the track findable;
  3. locate the seek pill in the capture (the long `bg-control` run inside the bottom
     strip) so the hover fractions map to real screen pixels;
  4. click the play button to pause; a paused windowed player also keeps its chrome;
  5. warp to each fraction, wait for the thumbnail worker, write one PNG per position,
     then leave the bar and re-enter it.

Every shot is analysed for the preview card so the run prints what the hover actually
drew instead of leaving that to the eye.

Usage:
    python tools/seek_preview_probe.py <outdir> [--tag before]
                                       [--fractions 0.03,0.5,0.97]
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

user32 = ctypes.WinDLL("user32", use_last_error=True)
gdi32 = ctypes.WinDLL("gdi32", use_last_error=True)
kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)

PW_RENDERFULLCONTENT = 0x2
TITLES = ("Vedio for me", "فيديو من أجلي")
VK_SPACE = 0x20


class RECT(wintypes.RECT):
    pass


class KEYBDINPUT(ctypes.Structure):
    _fields_ = [
        ("type", wintypes.UINT),
        ("dwExtraInfo", ctypes.POINTER(ctypes.c_ulong)),
        ("wVk", wintypes.WORD),
        ("wScan", wintypes.WORD),
        ("dwFlags", wintypes.DWORD),
        ("time", wintypes.DWORD),
    ]


class MOUSEINPUT(ctypes.Structure):
    _fields_ = [
        ("type", wintypes.UINT),
        ("dwExtraInfo", ctypes.POINTER(ctypes.c_ulong)),
        ("dx", wintypes.LONG),
        ("dy", wintypes.LONG),
        ("mouseData", wintypes.DWORD),
        ("dwFlags", wintypes.DWORD),
        ("time", wintypes.DWORD),
    ]


class INPUT(ctypes.Structure):
    class _U(ctypes.Union):
        _fields_ = [("ki", KEYBDINPUT), ("mi", MOUSEINPUT), ("pad", ctypes.c_byte * 32)]

    _fields_ = [("type", wintypes.UINT), ("u", _U)]


INPUT_SIZE = ctypes.sizeof(INPUT)


def dpi_aware() -> float:
    try:
        user32.SetProcessDpiAwarenessContext.restype = ctypes.c_void_p
        user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
    except Exception:
        user32.SetProcessDPIAware()
    hdc = user32.GetDC(None)
    scale = gdi32.GetDeviceCaps(hdc, 88) / 96.0
    user32.ReleaseDC(None, hdc)
    return scale or 1.0


def find_window() -> int | None:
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
        if b.value in TITLES:
            r = RECT()
            user32.GetWindowRect(h, ctypes.byref(r))
            if r.right - r.left > 400:
                box["h"] = h
                return False
        return True

    user32.EnumWindows(proc(cb), 0)
    return box.get("h")


def grab(hwnd: int) -> tuple[int, int, bytes]:
    r = RECT()
    user32.GetWindowRect(hwnd, ctypes.byref(r))
    w, h = r.right - r.left, r.bottom - r.top
    screen = user32.GetDC(0)
    mem = gdi32.CreateCompatibleDC(screen)
    bmp = gdi32.CreateCompatibleBitmap(screen, w, h)
    gdi32.SelectObject(mem, bmp)
    if not user32.PrintWindow(hwnd, mem, PW_RENDERFULLCONTENT):
        user32.PrintWindow(hwnd, mem, 0)
    bi = ctypes.create_string_buffer(40 + 12)
    hw = ctypes.cast(bi, ctypes.POINTER(ctypes.c_uint32))
    hw[0] = 40
    hw[1] = w
    hw[2] = ctypes.c_int32(-h).value & 0xFFFFFFFF
    hw[3] = 0x0001 | (32 << 16)
    buf = ctypes.create_string_buffer(w * 4 * h)
    gdi32.GetDIBits(mem, bmp, 0, h, buf, bi, 0)
    gdi32.DeleteObject(bmp)
    gdi32.DeleteDC(mem)
    user32.ReleaseDC(0, screen)
    return w, h, buf.raw


def write_png(path: str, w: int, h: int, bgra: bytes) -> None:
    def chunk(tag: bytes, data: bytes) -> bytes:
        return (struct.pack(">I", len(data)) + tag + data
                + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF))

    rows = bytearray()
    for y in range(h):
        src = bgra[y * w * 4:(y + 1) * w * 4]
        rgb = bytearray(w * 3)
        for x in range(w):
            b, g, r, _ = src[x * 4:x * 4 + 4]
            rgb[x * 3:x * 3 + 3] = bytes((r, g, b))
        rows += b"\x00" + bytes(rgb)
    png = (b"\x89PNG\r\n\x1a\n"
           + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
           + chunk(b"IDAT", zlib.compress(bytes(rows), 6)) + chunk(b"IEND", b""))
    with open(path, "wb") as fh:
        fh.write(png)


def client_to_screen(hwnd: int, cx: int, cy: int) -> tuple[int, int]:
    class PT(ctypes.Structure):
        _fields_ = [("x", ctypes.c_long), ("y", ctypes.c_long)]

    p = PT(int(cx), int(cy))
    user32.ClientToScreen(hwnd, ctypes.byref(p))
    return p.x, p.y


def focus(hwnd: int) -> None:
    """Bring `hwnd` to the front.

    Windows refuses `SetForegroundWindow` for a process that is not already in the
    foreground, so briefly attach to the thread that owns it — the same trick
    tools/_keyprobe.py uses. Without this every synthetic key/click lands on whatever
    window really has focus and the probe silently tests nothing.
    """
    fg = user32.GetForegroundWindow()
    mine = kernel32.GetCurrentThreadId()
    theirs = user32.GetWindowThreadProcessId(fg, None) if fg else 0
    attached = bool(theirs) and theirs != mine
    if attached:
        user32.AttachThreadInput(mine, theirs, True)
    try:
        user32.ShowWindow(hwnd, 9)          # SW_RESTORE
        user32.BringWindowToTop(hwnd)
        user32.SetForegroundWindow(hwnd)
        user32.SetFocus(hwnd)
    finally:
        if attached:
            user32.AttachThreadInput(mine, theirs, False)
    time.sleep(0.4)



def send_vk(vk: int) -> None:
    scan = user32.MapVirtualKeyW(vk, 0)
    for flags in (0, 0x0002):
        inp = INPUT(type=1)
        inp.u.ki = KEYBDINPUT(1, None, vk, scan, flags, 0)
        user32.SendInput(1, ctypes.byref(inp), INPUT_SIZE)
        time.sleep(0.07)


def click(x: int, y: int) -> None:
    user32.SetCursorPos(x, y)
    time.sleep(0.15)
    for flags in (0x0002, 0x0004, 0x0008):  # ABSOLUTE move, down, up
        inp = INPUT(type=0)
        inp.u.mi = MOUSEINPUT(0, None, 0, 0, 0, flags | 0x8000)
        user32.SendInput(1, ctypes.byref(inp), INPUT_SIZE)
        time.sleep(0.08)


def rgb_at(raw: bytes, w: int, x: int, y: int) -> tuple[int, int, int]:
    i = (y * w + x) * 4
    b, g, r, _ = raw[i:i + 4]
    return r, g, b


def find_track(raw: bytes, w: int, h: int, scale: float):
    """Longest near-black horizontal run in the bottom strip = the seek pill track."""
    band_top = h - int(70 * scale)
    best = (0, 0, 0, 0)
    for y in range(h - 2, max(band_top, 1), -1):
        x = 0
        while x < w - 1:
            r, g, b = rgb_at(raw, w, x, y)
            if r <= 14 and g <= 14 and b <= 14:
                start = x
                while x < w - 1:
                    r, g, b = rgb_at(raw, w, x + 1, y)
                    if not (r <= 14 and g <= 14 and b <= 14):
                        break
                    x += 1
                if x - start > best[0]:
                    best = (x - start, start, x, y)
            x += 1
    if best[0] < 150:
        return None
    _, left, right, ymid = best
    return left, right, ymid


def analyse(raw: bytes, w: int, h: int, scale: float) -> dict:
    """Describe what the hover drew: the card's box, and whether a time label is inside it."""
    out = {}
    # the preview card has a border-default (#404040) 1px outline on a bg-video fill;
    # find a rectangular region whose colour differs from the same row outside it.
    # Simpler and robust: report the mid-grey "empty card" and the bordered card boxes.
    grey = []
    for y in range(0, h, 2):
        run_start = None
        for x in range(0, w, 2):
            r, g, b = rgb_at(raw, w, x, y)
            flat = abs(r - g) < 6 and abs(g - b) < 6 and 118 < r < 140
            if flat and run_start is None:
                run_start = x
            elif not flat and run_start is not None:
                if x - run_start > 60:
                    grey.append((run_start, x, y))
                run_start = None
    out["flat_grey_runs"] = grey[:6]
    out["flat_grey_count"] = len(grey)
    return out


def hover(hwnd: int, x: int, y: int, ms: float = 1.2, jiggle: bool = True) -> None:
    """Move to (client x, y) and keep nudging so the chrome does not fade out.

    `reveal-chrome()` only runs on a pointer *move*, and the idle timer is 2500 ms, so a
    single SetCursorPos followed by a long wait lets the bars fade again. A 2 px nudge
    every ~600 ms keeps `over-chrome` true without moving the hover fraction visibly.
    """
    sx, sy = client_to_screen(hwnd, x, y)
    user32.SetCursorPos(sx, sy)
    deadline = time.time() + ms
    step = 0
    while time.time() < deadline:
        time.sleep(0.35)
        if jiggle:
            step += 1
            user32.SetCursorPos(sx + (2 if step % 2 else 0), sy)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("outdir")
    ap.add_argument("--exe", default=os.path.join(ROOT, "target", "release", "VFM.exe"))
    ap.add_argument("--media", default=os.path.join(ROOT, "testdata", "1080p60.mp4"))
    ap.add_argument("--data-dir", default=r"D:\vfm-probe")
    ap.add_argument("--fractions", default="0.03,0.25,0.5,0.75,0.97")
    ap.add_argument("--tag", default="run")
    ap.add_argument("--settle", type=float, default=1.6)
    ap.add_argument("--keep-data", action="store_true",
                    help="reuse the data dir instead of starting from a clean profile")
    args = ap.parse_args()

    os.makedirs(args.outdir, exist_ok=True)
    scale = dpi_aware()
    print(f"dpi scale = {scale}")

    # The app restores its window rect and fullscreen flag from the data dir, so a previous
    # run can start this one in fullscreen with the chrome hidden. Start clean.
    if not args.keep_data:
        import shutil
        shutil.rmtree(args.data_dir, ignore_errors=True)
    os.makedirs(args.data_dir, exist_ok=True)

    env = dict(os.environ)
    env["LIBVLC_PATH"] = os.path.join(ROOT, "vendor", "libvlc")
    proc = subprocess.Popen(
        [args.exe, "--no-single-instance", "--data-dir", args.data_dir, args.media],
        env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    rc = 1
    try:
        end = time.time() + 45
        hwnd = None
        while time.time() < end:
            hwnd = find_window()
            if hwnd:
                break
            time.sleep(0.3)
        if not hwnd:
            print("FAIL: window never appeared")
            return 1
        print(f"hwnd = {hwnd}")

        focus(hwnd)
        time.sleep(1.5)
        w, h, _ = grab(hwnd)
        cr = RECT()
        user32.GetClientRect(hwnd, ctypes.byref(cr))
        print(f"window {w}x{h} client {cr.right}x{cr.bottom}")
        bar_y = h - int(25 * scale)

        # Pause first: a paused windowed player is the one state that never hides its bars.
        hover(hwnd, w // 2, int(h * 0.35), 0.8)
        send_vk(VK_SPACE)
        time.sleep(0.6)

        track = None
        for attempt in range(6):
            hover(hwnd, w // 2, bar_y, 1.0)
            w, h, raw = grab(hwnd)
            track = find_track(raw, w, h, scale)
            if track:
                break
            time.sleep(0.4)
        if track is None:
            write_png(os.path.join(args.outdir, f"{args.tag}-00-nochrome.png"), w, h, raw)
            print("FAIL: seek track not found with the bars up; see -00-nochrome.png")
            return 1
        left, right, ymid = track
        print(f"seek track px: x {left}..{right} (w {right - left}) y {ymid}")

        w, h, raw = grab(hwnd)
        write_png(os.path.join(args.outdir, f"{args.tag}-00-rest.png"), w, h, raw)

        fracs = [float(x) for x in args.fractions.split(",")]
        for f in fracs:
            hover(hwnd, int(left + (right - left) * f), ymid, args.settle)
            w, h, raw = grab(hwnd)
            out = os.path.join(args.outdir, f"{args.tag}-hover-{int(f * 100):02d}.png")
            write_png(out, w, h, raw)
            info = analyse(raw, w, h, scale)
            print(f"  f={f:<5} -> {os.path.basename(out)}  grey_runs={info['flat_grey_runs'][:3]}")

        hover(hwnd, w // 2, int(h * 0.3), 1.2, jiggle=False)
        time.sleep(1.2)
        w, h, raw = grab(hwnd)
        write_png(os.path.join(args.outdir, f"{args.tag}-01-after-leave.png"), w, h, raw)
        print("  wrote after-leave")

        hover(hwnd, int(left + (right - left) * 0.5), ymid, args.settle)
        w, h, raw = grab(hwnd)
        write_png(os.path.join(args.outdir, f"{args.tag}-02-reenter.png"), w, h, raw)
        print("  wrote reenter")
        rc = 0
    finally:
        proc.terminate()
        try:
            proc.wait(8)
        except Exception:
            proc.kill()
    return rc


if __name__ == "__main__":
    raise SystemExit(main())
