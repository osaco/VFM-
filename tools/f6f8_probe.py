#!/usr/bin/env python3
"""F6/F8: the settings taxonomy and the OpenSubtitles caller, proven by input and pixels.

Two claims are on trial, both inherited from the MAINE audit and never re-measured here:

- F8: three settings categories (Network, Performance, Extensions) were disabled as
  "(Planned)". The unified tree builds the window from `settings_schema::Category::ALL`,
  so the claim to prove is "every category paints a page and takes the selection".
- F6: OpenSubtitles had a full core client and no caller. The unified tree has
  `subs_search.rs`; the claim to prove is "the dialog refuses without a key, and with a key
  it really leaves the process and surfaces the server's answer without blocking the UI".

No API key is required for either proof: an invalid key is enough to make the request fail
at the server, which is the interesting path (the honest error, not the happy one).

With `--key` (or `VFM_OS_API_KEY`) the run instead proves the happy path end to end: a typed
query returns real rows, and clicking one writes a subtitle into `<data-dir>/subtitles` and
reports the load back in the dialog. The key is never printed or written into report.json.

Usage:
    python tools/f6f8_probe.py --profile D:\\vfm-tmp\\f6f8\\profile --out D:\\vfm-bank\\...
    python tools/f6f8_probe.py --key <key> --profile ... --media ... --out ...
"""

from __future__ import annotations

import argparse
import ctypes
import json
import os
import subprocess
import sys
import time
from ctypes import wintypes

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import print_window as pw  # noqa: E402
import ui_probe as up  # noqa: E402

ROOT = up.ROOT
EXE = up.EXE
LIBVLC = up.LIBVLC

user32 = up.user32
gdi32 = pw.gdi32

pw.dpi_aware()  # without this every client rect comes back virtualised at 96 DPI
user32.SendMessageTimeoutW.argtypes = [
    wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM,
    wintypes.UINT, wintypes.UINT, ctypes.POINTER(ctypes.c_size_t),
]
user32.SendMessageTimeoutW.restype = ctypes.c_size_t
user32.PrintWindow.argtypes = [wintypes.HWND, wintypes.HDC, wintypes.UINT]
user32.PrintWindow.restype = wintypes.BOOL
user32.WindowFromPoint.argtypes = [wintypes.POINT]
user32.WindowFromPoint.restype = wintypes.HWND

SRCCOPY = 0x00CC0020
WM_CLOSE = 0x0010
WM_NULL = 0x0000
SMTO_BLOCK = 0x0001
SMTO_ABORTIFHUNG = 0x0002

# ---- settings window (settings.slint) -----------------------------------------------
SETTINGS_W, SETTINGS_H = 980, 700
RAIL_W = 232
# Rail: y=64, padding space-3 (12), outer spacing space-1 (4); a group heading (28) is
# emitted before index 0, 4 and 9, and the heading+row pair is one inner layout (no gap).
CATEGORY_CENTRES = [121, 159, 197, 235, 301, 339, 377, 415, 453, 519, 557, 595, 633]
SETTINGS_SEARCH = (980 - 96 - 210 - 24 + 105, 32)   # centred in the 210-wide field
SETTINGS_CLOSE = (980 - 96 - 24 + 42, 32)

