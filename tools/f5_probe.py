#!/usr/bin/env python3
"""F5 gate: the embedded library panel, proven on pixels at a fixed window size.

The phase-1 plan asks for a pixel/latency proof of the in-player panel: open it,
search in it, sort it, and step back/forward through it, on a fixed-size window.
Reasoning about the `.slint` layout is not a proof -- the prior audit already
recorded one wrong claim from it ("search filters" was test-only because the
harness could not type into a TextInput). This probe drives the real binary with
real input and measures the window's pixels.

Layout, all in logical px (the window is set to 1280x720 logical; the screen's
scale factor is applied): rail 50, panel 720, sidebar 220, topbar 40, toolbar
row 40..92. The click points below are derived from those tokens, not guessed.

Usage (seed the profile first with tools/f5_seed.py):
    python tools/f5_seed.py --profile D:\\vfm-tmp\\f5\\profile D:\\vfm-tmp\\f5\\media\\alpha.mp4
    VFM_EXE=... python tools/f5_probe.py --profile D:\\vfm-tmp\\f5\\profile --media D:\\vfm-tmp\\f5\\media\\alpha.mp4

Exit codes: 0 = every check passed; 1 = a check failed; 2 = launch/environment
failure (no window, no media, no seeded rows).
"""

from __future__ import annotations

import argparse
import ctypes
import json
import math
import os
import subprocess
import sys
import time
from ctypes import wintypes

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import print_window as pw  # noqa: E402
import ui_probe as up  # noqa: E402
import numpy as np  # noqa: E402
from PIL import Image  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE = os.environ.get("VFM_EXE", os.path.join(ROOT, "target", "release", "VFM.exe"))
LIBVLC = os.environ.get("VFM_LIBVLC", os.path.join(ROOT, "vendor", "libvlc"))
WM_CLOSE = 0x0010
SWP_NOZORDER = 0x0004
SRCCOPY = 0x00CC0020

pw.dpi_aware()
user32 = up.user32
gdi = pw.gdi32

