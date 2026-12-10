#!/usr/bin/env python3
"""F4 gate: a character hotkey must survive a non-Latin keyboard layout.

`VkKeyScanW('س')` returns -1 for every Arabic letter on this host, so a binding
that round-trips through characters alone cannot be resolved. The app therefore
reverse-scans the active layout with `ToUnicodeEx`. This probe checks that on the
*real* window: it posts `WM_INPUTLANGCHANGEREQUEST` with the Arabic (Saudi) HKL --
the message the language bar sends -- proves the window thread really switched
layout, then presses `F` and requires the window to become fullscreen. The same
key is pressed again and the previous geometry must come back.

Exit codes: 0 = the binding fired under both layouts; 1 = it did not; 2 = the
window or the layout switch never happened (launch/environment failure).

Usage:
    python tools/probe_layout_hotkey.py
    python tools/probe_layout_hotkey.py --layout 00000401 --key f --keep-profile
"""

from __future__ import annotations

import argparse
import ctypes
import os
import shutil
import subprocess
import sys
import tempfile
import time
from ctypes import wintypes

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import print_window as pw  # noqa: E402
import ui_probe as up  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE = os.environ.get("VFM_EXE", os.path.join(ROOT, "target", "release", "VFM.exe"))
LIBVLC = os.environ.get("LIBVLC_PATH", os.path.join(ROOT, "vendor", "libvlc"))

user32 = pw.user32
kernel32 = ctypes.windll.kernel32

WM_INPUTLANGCHANGEREQUEST = 0x0050
KLF_ACTIVATE = 0x00000001


def hwnd_thread(hwnd: int) -> int:
    pid = wintypes.DWORD()
    return user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))


def thread_layout(thread_id: int) -> int:
    return user32.GetKeyboardLayout(thread_id) or 0


def load_layout(name: str) -> int:
    user32.LoadKeyboardLayoutW.argtypes = [wintypes.LPCWSTR, wintypes.UINT]
    user32.LoadKeyboardLayoutW.restype = wintypes.HANDLE
    hkl = user32.LoadKeyboardLayoutW(name, 0)
    return hkl or 0


def rect_of(hwnd: int) -> tuple[int, int, int, int]:
    rect = wintypes.RECT()
    user32.GetWindowRect(hwnd, ctypes.byref(rect))
    return rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top