# ---- subtitles dialog (player.slint) ------------------------------------------------
PLAYER_W, PLAYER_H = 1280, 720
CARD_W, CARD_H = 480, 560
CARD_X = (PLAYER_W - CARD_W) // 2          # 400
CARD_Y = (PLAYER_H - CARD_H) // 2          # 80
PAD = 16
# with the key field (no key yet): title 36, field 36, search row 36, status 28
KEY_FIELD = (CARD_X + PAD, CARD_Y + PAD + 36 + 8, CARD_W - 2 * PAD, 36)
SEARCH_ROW_KEY = (CARD_X + PAD, CARD_Y + PAD + 36 + 8 + 36 + 8, CARD_W - 2 * PAD, 36)
STATUS_KEY = (CARD_X + PAD, SEARCH_ROW_KEY[1] + 36 + 8, CARD_W - 2 * PAD, 28)
LIST_KEY = (CARD_X + PAD, STATUS_KEY[1] + 28 + 8, CARD_W - 2 * PAD, CARD_Y + CARD_H - 52 - STATUS_KEY[1] - 36)
# without the key field: search row moves up by 44
SEARCH_ROW = (CARD_X + PAD, CARD_Y + PAD + 36 + 8, CARD_W - 2 * PAD, 36)
STATUS = (CARD_X + PAD, SEARCH_ROW[1] + 36 + 8, CARD_W - 2 * PAD, 28)
LIST = (CARD_X + PAD, STATUS[1] + 28 + 8, CARD_W - 2 * PAD, CARD_Y + CARD_H - 52 - STATUS[1] - 36)
# The search row is [field, stretch][92 px button]; the field is everything left of the gap.
QUERY_FIELD = (SEARCH_ROW[0], SEARCH_ROW[1], SEARCH_ROW[2] - 92 - 8, 36)
FIRST_ROW = (LIST[0] + 120, LIST[1] + 24)          # centre of the first 48 px hit row

ACCENT = (0xD3, 0x79, 0x18)