# ---- logical geometry (theme tokens: rail 50, panel 720, sidebar 220, topbar 40) ----
RAIL_W, PANEL_W, SIDEBAR_W, TOPBAR_H = 50, 720, 220, 40
RAIL_HOME = (25, 31)          # rail row 0 centre: padding 8 + row 46 / 2
PANEL_CLOSE = (RAIL_W + PANEL_W - 8 - 18, TOPBAR_H // 2)
TOOLBAR_Y = 56                # inside both the 28-high buttons and the 36-high fields
BACK = (RAIL_W + SIDEBAR_W + 12 + 14, TOOLBAR_Y)
FORWARD = (BACK[0] + 36, TOOLBAR_Y)
SORT = (BACK[0] + 36 + 8 + 36 + 8 + 48, TOOLBAR_Y)
SEARCH = (RAIL_W + PANEL_W - 12 - (5 * 28 + 4 * 8) - 8 - 48, TOOLBAR_Y)
SIDEBAR_X = RAIL_W + SIDEBAR_W // 2
SIDEBAR_MUSIC_Y = TOPBAR_H + 8 + 44 + 4 + 2 * 40 + 18
ROW_BOX_X = (320, 720)        # ink probes for the list rows, logical x
ROW_BOX_Y0, ROW_BOX_STEP, ROW_BOX_H = 96, 48, 44
POPUP_LEFT = RAIL_W + SIDEBAR_W + 12 + 28 + 8 + 28 + 8   # dropdown left
POPUP_TOP = TOPBAR_H + 36 + 4                            # dropdown height + space-1
OPTION_H = 40


class Probe:
    def __init__(self, ns) -> None:
        self.ns = ns
        self.scale = 1.0
        self.ox, self.oy = 60, 40
        self.ww = self.wh = 0
        self.proc = None
        self.hwnd = None
        self.report: dict = {}
        self.failures: list[str] = []

    # ---- screen-space helpers -------------------------------------------------
    def sx(self, x: float) -> int:
        return self.ox + int(round(x * self.scale))

    def sy(self, y: float) -> int:
        return self.oy + int(round(y * self.scale))

    def grab(self):
        screen = user32.GetDC(0)
        mem = gdi.CreateCompatibleDC(screen)
        bmp = gdi.CreateCompatibleBitmap(screen, self.ww, self.wh)
        gdi.SelectObject(mem, bmp)
        gdi.BitBlt(mem, 0, 0, self.ww, self.wh, screen, self.ox, self.oy, SRCCOPY)
        info = pw.BITMAPINFO()
        info.bmiHeader.biSize = ctypes.sizeof(pw.BITMAPINFOHEADER)
        info.bmiHeader.biWidth = self.ww
        info.bmiHeader.biHeight = -self.wh
        info.bmiHeader.biPlanes = 1
        info.bmiHeader.biBitCount = 32
        info.bmiHeader.biCompression = pw.BI_RGB
        buf = ctypes.create_string_buffer(self.ww * 4 * self.wh)
        got = gdi.GetDIBits(mem, bmp, 0, self.wh, buf, ctypes.byref(info), pw.DIB_RGB_COLORS)
        img = Image.frombuffer("RGBA", (self.ww, self.wh), buf.raw, "raw", "BGRA", 0, 1)
        gdi.DeleteObject(bmp)
        gdi.DeleteDC(mem)
        user32.ReleaseDC(0, screen)
        if not got:
            raise RuntimeError("GetDIBits produced nothing")
        return np.asarray(img.convert("RGB")).astype(int)

    def grab_rect(self, x0: int, y0: int, x1: int, y1: int):
        """Screen BitBlt of one window-local rect: a few ms, for latency polling."""
        w, h = x1 - x0, y1 - y0
        screen = user32.GetDC(0)
        mem = gdi.CreateCompatibleDC(screen)
        bmp = gdi.CreateCompatibleBitmap(screen, w, h)
        gdi.SelectObject(mem, bmp)
        gdi.BitBlt(mem, 0, 0, w, h, screen, self.ox + x0, self.oy + y0, SRCCOPY)
        info = pw.BITMAPINFO()
        info.bmiHeader.biSize = ctypes.sizeof(pw.BITMAPINFOHEADER)
        info.bmiHeader.biWidth = w
        info.bmiHeader.biHeight = -h
        info.bmiHeader.biPlanes = 1
        info.bmiHeader.biBitCount = 32
        info.bmiHeader.biCompression = pw.BI_RGB
        buf = ctypes.create_string_buffer(w * 4 * h)
        got = gdi.GetDIBits(mem, bmp, 0, h, buf, ctypes.byref(info), pw.DIB_RGB_COLORS)
        img = Image.frombuffer("RGBA", (w, h), buf.raw, "raw", "BGRA", 0, 1)
        gdi.DeleteObject(bmp)
        gdi.DeleteDC(mem)
        user32.ReleaseDC(0, screen)
        if not got:
            raise RuntimeError("GetDIBits produced nothing")
        return np.asarray(img.convert("RGB")).astype(int)

    @staticmethod
    def crop_ink(img) -> int:
        crop = img.reshape(-1, 3)
        colours, counts = np.unique(crop, axis=0, return_counts=True)
        bg = colours[counts.argmax()]
        return int((np.abs(crop - bg).max(axis=1) > 12).sum())

    def save(self, name: str, img=None):
        img = self.grab() if img is None else img
        Image.fromarray(img.astype(np.uint8)).save(os.path.join(self.ns.out, name))
        return img

    def move(self, x: float, y: float) -> None:
        sw, sh = user32.GetSystemMetrics(0), user32.GetSystemMetrics(1)
        inp = up.INPUT(type=0)
        inp.u.mi = up.MOUSEINPUT(int(self.sx(x) * 65535 / sw), int(self.sy(y) * 65535 / sh),
                                 0, up.MOUSE_MOVE | up.MOUSE_ABSOLUTE, 0, None)
        user32.SendInput(1, ctypes.byref(inp), up.INPUT_SIZE)
        time.sleep(0.10)

    def click(self, x: float, y: float) -> float:
        """Move, click, return the timestamp of the button-up (the input instant)."""
        self.move(x, y)
        for flag in (up.MOUSE_DOWN, up.MOUSE_UP):
            inp = up.INPUT(type=0)
            inp.u.mi = up.MOUSEINPUT(0, 0, 0, flag, 0, None)
            user32.SendInput(1, ctypes.byref(inp), up.INPUT_SIZE)
            time.sleep(0.01)
        return time.perf_counter()

    def key(self, vk: int, flags: int = 0, gap: float = 0.05) -> float:
        scan = user32.MapVirtualKeyW(vk, 0)
        inp = up.INPUT(type=1)
        inp.u.ki = up.KEYBDINPUT(vk, scan, flags, 0, None)
        user32.SendInput(1, ctypes.byref(inp), up.INPUT_SIZE)
        time.sleep(gap)
        return time.perf_counter()

    def combo(self, mod: int, letter: str) -> None:
        self.key(mod)
        self.key(ord(letter.upper()))
        self.key(ord(letter.upper()), 2)
        self.key(mod, 2)

    def ensure_english_layout(self) -> bool:
        """The search proof types Latin text, so the window thread must be on a Latin layout.

        The session's input language is machine state (the F4 work switches layouts, and a
        fresh process can inherit either one). WM_INPUTLANGCHANGEREQUEST is what the language
        bar sends; the switch is verified, and one warm-up key is burned because the first
        event after a switch is still translated with the previous layout's map (F4, measured).
        """
        user32.LoadKeyboardLayoutW.argtypes = [wintypes.LPCWSTR, wintypes.UINT]
        user32.LoadKeyboardLayoutW.restype = ctypes.c_void_p
        hkl = user32.LoadKeyboardLayoutW("00000409", 0)
        if not hkl:
            return False
        for _ in range(3):
            user32.PostMessageW(self.hwnd, 0x0050, 0, hkl)  # WM_INPUTLANGCHANGEREQUEST
            time.sleep(0.2)
            tid = user32.GetWindowThreadProcessId(self.hwnd, None)
            if (user32.GetKeyboardLayout(tid) or 0) & 0xFFFF == 0x0409:
                self.key(0x87)  # F24: burn the transition event
                time.sleep(0.2)
                return True
        return False

    def ensure_paused(self) -> bool:
        """Space toggles play/pause; prove the frame is static before pixel comparisons.

        The probe may launch with playback already running or already stopped, and a
        synthetic key can be lost while the window is still settling. Two frames of the
        video area are compared, and Space is retried until they match.
        """
        box = (int(800 * self.scale), int(120 * self.scale),
               int(1240 * self.scale), int(640 * self.scale))
        for _ in range(4):
            up.force_foreground(self.hwnd)
            a = self.grab()
            time.sleep(0.35)
            b = self.grab()
            if self.diff(a, b, box) < 150:
                return True
            self.key(0x20)
            time.sleep(1.2)  # let the play/pause OSD fade before sampling again
        return False

    # ---- measurements ---------------------------------------------------------
    def diff(self, a, b, box=None) -> int:
        if a is None or b is None or a.shape != b.shape:
            return -1
        if box:
            x0, y0, x1, y1 = box
            a, b = a[y0:y1, x0:x1], b[y0:y1, x0:x1]
        return int((np.abs(a - b).max(axis=2) > 8).sum())

    def ink(self, img, row: int) -> int:
        x0, x1 = (int(v * self.scale) for v in ROW_BOX_X)
        y0 = int((ROW_BOX_Y0 + ROW_BOX_STEP * row) * self.scale)
        crop = img[y0:y0 + int(ROW_BOX_H * self.scale), x0:x1].reshape(-1, 3)
        colours, counts = np.unique(crop, axis=0, return_counts=True)
        bg = colours[counts.argmax()]
        return int((np.abs(crop - bg).max(axis=1) > 12).sum())

    def accent_px(self, img) -> int:
        """Accent pixels around the search field: the 2 px focus ring is the caret's proof."""
        box = (int(476 * self.scale), int(36 * self.scale),
               int(584 * self.scale), int(80 * self.scale))
        x0, y0, x1, y1 = box
        crop = img[y0:y1, x0:x1]
        return int((np.abs(crop - np.array([211, 121, 24])).max(axis=2) <= 24).sum())

    def timed(self, name, x, y, box, before, shot):
        t_up = self.click(x, y)
        # the clock starts at button-up: click() sleeps through the pointer move
        first = settle = None
        prev = None
        stable = 0
        cur = None
        while time.perf_counter() - t_up < 2.0:
            cur = self.grab()
            d = self.diff(before, cur, box)
            if first is None and d > 150:
                first = (time.perf_counter() - t_up) * 1000
            if prev is not None:
                if self.diff(prev, cur, box) < 40:
                    stable += 1
                    if stable >= 2:
                        settle = (time.perf_counter() - t_up) * 1000
                        break
                else:
                    stable = 0
            prev = cur
        # Park the pointer before the evidence frame: a hovered control is a different
        # picture, and the comparisons below require the same pointer state on both sides.
        self.move(960, 300)
        time.sleep(0.15)
        cur = self.grab()
        self.save(shot, cur)
        entry = {"first_ms": None if first is None else round(first),
                 "settle_ms": None if settle is None else round(settle),
                 "diff": self.diff(before, cur, box)}
        self.report[name] = entry
        print(f"  {name:26s} first={entry['first_ms']}ms settle={entry['settle_ms']}ms "
              f"diff={entry['diff']}")
        return cur

    def check(self, name: str, ok: bool, detail: str = "") -> None:
        print(f"  {'PASS' if ok else 'FAIL'} {name}" + (f"  [{detail}]" if detail else ""))
        self.report.setdefault("checks", {})[name] = {"ok": bool(ok), "detail": detail}
        if not ok:
            self.failures.append(name)

    # ---- lifecycle ------------------------------------------------------------
    def launch(self) -> None:
        env = dict(os.environ, LIBVLC_PATH=LIBVLC,
                   PATH=LIBVLC + os.pathsep + os.environ.get("PATH", ""),
                   APPDATA=self.ns.profile, LOCALAPPDATA=self.ns.profile)
        self.proc = subprocess.Popen(
            [self.ns.exe, "--data-dir", self.ns.profile, "--no-single-instance", self.ns.media],
            env=env, cwd=ROOT, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        deadline = time.time() + 40
        while time.time() < deadline and self.hwnd is None:
            for hwnd, title, _l, _t, w, h in up.visible_windows(self.proc.pid):
                if w >= 600 and h >= 400 and "welcome" not in title.lower():
                    self.hwnd = hwnd
            if self.hwnd is None:
                time.sleep(0.3)
        if self.hwnd is None:
            raise SystemExit("FAIL: no player window within 40 s")
        for hwnd, title, _l, _t, _w, _h in up.visible_windows(self.proc.pid):
            if "welcome" in title.lower():
                user32.PostMessageW(hwnd, WM_CLOSE, 0, 0)
        time.sleep(0.8)
        # 1280x720 logical at the monitor scale; place it at a fixed spot.
        self.scale = user32.GetDpiForWindow(self.hwnd) / 96.0 if hasattr(user32, "GetDpiForWindow") else 1.0
        self.ww = int(round(1280 * self.scale))
        self.wh = int(round(720 * self.scale))
        user32.SetWindowPos(self.hwnd, 0, self.ox, self.oy, self.ww, self.wh, SWP_NOZORDER)
        up.force_foreground(self.hwnd)
        time.sleep(0.4)
        self.key(0x87)  # F24 warm-up: the first event after activation can be eaten
        time.sleep(0.4)

    def settings_sort(self) -> str:
        path = os.path.join(self.ns.profile, "settings.toml")
        for line in open(path, encoding="utf-8"):
            if line.startswith("library_sort"):
                return line.split("=", 1)[1].strip().strip('"')
        return "?"

    def run(self) -> int:
        os.makedirs(self.ns.out, exist_ok=True)
        self.launch()
        rect = wintypes.RECT()
        user32.GetWindowRect(self.hwnd, ctypes.byref(rect))
        print(f"window {rect.right - rect.left}x{rect.bottom - rect.top} at "
              f"({rect.left},{rect.top}), scale {self.scale:.2f}")
        self.check("window is 1280x720 logical",
                   abs((rect.right - rect.left) - self.ww) <= 2 and
                   abs((rect.bottom - rect.top) - self.wh) <= 2,
                   f"{rect.right - rect.left}x{rect.bottom - rect.top}")

        # The bottom 100 px (player bar) is excluded from every exact comparison: OS
        # notifications (this host shows an Arabic battery-saver toast) composite over the
        # window there, and the F5 claims are about the panel above it. The top 40 logical px
        # are the player's own title bar, which auto-hides while watching; the panel's top bar
        # is checked separately by its colour. The left edge is ceiled because the rail is
        # 62.5 physical px wide at 125%: column 62 still belongs to the rail.
        left = math.ceil(RAIL_W * self.scale)
        right = int((RAIL_W + PANEL_W) * self.scale)
        panel = (left, int(40 * self.scale), right, int(640 * self.scale))
        list_box = (left, int(92 * self.scale), right, int(640 * self.scale))
        if not self.ensure_paused():
            print("FAIL: playback never became static; pixel comparisons need a still frame")
            return 2
        if not self.ensure_english_layout():
            print("FAIL: could not put the window on the US layout for the typed search")
            return 2
        closed = self.save("00-closed.png")
        print("-- open / close / reopen")

        opened = self.timed("open-rail-home", RAIL_HOME[0], RAIL_HOME[1], panel, closed, "01-open.png")
        self.check("open changes the panel region", self.diff(closed, opened, panel) > 500_000,
                   f"{self.diff(closed, opened, panel)} px")
        topbar = [int(v) for v in opened[5, int((RAIL_W + 100) * self.scale)]]
        self.check("panel top bar is bg-elevated", topbar == [27, 27, 27], str(topbar))
        edge_x = int((RAIL_W + PANEL_W) * self.scale)
        edge = [int(v) for v in opened[int(60 * self.scale), edge_x - 4]]
        beyond = [int(v) for v in opened[int(60 * self.scale), edge_x + 4]]
        self.check("panel ends at rail+720 logical", edge == [14, 14, 14] and beyond != [14, 14, 14],
                   f"inside={edge} outside={beyond}")

        closed2 = self.timed("close-panel-button", PANEL_CLOSE[0], PANEL_CLOSE[1], panel,
                             opened, "02-close.png")
        self.check("close restores the video exactly", self.diff(closed, closed2, panel) == 0,
                   f"{self.diff(closed, closed2, panel)} px")
        reopened = self.timed("reopen-rail-home", RAIL_HOME[0], RAIL_HOME[1], panel,
                              closed2, "03-reopen.png")
        self.check("reopen is pixel-identical", self.diff(opened, reopened, panel) == 0,
                   f"{self.diff(opened, reopened, panel)} px")

        print("-- Ctrl+F on a closed panel")
        self.click(PANEL_CLOSE[0], PANEL_CLOSE[1])  # close again; the shortcut must reopen it
        time.sleep(0.6)
        closed3 = self.grab()
        self.combo(0x11, "F")
        time.sleep(0.8)
        shortcut = self.grab()
        self.save("04-ctrl-f.png", shortcut)
        self.check("Ctrl+F opens the panel",
                   self.diff(closed3, shortcut, panel) > 500_000,
                   f"{self.diff(closed3, shortcut, panel)} px")
        focus_px = self.accent_px(shortcut)
        self.check("Ctrl+F puts the caret in search", focus_px > 200, f"{focus_px} accent px")
        rows_before = [self.ink(shortcut, i) for i in range(3)]
        for ch in "alp":
            self.key(ord(ch.upper()), 0, 0.10)
        time.sleep(0.5)
        typed = self.grab()
        self.save("05-ctrl-f-alp.png", typed)
        rows_alp = [self.ink(typed, i) for i in range(3)]
        self.check("typing after Ctrl+F filters the list",
                   rows_alp[0] > 200 and rows_alp[1] == 0,
                   f"rows {rows_before} -> {rows_alp}")
        for _ in range(5):
            self.key(0x08, 0, 0.06)
        time.sleep(0.4)

        print("-- search by mouse")
        self.click(SEARCH[0], SEARCH[1])
        time.sleep(0.4)
        focused = self.save("06-search-focus.png")
        focus_px = self.accent_px(focused)
        self.check("click focuses the search field", focus_px > 200, f"{focus_px} accent px")
        rows_before = [self.ink(focused, i) for i in range(3)]
        # "a" still matches both rows ("alpha", "beta"); the second letter is the one that
        # must remove beta, so the filter latency is measured from that key-up.
        self.key(ord("A"), 0, 0.15)
        row2 = (int(320 * self.scale), int(144 * self.scale),
                int(720 * self.scale), int(188 * self.scale))
        t = self.key(ord("L"), 0, 0.0)
        first = None
        while time.perf_counter() - t < 1.5:
            if self.crop_ink(self.grab_rect(*row2)) < 20:
                first = (time.perf_counter() - t) * 1000
                break
        self.report["search_filter_ms"] = None if first is None else round(first)
        print(f"  search filters in {self.report['search_filter_ms']}ms "
              f"(keystroke-up to the row disappearing)")
        self.key(ord("P"), 0, 0.10)
        time.sleep(0.5)
        filtered = self.save("07-search-alp.png")
        rows_alp = [self.ink(filtered, i) for i in range(3)]
        self.check("search filters to the matching row",
                   rows_alp[0] > 200 and rows_alp[1] == 0,
                   f"rows {rows_before} -> {rows_alp}")
        for ch in "zzz":
            self.key(ord(ch.upper()), 0, 0.10)
        time.sleep(0.5)
        empty = self.save("08-search-none.png")
        rows_none = [self.ink(empty, i) for i in range(3)]
        self.check("no match empties the list", rows_none == [0, 0, 0], str(rows_none))
        for _ in range(6):
            self.key(0x08, 0, 0.06)
        time.sleep(0.5)
        cleared = self.save("09-search-cleared.png")
        self.check("clearing restores the exact list",
                   self.diff(focused, cleared, list_box) == 0,
                   f"{self.diff(focused, cleared, list_box)} px")

        print("-- sort")
        before_sort = self.grab()
        sort_before = self.settings_sort()
        popup_box = (int(POPUP_LEFT * self.scale), int(POPUP_TOP * self.scale),
                     int((POPUP_LEFT + 220) * self.scale),
                     int((POPUP_TOP + OPTION_H * 10 + 8) * self.scale))
        self.click(SORT[0], SORT[1])
        time.sleep(0.7)
        popup = self.save("10-sort-popup.png")
        popup_px = self.diff(before_sort, popup, popup_box)
        self.check("sort opens a menu below the control", popup_px > 50_000, f"{popup_px} px")
        # option 1 = Name Z-A (the option order is fixed, independent of language)
        self.click(POPUP_LEFT + 110, POPUP_TOP + 4 + OPTION_H + OPTION_H // 2)
        time.sleep(0.8)
        after_sort = self.save("11-sort-name-desc.png")
        desc = self.settings_sort()
        self.check("picking option 1 writes name_desc", desc == "name_desc", desc)
        label = self.diff(before_sort, after_sort,
                          (int((POPUP_LEFT) * self.scale), int(40 * self.scale),
                           int((POPUP_LEFT + 100) * self.scale), int(80 * self.scale)))
        self.check("the list reorders and the label changes",
                   self.diff(before_sort, after_sort) > 10_000 and label > 50,
                   f"list diff {self.diff(before_sort, after_sort)} px, label {label} px")
        # restore Name A-Z (option 0)
        self.click(SORT[0], SORT[1])
        time.sleep(0.6)
        self.click(POPUP_LEFT + 110, POPUP_TOP + 4 + OPTION_H // 2)
        time.sleep(0.7)
        restored = self.settings_sort()
        self.check("sort restores name_asc", restored == "name_asc", restored)
        # the same menu by keyboard: the click left the dropdown focused
        self.key(0x20)  # Space opens
        time.sleep(0.5)
        self.key(0x28)  # Down -> option 1
        time.sleep(0.15)
        self.key(0x0D)  # Enter selects
        time.sleep(0.7)
        desc2 = self.settings_sort()
        self.check("keyboard Space/Down/Enter selects option 1", desc2 == "name_desc", desc2)
        self.key(0x20)
        time.sleep(0.5)
        self.key(0x26)  # Up -> option 0
        time.sleep(0.15)
        self.key(0x0D)
        time.sleep(0.7)
        asc2 = self.settings_sort()
        self.check("keyboard Space/Up/Enter restores option 0", asc2 == "name_asc", asc2)

        print("-- back / forward")
        content = list_box
        self.move(960, 300)  # park the pointer: hover backgrounds are real pixels too
        home = self.save("12-home.png")
        music = self.timed("sidebar-music", SIDEBAR_X, SIDEBAR_MUSIC_Y, content, home, "13-music.png")
        self.check("sidebar Music shows an empty list",
                   self.diff(home, music, content) > 10_000, f"{self.diff(home, music, content)} px")
        back = self.timed("back-arrow", BACK[0], BACK[1], content, music, "14-back.png")
        self.check("Back restores Home pixel-identically",
                   self.diff(home, back, content) == 0, f"{self.diff(home, back, content)} px")
        self.check("Back leaves Forward enabled",
                   self.diff(home, back) > 0, f"toolbar diff {self.diff(home, back)} px")
        fwd = self.timed("forward-arrow", FORWARD[0], FORWARD[1], content, back, "15-forward.png")
        self.check("Forward returns to Music pixel-identically",
                   self.diff(music, fwd, content) == 0, f"{self.diff(music, fwd, content)} px")

        with open(os.path.join(self.ns.out, "report.json"), "w", encoding="utf-8") as f:
            json.dump(self.report, f, indent=2)
        print(f"\nreport: {os.path.join(self.ns.out, 'report.json')}")
        if self.failures:
            print("FAILED: " + ", ".join(self.failures))
            return 1
        print("PASS: all F5 checks")
        return 0

    def close(self) -> None:
        if self.proc and self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.proc.kill()


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--exe", default=EXE)
    ap.add_argument("--profile", required=True, help="profile seeded by tools/f5_seed.py")
    ap.add_argument("--media", required=True, help="the media file the profile was seeded with")
    ap.add_argument("--out", default=os.path.join(ROOT, "testdata", "f5-shots"))
    ns = ap.parse_args()
    if not os.path.exists(ns.exe):
        print(f"FAIL: player not built: {ns.exe}")
        return 2
    if not os.path.exists(ns.media):
        print(f"FAIL: media not found: {ns.media}")
        return 2
    probe = Probe(ns)
    try:
        return probe.run()
    finally:
        probe.close()


if __name__ == "__main__":
    raise SystemExit(main())