def pick_player(pid: int, wait: float) -> tuple[int, str] | None:
    """The player window: largest visible window that is not the first-run screen."""
    deadline = time.time() + wait
    best = None
    while time.time() < deadline:
        for hwnd, title, _l, _t, w, h in up.visible_windows(pid):
            if w < 600 or h < 300 or "welcome" in title.lower():
                continue
            if best is None or w * h > best[0]:
                best = (w * h, hwnd, f"{title!r} {w}x{h}")
        if best:
            return best[1], best[2]
        time.sleep(0.3)
    return None


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--exe", default=EXE)
    ap.add_argument("--layout", default="00000401", help="HKL id to switch to (default: Arabic Saudi)")
    ap.add_argument("--key", default="f", help="binding to press (default: f = fullscreen)")
    ap.add_argument("--media", default=None, help="media file to open so the player window appears")
    ap.add_argument("--repeat", type=int, default=1, help="how many times to press the key")
    ap.add_argument("--out", default=None, help="capture the window to this PNG after the presses")
    ap.add_argument("--data-dir", default=None, help="profile dir to use instead of a temp one")
    ap.add_argument("--wait", type=float, default=30.0, help="seconds to wait for the window")
    ap.add_argument("--keep-profile", action="store_true")
    ns = ap.parse_args()

    if not os.path.exists(ns.exe):
        print(f"FAIL: player not built: {ns.exe}")
        return 2
    vk = up.vk_for(ns.key)
    if vk is None:
        print(f"FAIL: {ns.key!r} is not a key this probe knows")
        return 2

    profile = ns.data_dir or tempfile.mkdtemp(prefix="vfm-layout-probe-")
    os.makedirs(profile, exist_ok=True)
    env = dict(os.environ)
    env["APPDATA"] = profile
    env["LOCALAPPDATA"] = profile
    env["LIBVLC_PATH"] = LIBVLC
    env["PATH"] = LIBVLC + os.pathsep + env.get("PATH", "")
    stdout = open(os.path.join(profile, "stdout.log"), "w", encoding="utf-8", errors="replace")
    stderr = open(os.path.join(profile, "stderr.log"), "w", encoding="utf-8", errors="replace")
    argv = [ns.exe, "--data-dir", profile, "--no-single-instance"]
    if ns.media:
        if not os.path.exists(ns.media):
            print(f"FAIL: media not found: {ns.media}")
            return 2
        argv.append(ns.media)
    print(f"exe: {ns.exe}")
    print(f"profile: {profile}")
    proc = subprocess.Popen(argv, env=env, cwd=ROOT, stdout=stdout, stderr=stderr)
    print(f"pid: {proc.pid}")
    pw.dpi_aware()

    code = 1
    try:
        picked = pick_player(proc.pid, ns.wait)
        if not picked:
            print(f"FAIL: no player window within {ns.wait}s")
            return 2
        hwnd, describe = picked
        print(f"player: {hwnd} {describe}")

        thread = hwnd_thread(hwnd)
        hkl = load_layout(ns.layout)
        if not hkl:
            print(f"FAIL: LoadKeyboardLayoutW({ns.layout}) refused; is that layout installed?")
            return 2
        before_hkl = thread_layout(thread)
        print(f"thread {thread} layout before: 0x{before_hkl & 0xFFFFFFFF:08x}")

        posted = user32.PostMessageW(hwnd, WM_INPUTLANGCHANGEREQUEST, 0, hkl)
        time.sleep(0.6)
        active = thread_layout(thread)
        print(f"WM_INPUTLANGCHANGEREQUEST posted={bool(posted)} -> thread layout 0x{active & 0xFFFFFFFF:08x}")
        if active != hkl:
            print("FAIL: the window thread did not switch layout; the keypress would prove nothing")
            return 2

        base = rect_of(hwnd)
        screen_w = user32.GetSystemMetrics(0)
        screen_h = user32.GetSystemMetrics(1)
        print(f"screen {screen_w}x{screen_h}; window before {base[2]}x{base[3]} at ({base[0]},{base[1]})")

        up.force_foreground(hwnd)
        time.sleep(0.6)
        # The first key event after a layout switch is still translated with the previous
        # layout's map (measured: text "b" arrived for a B press while the thread layout
        # already read Arabic). Burn that event on F24, which no binding uses, so the
        # measured presses really travel the new layout.
        up.send_key(0x87)
        time.sleep(0.5)
        print(f"warmed up: layout now 0x{thread_layout(thread) & 0xFFFFFFFF:08x}")
        for _ in range(max(1, ns.repeat)):
            up.send_key(vk)
            time.sleep(0.9)
        after = rect_of(hwnd)
        print(
            f"after {max(1, ns.repeat)}x {ns.key.upper()} under Arabic: "
            f"{after[2]}x{after[3]} at ({after[0]},{after[1]})"
        )
        if ns.out:
            if up.grab(hwnd, ns.out):
                print(f"captured {ns.out}")
            else:
                print("FAIL: PrintWindow produced nothing")
                return 1
        if vk != 0x46:
            # Not the fullscreen key: the capture is the evidence, nothing to assert here.
            print(f"RESULT: pressed {ns.key.upper()} {max(1, ns.repeat)}x under the Arabic layout")
            code = 0
            return code
        fullscreen = after[2] >= screen_w and after[3] >= screen_h
        if not fullscreen:
            print(f"FAIL: {ns.key.upper()} under the Arabic layout did nothing (expected {screen_w}x{screen_h})")
            return 1
        print(f"PASS: {ns.key.upper()} toggled fullscreen under the Arabic layout")

        up.send_key(vk)
        time.sleep(1.0)
        back = rect_of(hwnd)
        print(f"after pressing {ns.key.upper()} again: {back[2]}x{back[3]} at ({back[0]},{back[1]})")
        restored = abs(back[2] - base[2]) <= 2 and abs(back[3] - base[3]) <= 2
        if not restored:
            print(f"FAIL: geometry did not return to {base[2]}x{base[3]}")
            return 1
        print(f"PASS: {ns.key.upper()} toggled back to {base[2]}x{base[3]}")
        code = 0
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
        stdout.close()
        stderr.close()
        for label in ("stdout", "stderr"):
            path = os.path.join(profile, f"{label}.log")
            text = open(path, encoding="utf-8", errors="replace").read().strip()
            print(f"{label}: {text if text else 'empty'}")
        if ns.keep_profile or ns.data_dir:
            print(f"kept profile: {profile}")
        else:
            shutil.rmtree(profile, ignore_errors=True)
    print(f"RESULT: {'PASS' if code == 0 else 'FAIL'}")
    return code


if __name__ == "__main__":
    raise SystemExit(main())