class Probe:
    def __init__(self, args) -> None:
        self.args = args
        self.proc: subprocess.Popen | None = None
        self.hwnd: int | None = None
        self.scale = 1.0
        self.checks: list[dict] = []
        self.report: dict = {"checks": self.checks, "runs": {}}

    # ---- plumbing ------------------------------------------------------------------
    def check(self, name: str, ok: bool, detail: str) -> bool:
        self.checks.append({"check": name, "ok": bool(ok), "detail": detail})
        print(("PASS " if ok else "FAIL ") + name + " — " + detail)
        return ok

    def park(self) -> None:
        user32.SetCursorPos(1918, 1078)

    def client_rect(self, hwnd: int) -> tuple[int, int, int, int]:
        rect = wintypes.RECT()
        user32.GetClientRect(hwnd, ctypes.byref(rect))
        point = wintypes.POINT(0, 0)
        user32.ClientToScreen(hwnd, ctypes.byref(point))
        return point.x, point.y, rect.right, rect.bottom

    def grab(self) -> "object":
        from PIL import Image

        # PrintWindow asks the window to render itself, so the measurement survives a
        # browser or terminal that the user brings to the front mid-run. A screen BitBlt
        # is the fallback; it captures whatever is on top, which is why it is only second.
        #
        # PrintWindow renders from the *window* origin, caption included. A client-sized
        # bitmap therefore kept the native title bar at the top and cut the bottom off,
        # sliding every probe coordinate down by 29 logical px — the settings rail, its
        # accent and the subtitles status line were all measured 36 physical px too low,
        # and the F8/F6 checks read zero change from frames that plainly changed. The
        # bitmap is window-sized and the client area is cropped back out (offset 0 when
        # the window has no caption, i.e. on the BitBlt fallback).
        x, y, w, h = self.client_rect(self.hwnd)
        window = wintypes.RECT()
        user32.GetWindowRect(self.hwnd, ctypes.byref(window))
        win_w, win_h = window.right - window.left, window.bottom - window.top
        screen = user32.GetDC(None)
        memory = gdi32.CreateCompatibleDC(screen)
        bitmap = gdi32.CreateCompatibleBitmap(screen, win_w, win_h)
        gdi32.SelectObject(memory, bitmap)
        painted = user32.PrintWindow(self.hwnd, memory, 0x00000002)
        if painted:
            crop = (x - window.left, y - window.top)
        else:
            gdi32.BitBlt(memory, 0, 0, w, h, screen, x, y, SRCCOPY)
            crop = (0, 0)
        info = pw.BITMAPINFO()
        info.bmiHeader.biSize = ctypes.sizeof(pw.BITMAPINFOHEADER)
        info.bmiHeader.biWidth = win_w
        info.bmiHeader.biHeight = -win_h
        info.bmiHeader.biPlanes = 1
        info.bmiHeader.biBitCount = 32
        info.bmiHeader.biCompression = 0
        buffer = ctypes.create_string_buffer(win_w * 4 * win_h)
        got = gdi32.GetDIBits(memory, bitmap, 0, win_h, buffer, ctypes.byref(info), 0)
        gdi32.DeleteObject(bitmap)
        gdi32.DeleteDC(memory)
        user32.ReleaseDC(None, screen)
        if not got:
            raise SystemExit("FAIL: BitBlt/GetDIBits returned nothing")
        whole = Image.frombuffer("RGBA", (win_w, win_h), buffer, "raw", "BGRA", 0, 1)
        return whole.convert("RGB").crop((crop[0], crop[1], crop[0] + w, crop[1] + h))

    def box(self, rect: tuple[int, int, int, int]) -> tuple[int, int, int, int]:
        x, y, w, h = rect
        s = self.scale
        return (int(x * s), int(y * s), int((x + w) * s), int((y + h) * s))

    def crop(self, image, rect):
        return image.crop(self.box(rect))

    @staticmethod
    def diff(a, b) -> int:
        """Pixels whose luminance differs by more than 8 levels.

        The threshold ignores sub-pixel antialiasing drift between two grabs of the same
        frame; every comparison here asks "did a page change", not "is this bit-identical".
        """
        from PIL import ImageChops

        if a.size != b.size:
            # The window nudges itself by one pixel once after launch (main.rs); that is a
            # capture-timing artifact, not a repaint. Compare the common area.
            w = min(a.size[0], b.size[0])
            h = min(a.size[1], b.size[1])
            a = a.crop((0, 0, w, h))
            b = b.crop((0, 0, w, h))
        hist = ImageChops.difference(a, b).convert("L").histogram()
        return sum(hist[9:])

    @staticmethod
    def ink(image) -> int:
        """Pixels clearly brighter than a dark panel: text, borders, icons."""
        hist = image.convert("L").histogram()
        return sum(hist[81:])

    @staticmethod
    def accent(image) -> int:
        pixels = image.load()
        w, h = image.size
        count = 0
        for yy in range(h):
            for xx in range(w):
                r, g, b = pixels[xx, yy][:3]
                if abs(r - ACCENT[0]) < 24 and abs(g - ACCENT[1]) < 24 and abs(b - ACCENT[2]) < 24:
                    count += 1
        return count

    def click(self, logical: tuple[int, int]) -> float:
        x, y, _w, _h = self.client_rect(self.hwnd)
        sx, sy = x + int(logical[0] * self.scale), y + int(logical[1] * self.scale)
        self.ensure_top(sx, sy)
        up.click_at(sx, sy)
        return time.perf_counter()

    def is_ours(self, hwnd: int) -> bool:
        pid = wintypes.DWORD(0)
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
        return pid.value == (self.proc.pid if self.proc else -1)

    def ensure_top(self, sx: int | None = None, sy: int | None = None) -> None:
        """SendInput lands on whatever is on top.

        The user keeps working on this machine, so a browser can cover the app between
        two checks. Clicking through it would drive the wrong window, and measuring the
        covered pixels would grade the browser. Fail loudly instead of silently measuring
        someone else's window.
        """
        for _ in range(12):
            top = True
            if sx is not None and sy is not None:
                under = user32.WindowFromPoint(wintypes.POINT(sx, sy))
                top = under is not None and self.is_ours(under)
            if top and user32.GetForegroundWindow() == self.hwnd:
                return
            up.force_foreground(self.hwnd)
            time.sleep(0.15)
        raise SystemExit(
            "FAIL: the app is not the top window — refusing to send input into whatever "
            "the user has in front")

    def type_text(self, text: str) -> None:
        self.ensure_top()
        for ch in text:
            up.send_key(ord(ch.upper()))
            time.sleep(0.03)

    def ping(self, timeout_ms: int) -> int:
        result = ctypes.c_size_t(0)
        ok = user32.SendMessageTimeoutW(
            self.hwnd, WM_NULL, 0, 0, SMTO_BLOCK | SMTO_ABORTIFHUNG,
            timeout_ms, ctypes.byref(result),
        )
        return int(ok)
    # ---- lifecycle -----------------------------------------------------------------
    def write_settings(self, **values) -> None:
        """A partial settings.toml is legal (`#[serde(default)]` fills the rest)."""
        os.makedirs(self.args.profile, exist_ok=True)
        with open(os.path.join(self.args.profile, "settings.toml"), "w", encoding="utf-8") as handle:
            handle.write("onboarding_done = true\n")
            for key, value in values.items():
                handle.write(f'{key} = "{value}"\n')

    def launch(self, extra: list[str], title: str, min_w: int, min_h: int,
               size: tuple[int, int] | None = None,
               place: tuple[int, int] | None = None) -> None:
        env = dict(os.environ, LIBVLC_PATH=LIBVLC,
                   PATH=LIBVLC + os.pathsep + os.environ.get("PATH", ""),
                   APPDATA=self.args.profile, LOCALAPPDATA=self.args.profile)
        os.makedirs(self.args.out, exist_ok=True)
        self.log_index = getattr(self, "log_index", 0) + 1
        log = open(os.path.join(self.args.out, f"app-{self.log_index}.log"), "wb")
        self.proc = subprocess.Popen(
            [EXE, "--data-dir", self.args.profile, "--no-single-instance"] + extra,
            env=env, cwd=ROOT, stdout=log, stderr=log)
        log.close()
        deadline = time.time() + 40
        while time.time() < deadline and self.hwnd is None:
            for hwnd, text, _l, _t, w, h in up.visible_windows(self.proc.pid):
                if w >= min_w and h >= min_h and (title.lower() in text.lower() or title == "*"):
                    self.hwnd = hwnd
            if self.hwnd is None:
                time.sleep(0.3)
        if self.hwnd is None:
            raise SystemExit(f"FAIL: no '{title}' window within 40 s")
        self.scale = user32.GetDpiForWindow(self.hwnd) / 96.0
        if size is not None:
            user32.SetWindowPos(self.hwnd, 0, 60, 40,
                                int(size[0] * self.scale), int(size[1] * self.scale), 0x0004)
        if place is not None:
            # The battery-saver toast composites over the screen's bottom-left corner and
            # swallows clicks there; both windows are parked clear of it.
            user32.SetWindowPos(self.hwnd, 0, place[0], place[1], 0, 0, 0x0001)
        up.force_foreground(self.hwnd)
        for _ in range(5):
            time.sleep(0.3)
            if user32.GetForegroundWindow() == self.hwnd:
                break
            up.force_foreground(self.hwnd)
        if user32.GetForegroundWindow() != self.hwnd:
            # Not fatal: captures go through PrintWindow, and `ensure_top` re-asserts the
            # foreground right before any click or keystroke.
            print("  (the app did not take the foreground at launch; input will retry)")
        time.sleep(0.3)
        self.park()
        time.sleep(0.2)

    def close(self, expect_exit: bool = False) -> bool:
        started = time.perf_counter()
        if self.hwnd is not None:
            user32.PostMessageW(self.hwnd, WM_CLOSE, 0, 0)
        killed = False
        if self.proc is not None:
            try:
                self.proc.wait(timeout=15)
            except subprocess.TimeoutExpired:
                killed = True
                self.proc.kill()
                self.proc.wait(timeout=10)
        if killed:
            print(f"  (the app did not exit on WM_CLOSE; killed after "
                  f"{time.perf_counter() - started:.1f} s)")
        if expect_exit:
            self.check("closing the window-only launch ends the process",
                       not killed,
                       f"exited in {time.perf_counter() - started:.1f} s" if not killed
                       else f"still running after 15 s (killed)")
        self.hwnd = None
        self.proc = None
        time.sleep(1.0)
        return killed

    def save(self, image, name: str) -> None:
        os.makedirs(self.args.out, exist_ok=True)
        image.save(os.path.join(self.args.out, name))

    # ---- F8 ------------------------------------------------------------------------
    def f8(self) -> None:
        # A returning user: the first-run onboarding window would otherwise open over the
        # settings window and swallow the keystrokes the search check types.
        self.write_settings()
        self.launch(["--settings"], "Settings", 800, 560, place=(660, 20))
        _x, _y, w, h = self.client_rect(self.hwnd)
        self.check("settings client is 980x700 logical",
                   abs(w - 980 * self.scale) <= 2 and abs(h - 700 * self.scale) <= 2,
                   f"{w}x{h} physical at {self.scale:.2f}")

        content = (RAIL_W + 4, 68, SETTINGS_W - RAIL_W - 8, SETTINGS_H - 72)
        heading = (RAIL_W + 16, 68, 520, 48)
        # Start from a page that is not General, so the first click in the sweep also moves.
        self.click((RAIL_W // 2, CATEGORY_CENTRES[1]))
        time.sleep(0.35)
        self.park()
        time.sleep(0.1)
        frame = self.grab()
        previous = self.crop(frame, content)
        previous_heading = self.crop(frame, heading)
        pages = []
        for index, y in enumerate(CATEGORY_CENTRES):
            self.click((RAIL_W // 2, y))
            time.sleep(0.35)
            self.park()
            time.sleep(0.1)
            image = self.grab()
            page = self.crop(image, content)
            title = self.crop(image, heading)
            band = self.crop(image, (RAIL_W // 2 - 100, y - 15, 200, 30))
            pages.append({
                "category": index,
                "diff": self.diff(previous, page),
                "heading": self.diff(previous_heading, title),
                "accent": self.accent(band),
            })
            previous = page
            previous_heading = title
        self.report["runs"]["categories"] = pages
        self.save(self.grab(), "f8-category-12.png")

        switched = [p for p in pages if p["heading"] > 200]
        self.check("every category click switches the page (the heading changes)",
                   len(switched) == 13,
                   "heading diffs " + ", ".join(str(p["heading"]) for p in pages))
        painted = [p for p in pages if p["diff"] > 5000]
        self.check("the eleven non-empty pages also repaint their content",
                   len(painted) >= 11,
                   "content diffs " + ", ".join(str(p["diff"]) for p in pages))
        selected = [p for p in pages if p["accent"] > 40]
        self.check("the clicked category takes the accent",
                   len(selected) == 13,
                   "accent px " + ", ".join(str(p["accent"]) for p in pages))

        # Search: typing clears the category selection and shows result rows.
        self.click(SETTINGS_SEARCH)
        time.sleep(0.2)
        self.type_text("opensubtitles")
        time.sleep(0.6)
        self.park()
        time.sleep(0.15)
        image = self.grab()
        rail = self.crop(image, (0, 64, RAIL_W, SETTINGS_H - 64))
        results = self.crop(image, content)
        hits = self.diff(previous, results)
        rail_accent = self.accent(rail)
        self.save(image, "f8-search-opensubtitles.png")
        self.report["runs"]["search"] = {"content_diff": hits, "rail_accent": rail_accent}
        self.check("settings search for 'opensubtitles' returns rows",
                   hits > 5000, f"{hits} px changed")
        self.check("search clears the category selection",
                   rail_accent < 40, f"{rail_accent} accent px in the rail")

        # Clearing the query restores the page and the selection.
        self.click(SETTINGS_SEARCH)
        time.sleep(0.15)
        for _ in range(len("opensubtitles")):
            up.send_key(0x08)  # Backspace
            time.sleep(0.02)
        time.sleep(0.5)
        self.park()
        time.sleep(0.15)
        image = self.grab()
        restored = self.diff(results, self.crop(image, content))
        self.check("clearing the query restores the category page",
                   restored > 5000, f"{restored} px changed")
        self.close(expect_exit=True)

    # ---- F6 ------------------------------------------------------------------------
    def f6_no_key(self) -> None:
        self.write_settings()
        self.launch([self.args.media], "*", 900, 600, size=(PLAYER_W, PLAYER_H))
        self.park()
        time.sleep(0.3)
        baseline = self.grab()
        self.save(baseline, "f6-idle.png")
        self.close()

        self.launch(["--subs-search", self.args.media], "*", 900, 600,
                    size=(PLAYER_W, PLAYER_H))
        self.park()
        time.sleep(0.4)
        image = self.grab()
        self.save(image, "f6-dialog-no-key.png")
        card = self.crop(image, (CARD_X, CARD_Y, CARD_W, CARD_H))
        changed = self.diff(self.crop(baseline, (CARD_X, CARD_Y, CARD_W, CARD_H)), card)
        self.check("the subtitles dialog paints over the idle player",
                   changed > 60000, f"{changed} px changed in the card")
        self.check("the key field is offered when no key is stored",
                   self.ink(self.crop(image, KEY_FIELD)) > 200,
                   f"{self.ink(self.crop(image, KEY_FIELD))} ink px in the key field")

        status_before = self.crop(image, STATUS_KEY)
        list_before = self.crop(image, LIST_KEY)
        self.click((SEARCH_ROW_KEY[0] + SEARCH_ROW_KEY[2] - 46, SEARCH_ROW_KEY[1] + 18))
        time.sleep(1.2)
        self.park()
        time.sleep(0.2)
        image = self.grab()
        self.save(image, "f6-dialog-no-key-after-search.png")
        status_after = self.crop(image, STATUS_KEY)
        list_after = self.crop(image, LIST_KEY)
        self.report["runs"]["no_key"] = {
            "status_diff": self.diff(status_before, status_after),
            "list_diff": self.diff(list_before, list_after),
        }
        card_alive = image.getpixel((int((CARD_X + 440) * self.scale),
                                     int((CARD_Y + 20) * self.scale)))
        self.check("the dialog stays open when the key is missing",
                   all(abs(card_alive[i] - 27) < 6 for i in range(3)),
                   f"card pixel {card_alive}")
        self.check("search without a key changes nothing (the need-key message stands)",
                   self.diff(status_before, status_after) < 200,
                   f"{self.diff(status_before, status_after)} px")
        self.check("search without a key returns no rows",
                   self.diff(list_before, list_after) < 200,
                   f"{self.diff(list_before, list_after)} px")
        self.close()

    def f6_bad_key(self) -> None:
        self.write_settings(opensubtitles_api_key="vfm-probe-invalid-key")
        self.launch(["--subs-search", self.args.media], "*", 900, 600,
                    size=(PLAYER_W, PLAYER_H))
        self.park()
        time.sleep(0.4)
        image = self.grab()
        # With a key the dialog drops the key field, so the search row and the status line
        # sit 44 logical px higher; before any search the status line is empty.
        self.check("a stored key removes the key prompt",
                   self.ink(self.crop(image, STATUS)) < 100,
                   f"{self.ink(self.crop(image, STATUS))} ink px in the status line")
        time.sleep(0.2)
        frame = self.grab()
        status_before = self.crop(frame, STATUS)
        list_before = self.crop(frame, LIST)

        clicked = self.click((SEARCH_ROW[0] + SEARCH_ROW[2] - 46, SEARCH_ROW[1] + 18))
        first = None
        pings = 0
        missed = 0
        slowest = 0
        while time.perf_counter() - clicked < 30:
            started = time.perf_counter()
            answered = self.ping(250)
            took = (time.perf_counter() - started) * 1000
            pings += 1
            slowest = max(slowest, took)
            if not answered:
                missed += 1
            image = self.grab()
            if self.diff(status_before, self.crop(image, STATUS)) > 120:
                first = (time.perf_counter() - clicked) * 1000
                break
            time.sleep(0.04)
        self.park()
        time.sleep(0.2)
        image = self.grab()
        self.save(image, "f6-dialog-bad-key.png")
        status_after = self.crop(image, STATUS)
        list_after = self.crop(image, LIST)
        self.report["runs"]["bad_key"] = {
            "first_change_ms": first, "pings": pings, "slowest_ping_ms": slowest,
            "status_diff": self.diff(status_before, status_after),
            "list_diff": self.diff(list_before, list_after),
        }
        self.check("the request leaves the process and an answer arrives",
                   first is not None and 150 < first < 35000,
                   f"status changed after {first if first is None else round(first)} ms")
        self.check("the status line carries the server's answer, not the need-key text",
                   self.diff(status_before, status_after) > 120,
                   f"{self.diff(status_before, status_after)} px")
        self.check("a rejected request adds no rows",
                   self.diff(list_before, list_after) < 400,
                   f"{self.diff(list_before, list_after)} px")
        self.check("the UI thread stayed responsive during the call",
                   pings > 0 and missed == 0,
                   f"{pings} pings, {missed} missed, slowest {slowest:.0f} ms")
        self.close()

    def f6_real_key(self) -> None:
        """The happy path, with a real key: a query leaves the process, real rows land, and
        picking one writes a subtitle file and loads it into the live session.

        The synthetic clip has no entry in the server's hash database, so the dialog must be
        driven by a typed query; an empty query would prove only "0 results".
        """
        self.write_settings(opensubtitles_api_key=self.args.key)
        self.launch(["--subs-search", self.args.media], "*", 900, 600,
                    size=(PLAYER_W, PLAYER_H))
        self.park()
        time.sleep(0.4)
        image = self.grab()
        self.check("a stored key removes the key prompt",
                   self.ink(self.crop(image, STATUS)) < 100,
                   f"{self.ink(self.crop(image, STATUS))} ink px in the status line")

        self.click((QUERY_FIELD[0] + 120, QUERY_FIELD[1] + 18))
        time.sleep(0.2)
        # The dialog pre-fills the query with the file's name ("alpha"), so the field must
        # be emptied first or "matrix" is appended and the server finds nothing.
        up.send_key(0x23)  # End: park the caret after the pre-filled name
        for _ in range(24):
            up.send_key(0x08)  # Backspace
            time.sleep(0.02)
        time.sleep(0.3)
        self.type_text("matrix")
        time.sleep(0.4)
        self.park()
        frame = self.grab()
        status_before = self.crop(frame, STATUS)
        list_before = self.crop(frame, LIST)
        self.save(frame, "f6-real-query-typed.png")

        self.click((SEARCH_ROW[0] + SEARCH_ROW[2] - 46, SEARCH_ROW[1] + 18))
        clicked = time.perf_counter()
        pings = 0
        missed = 0
        slowest = 0
        rows_ms = None
        rows_diff = 0
        rows_ink = 0
        # The click paints an immediate "…" busy status; the answer is the frame where the
        # hit rows exist and hold still (two consecutive grabs of the list agree).
        previous_rows = list_before
        while time.perf_counter() - clicked < 30:
            started = time.perf_counter()
            answered = self.ping(250)
            took = (time.perf_counter() - started) * 1000
            pings += 1
            slowest = max(slowest, took)
            if not answered:
                missed += 1
            image = self.grab()
            rows_now = self.crop(image, LIST)
            if self.diff(list_before, rows_now) > 3000:
                rows_diff = self.diff(list_before, rows_now)
                rows_ink = self.ink(rows_now)
                if self.diff(previous_rows, rows_now) < 200:
                    rows_ms = (time.perf_counter() - clicked) * 1000
                    break
            previous_rows = rows_now
            time.sleep(0.05)
        self.park()
        time.sleep(0.2)
        image = self.grab()
        self.save(image, "f6-real-search.png")
        status_after = self.crop(image, STATUS)
        list_after = self.crop(image, LIST)
        rows_diff = max(rows_diff, self.diff(list_before, list_after))
        rows_ink = max(rows_ink, self.ink(list_after))
        self.report["runs"]["real_key"] = {
            "rows_ms": rows_ms, "pings": pings, "slowest_ping_ms": slowest,
            "status_diff": self.diff(status_before, status_after),
            "list_diff": rows_diff, "list_ink": rows_ink,
        }
        self.check("the request leaves the process and real rows arrive",
                   rows_ms is not None and 150 < rows_ms < 35000,
                   f"rows painted after {None if rows_ms is None else round(rows_ms)} ms")
        self.check("the status line reports the server's result",
                   self.diff(status_before, status_after) > 120,
                   f"{self.diff(status_before, status_after)} px")
        self.check("the answer paints real hit rows",
                   rows_diff > 3000 and rows_ink > 1500,
                   f"{rows_diff} px changed, {rows_ink} ink px in the list")
        self.check("the UI thread stayed responsive during the call",
                   pings > 0 and missed == 0,
                   f"{pings} pings, {missed} missed, slowest {slowest:.0f} ms")

        # ---- download: click the first hit, expect a file in <data-dir>/subtitles ----
        subs_dir = os.path.join(self.args.profile, "subtitles")
        before = set(os.listdir(subs_dir)) if os.path.isdir(subs_dir) else set()
        clicked = time.perf_counter()
        self.click(FIRST_ROW)
        landed = None
        loaded = None
        while time.perf_counter() - clicked < 40:
            time.sleep(0.25)
            now = set(os.listdir(subs_dir)) if os.path.isdir(subs_dir) else set()
            if now - before:
                landed = sorted(now - before)[0]
            image = self.grab()
            if self.diff(status_after, self.crop(image, STATUS)) > 120:
                if loaded is None:
                    loaded = (time.perf_counter() - clicked) * 1000
                if landed is not None:
                    break
        self.park()
        time.sleep(0.2)
        image = self.grab()
        self.save(image, "f6-real-download.png")
        self.report["runs"]["real_download"] = {
            "file": landed, "first_status_change_ms": loaded,
            "dir": subs_dir,
        }
        self.check("picking a row downloads a subtitle file",
                   landed is not None,
                   f"{landed} in {subs_dir}" if landed else f"nothing new in {subs_dir}")
        if landed is not None:
            size = os.path.getsize(os.path.join(subs_dir, landed))
            self.check("the downloaded subtitle is a real file", size > 200,
                       f"{size} bytes")
        self.check("the download reports back in the dialog",
                   loaded is not None,
                   f"status changed after {None if loaded is None else round(loaded)} ms")
        self.close()

    # ---- entry ---------------------------------------------------------------------
    def run(self) -> int:
        os.makedirs(self.args.out, exist_ok=True)
        os.makedirs(self.args.profile, exist_ok=True)
        try:
            self.f8()
            self.f6_no_key()
            if self.args.key:
                self.f6_real_key()
            else:
                self.f6_bad_key()
        finally:
            self.close()
        os.makedirs(self.args.out, exist_ok=True)
        with open(os.path.join(self.args.out, "report.json"), "w", encoding="utf-8") as handle:
            json.dump(self.report, handle, indent=2)
        failed = [c for c in self.checks if not c["ok"]]
        print(f"\n{len(self.checks) - len(failed)}/{len(self.checks)} checks passed")
        return 0 if not failed else 1


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--profile", required=True, help="throw-away data dir (writable)")
    parser.add_argument("--media", required=True, help="a real clip, so the player opens")
    parser.add_argument("--out", required=True, help="where report.json and PNGs go")
    parser.add_argument(
        "--key",
        default=os.environ.get("VFM_OS_API_KEY", ""),
        help="a real OpenSubtitles API key: runs the end-to-end search+download proof "
        "instead of the invalid-key failure path (never printed or written to the report)",
    )
    args = parser.parse_args()
    return Probe(args).run()


if __name__ == "__main__":
    sys.exit(main())
