#!/usr/bin/env python3
"""Capture a window with PrintWindow and write PNG directly (no ffmpeg/Pillow needed).

Usage:
    python tools/pw_png.py <output.png> [--title "Vedio for me"] [--no-launch]
                           [--media FILE] [--extra=--library] [--wait 8]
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

APP = os.environ.get("VFM_EXE", r"D:\تجاربي\VLC MAINE 2 HY\target\release\VFM.exe")
LIBVLC = os.environ.get("LIBVLC_PATH", r"D:\تجاربي\VLC MAINE 2 HY\vendor\libvlc")
TITLES = ("Vedio for me", "فيديو من أجلي", "Library", "Settings", "Open Media")

user32 = ctypes.WinDLL("user32", use_last_error=True)
gdi32 = ctypes.WinDLL("gdi32", use_last_error=True)
PW_RENDERFULLCONTENT = 0x2
DIB_RGB_COLORS = 0


class BITMAPINFOHEADER(ctypes.Structure):
    _fields_ = [
        ("biSize", wintypes.DWORD), ("biWidth", wintypes.LONG),
        ("biHeight", wintypes.LONG), ("biPlanes", wintypes.WORD),
        ("biBitCount", wintypes.WORD), ("biCompression", wintypes.DWORD),
        ("biSizeImage", wintypes.DWORD), ("biXPelsPerMeter", wintypes.LONG),
        ("biYPelsPerMeter", wintypes.LONG), ("biClrUsed", wintypes.DWORD),
        ("biClrImportant", wintypes.DWORD),
    ]


class BITMAPINFO(ctypes.Structure):
    _fields_ = [("bmiHeader", BITMAPINFOHEADER), ("bmiColors", wintypes.DWORD * 3)]


def write_png(path: str, width: int, height: int, bgra: bytes) -> None:
    def chunk(tag: bytes, data: bytes) -> bytes:
        return (struct.pack(">I", len(data)) + tag + data
                + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF))

    rows = bytearray()
    src_stride = width * 4
    out_stride = width * 3
    for y in range(height):
        row = bgra[y * src_stride:(y + 1) * src_stride]
        rgb = bytearray(out_stride)
        for x in range(width):
            b, g, r, _ = row[x * 4:x * 4 + 4]
            rgb[x * 3:x * 3 + 3] = bytes((r, g, b))
        rows += b"\x00" + rgb
    png = (b"\x89PNG\r\n\x1a\n"
           + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
           + chunk(b"IDAT", zlib.compress(bytes(rows), 6))
           + chunk(b"IEND", b""))
    with open(path, "wb") as f:
        f.write(png)


def find_window(titles: tuple[str, ...]) -> int | None:
    hits: list[int] = []
    proc = ctypes.WINFUNCTYPE(ctypes.c_bool, wintypes.HWND, wintypes.LPARAM)

    def cb(hwnd, _):
        n = user32.GetWindowTextLengthW(hwnd)
        buf = ctypes.create_unicode_buffer(n + 1)
        user32.GetWindowTextW(hwnd, buf, n + 1)
        if buf.value in titles:
            hits.append(hwnd)
        return True

    user32.EnumWindows(proc(cb), 0)
    return hits[0] if hits else None


def grab(hwnd: int, output: str) -> bool:
    rect = wintypes.RECT()
    user32.GetWindowRect(hwnd, ctypes.byref(rect))
    w, h = rect.right - rect.left, rect.bottom - rect.top
    if w <= 0 or h <= 0:
        return False
    screen = user32.GetDC(None)
    mem = gdi32.CreateCompatibleDC(screen)
    bmp = gdi32.CreateCompatibleBitmap(screen, w, h)
    gdi32.SelectObject(mem, bmp)
    ok = user32.PrintWindow(hwnd, mem, PW_RENDERFULLCONTENT)
    if not ok:
        ok = user32.PrintWindow(hwnd, mem, 0)
    info = BITMAPINFO()
    info.bmiHeader.biSize = ctypes.sizeof(BITMAPINFOHEADER)
    info.bmiHeader.biWidth = w
    info.bmiHeader.biHeight = -h
    info.bmiHeader.biPlanes = 1
    info.bmiHeader.biBitCount = 32
    info.bmiHeader.biCompression = 0
    buf = ctypes.create_string_buffer(w * h * 4)
    got = gdi32.GetDIBits(mem, bmp, 0, h, buf, ctypes.byref(info), DIB_RGB_COLORS)
    gdi32.DeleteObject(bmp)
    gdi32.DeleteDC(mem)
    user32.ReleaseDC(None, screen)
    if not got:
        return False
    write_png(output, w, h, buf.raw)
    return True


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("output")
    ap.add_argument("--title", default=TITLES[0])
    ap.add_argument("--media", default="")
    ap.add_argument("--data-dir", default=r"D:\vfm-data")
    ap.add_argument("--extra", action="append", default=[])
    ap.add_argument("--wait", type=float, default=8.0)
    ap.add_argument("--no-launch", action="store_true")
    ap.add_argument("--key", default="", help="send a key (for example F) before capture")
    args = ap.parse_args()
    try:
        user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
    except Exception:
        user32.SetProcessDpiAware()
    proc = None
    if not args.no_launch:
        env = dict(os.environ)
        env["LIBVLC_PATH"] = LIBVLC
        cmd = [APP, "--no-single-instance", "--data-dir", args.data_dir]
        if args.media:
            cmd.append(args.media)
        cmd += list(args.extra)
        proc = subprocess.Popen(cmd, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        time.sleep(args.wait)
    try:
        for _ in range(20):
            hwnd = find_window((args.title,) if args.title else TITLES)
            if hwnd is not None:
                user32.ShowWindow(hwnd, 9)
                user32.SetForegroundWindow(hwnd)
                if args.key:
                    vk = ord(args.key.upper())
                    user32.keybd_event(vk, 0, 0, 0)
                    user32.keybd_event(vk, 0, 2, 0)
                    time.sleep(1.0)
                user32.SetCursorPos(1918, 1078)
                time.sleep(0.6)
                if grab(hwnd, args.output):
                    print(f"captured {args.title} -> {args.output}")
                    return 0
            time.sleep(0.5)
        return 1
    finally:
        if proc is not None:
            proc.terminate()


if __name__ == "__main__":
    sys.exit(main())
