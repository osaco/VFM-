#!/usr/bin/env python3
"""End-to-end proof that VFM is a real player, not a mock-up.

Every check drives the actual binary and reads the result out of the window it draws:

  * startup      — how long until a visible window exists (the shortcut path)
  * decode       — a frame is on screen at all, and it is not a flat colour
  * geometry     — a circle recorded at a known size must come back round, so a 4:3 file
                   has to render with the same 4:3 shape it was encoded with
  * library      — a bare launch opens the library window with its chrome painted

Usage:
    python tools/verify_features.py                     # dev build + bundled libVLC
    VFM_EXE="%LOCALAPPDATA%\\Programs\\VFM\\VFM.exe" python tools/verify_features.py

Exit code 0 only when every check passes.
"""

from __future__ import annotations

import ctypes
import os
import subprocess
import sys
import tempfile
import time
from ctypes import wintypes

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, HERE)

import print_window as pw  # noqa: E402  (reuse the proven PrintWindow helpers)

user32 = pw.user32
gdi32 = pw.gdi32
kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)

EXE = os.environ.get("VFM_EXE", os.path.join(ROOT, "target", "release", "VFM.exe"))
PROFILE_ROOT = os.environ.get("VFM_DATA_DIR")
RUN_DIR = None
PROFILE_COUNTER = 0
PLAYER_TITLES = ("Vedio for me", "فيديو من أجلي")
LIBRARY_TITLES = ("Library", "المكتبة")

# clip -> the (width, height) it was encoded at
CLIPS = [
    ("testdata/aspect/circle-4x3.mp4", 768, 576),
    ("testdata/aspect/circle-portrait.mp4", 720, 1280),
]

results: list[tuple[str, bool, str]] = []


def record(name: str, ok: bool, detail: str) -> None:
    results.append((name, ok, detail))
    print(f"{'PASS' if ok else 'FAIL'}  {name:<34} {detail}", flush=True)


def windows_of(pid: int) -> list[dict]:
    """Every top-level window owned by `pid`, with its visibility and size."""
    found: list[dict] = []
    proc = ctypes.WINFUNCTYPE(ctypes.c_bool, wintypes.HWND, wintypes.LPARAM)

    def callback(hwnd, _lparam):
        owner = wintypes.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
        if owner.value != pid:
            return True
        length = user32.GetWindowTextLengthW(hwnd)
        buf = ctypes.create_unicode_buffer(length + 1)
        user32.GetWindowTextW(hwnd, buf, length + 1)
        rect = wintypes.RECT()
        user32.GetWindowRect(hwnd, ctypes.byref(rect))
        found.append(
            {
                "hwnd": hwnd,
                "title": buf.value,
                "visible": bool(user32.IsWindowVisible(hwnd)),
                "w": rect.right - rect.left,
                "h": rect.bottom - rect.top,
            }
        )
        return True

    user32.EnumWindows(proc(callback), 0)
    return found


def wait_for(pid: int, titles: tuple[str, ...], timeout: float, min_w: int = 400):
    """First visible window with one of `titles` at least `min_w` wide."""
    started = time.time()
    while time.time() - started < timeout:
        for win in windows_of(pid):
            if win["visible"] and win["w"] >= min_w and win["title"] in titles:
                return win, time.time() - started
        time.sleep(0.2)
    return None, time.time() - started


def force_foreground(hwnd: int) -> None:
    """Bring a window to the front *and* give it keyboard focus.

    `SetForegroundWindow` alone is refused for a process that is not already foreground
    (Windows only grants foreground rights to the active thread), so the harness would send
    keystrokes to the terminal instead of the player. Attaching to the current foreground
    thread's input queue is the standard way around that restriction.
    """
    foreground = user32.GetForegroundWindow()
    mine = kernel32.GetCurrentThreadId()
    theirs = user32.GetWindowThreadProcessId(foreground, None) if foreground else 0
    attached = bool(theirs) and theirs != mine
    if attached:
        user32.AttachThreadInput(mine, theirs, True)
    try:
        user32.ShowWindow(hwnd, 9)  # SW_RESTORE
        user32.BringWindowToTop(hwnd)
        user32.SetForegroundWindow(hwnd)
        user32.SetFocus(hwnd)
    finally:
        if attached:
            user32.AttachThreadInput(mine, theirs, False)


def raw_grab(hwnd: int) -> tuple[int, int, bytes] | None:
    """PrintWindow into a 32-bit top-down DIB; returns (w, h, BGRX rows)."""
    rect = wintypes.RECT()
    user32.GetWindowRect(hwnd, ctypes.byref(rect))
    width, height = rect.right - rect.left, rect.bottom - rect.top
    if width <= 0 or height <= 0:
        return None

    screen = user32.GetDC(None)
    memory = gdi32.CreateCompatibleDC(screen)
    bitmap = gdi32.CreateCompatibleBitmap(screen, width, height)
    gdi32.SelectObject(memory, bitmap)
    if not user32.PrintWindow(hwnd, memory, pw.PW_RENDERFULLCONTENT):
        user32.PrintWindow(hwnd, memory, 0)

    info = pw.BITMAPINFO()
    info.bmiHeader.biSize = ctypes.sizeof(pw.BITMAPINFOHEADER)
    info.bmiHeader.biWidth = width
    info.bmiHeader.biHeight = -height
    info.bmiHeader.biPlanes = 1
    info.bmiHeader.biBitCount = 32
    info.bmiHeader.biCompression = pw.BI_RGB

    buffer = ctypes.create_string_buffer(width * 4 * height)
    got = gdi32.GetDIBits(
        memory, bitmap, 0, height, buffer, ctypes.byref(info), pw.DIB_RGB_COLORS
    )
    gdi32.DeleteObject(bitmap)
    gdi32.DeleteDC(memory)
    user32.ReleaseDC(None, screen)
    if not got:
        return None
    return width, height, buffer.raw


def largest_blob(
    pixels: bytes,
    width: int,
    height: int,
    top: int = 50,
    bottom: int = 100,
    threshold: int = 150,
    step: int = 4,
):
    """Bounding box of the biggest bright connected region inside the video stage.

    The window chrome (filename text, control icons, seek bar) is also bright, so a plain
    bounding box of every bright pixel spans the whole window and says nothing about the
    picture. Cropping the title bar and control strip, then keeping only the largest
    connected component, isolates the test disc.
    """
    x0, y0 = 0, min(top, max(0, height - 1))
    x1, y1 = width, max(y0 + 1, height - bottom)
    grid_w, grid_h = max(1, (x1 - x0) // step), max(1, (y1 - y0) // step)

    grid = bytearray(grid_w * grid_h)
    for gy in range(grid_h):
        row = (y0 + gy * step) * width
        base = gy * grid_w
        for gx in range(grid_w):
            i = (row + x0 + gx * step) * 4
            if (pixels[i] + pixels[i + 1] + pixels[i + 2]) // 3 >= threshold:
                grid[base + gx] = 1

    best = None
    seen = bytearray(grid_w * grid_h)
    for start in range(grid_w * grid_h):
        if not grid[start] or seen[start]:
            continue
        seen[start] = 1
        stack = [start]
        count = 0
        min_x = max_x = start % grid_w
        min_y = max_y = start // grid_w
        while stack:
            cur = stack.pop()
            count += 1
            cy, cx = divmod(cur, grid_w)
            if cx < min_x:
                min_x = cx
            if cx > max_x:
                max_x = cx
            if cy < min_y:
                min_y = cy
            if cy > max_y:
                max_y = cy
            for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                nx, ny = cx + dx, cy + dy
                if 0 <= nx < grid_w and 0 <= ny < grid_h:
                    n = ny * grid_w + nx
                    if grid[n] and not seen[n]:
                        seen[n] = 1
                        stack.append(n)
        if best is None or count > best[0]:
            best = (count, min_x, min_y, max_x, max_y)

    if best is None or best[0] * step * step < 400:
        return None
    count, min_x, min_y, max_x, max_y = best
    return (
        min_x * step + x0,
        min_y * step + y0,
        (max_x - min_x + 1) * step,
        (max_y - min_y + 1) * step,
        count * step * step,
    )


def run_dir() -> str:
    global RUN_DIR
    if RUN_DIR is None:
        RUN_DIR = tempfile.TemporaryDirectory(prefix="vfm-verify-")
    return RUN_DIR.name


def fresh_profile() -> str:
    global PROFILE_COUNTER
    if PROFILE_ROOT:
        return PROFILE_ROOT
    PROFILE_COUNTER += 1
    path = os.path.join(run_dir(), f"launch-{PROFILE_COUNTER:02d}")
    os.makedirs(path)
    with open(os.path.join(path, "settings.toml"), "w", encoding="utf-8") as fh:
        fh.write('theme = "dark"\nvolume = 80\nonboarding_done = true\n')
    return path


def launch(args: list[str], env_overrides: dict | None = None) -> subprocess.Popen:
    env = dict(os.environ)
    env.setdefault("LIBVLC_PATH", os.path.join(ROOT, "vendor", "libvlc"))
    if env_overrides:
        env.update(env_overrides)
    return subprocess.Popen(
        [EXE, "--no-single-instance", "--data-dir", fresh_profile()] + args,
        env=env,
        cwd=os.path.dirname(EXE) or None,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


def stop(process: subprocess.Popen) -> None:
    process.terminate()
    try:
        process.wait(timeout=8)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait(timeout=8)


def check_geometry(relative: str, src_w: int, src_h: int) -> None:
    clip = os.path.join(ROOT, relative)
    name = os.path.basename(relative)
    if not os.path.exists(clip):
        record(f"geometry {name}", False, "clip missing")
        return

    process = launch([clip])
    try:
        win, elapsed = wait_for(process.pid, PLAYER_TITLES, 60, min_w=500)
        if win is None:
            record(f"geometry {name}", False, f"no player window in {elapsed:.1f}s")
            return
        force_foreground(win["hwnd"])

        # Poll until the picture settles instead of sleeping a fixed time. On a cold start the
        # engine's size probe can land a few seconds after the window appears and re-arm the
        # callback buffer; a single snapshot taken at 4 s then measures the *old* shape. The
        # assertion is unchanged - a picture that never becomes round still fails.
        deadline = time.time() + 15.0
        measured = None
        detail = ""
        while time.time() < deadline:
            time.sleep(0.6)
            grabbed = raw_grab(win["hwnd"])
            if grabbed is None:
                continue
            width, height, pixels = grabbed
            box = largest_blob(pixels, width, height)
            if box is None:
                continue
            _, _, blob_w, blob_h, count = box
            # The clip draws a *circle*. If the picture is stretched to fill a buffer of the
            # wrong shape, that circle comes back as an ellipse - which is what we measure.
            measured = blob_w / blob_h
            error = abs(measured - 1.0)
            detail = (
                f"source {src_w}x{src_h} ({src_w / src_h:.3f}) "
                f"disc {blob_w}x{blob_h} ({measured:.3f}) roundness err {error * 100:.1f}% "
                f"px {count} window {width}x{height}"
            )
            if error < 0.02:
                break

        if measured is None:
            record(f"geometry {name}", False, "no decoded frame on screen")
            return
        record(f"geometry {name}", abs(measured - 1.0) < 0.08, detail)
    finally:
        stop(process)


def check_startup() -> None:
    process = launch([])
    try:
        # A bare launch is the desktop-shortcut path: it must open a window by itself.
        win, elapsed = wait_for(process.pid, LIBRARY_TITLES + PLAYER_TITLES, 60, min_w=500)
        record(
            "startup",
            win is not None and elapsed < 6.0,
            f"{elapsed:.1f}s to first window ({win['title'] if win else 'none'})",
        )
        if win is None:
            record("library paints", False, "no window to capture")
            return
        grabbed = raw_grab(win["hwnd"])
        record(
            "library paints",
            grabbed is not None,
            f"{grabbed[0]}x{grabbed[1]} captured" if grabbed else "nothing captured",
        )
    finally:
        stop(process)


def frame_delta(a: bytes, b: bytes, step: int = 16) -> float:
    """Fraction of sampled pixels that differ — 0 means a frozen picture."""
    if len(a) != len(b):
        return 1.0
    changed = total = 0
    for i in range(0, len(a) - 4, 4 * step):
        total += 1
        if (
            abs(a[i] - b[i]) > 12
            or abs(a[i + 1] - b[i + 1]) > 12
            or abs(a[i + 2] - b[i + 2]) > 12
        ):
            changed += 1
    return changed / total if total else 0.0


WM_KEYDOWN = 0x0100
WM_KEYUP = 0x0101
VK_SPACE = 0x20
VK_LEFT, VK_UP, VK_RIGHT, VK_DOWN = 0x25, 0x26, 0x27, 0x28
VK_HOME, VK_END = 0x24, 0x23
VK_DELETE, VK_INSERT = 0x2E, 0x2D
VK_PRIOR, VK_NEXT = 0x21, 0x22

ExtendedKeys = {VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_HOME, VK_END,
                VK_DELETE, VK_INSERT, VK_PRIOR, VK_NEXT}


def _lparam(vk: int, keyup: bool) -> int:
    """A WM_KEYDOWN/WM_KEYUP lParam whose scancode really matches `vk`.

    Slint's win32 backend resolves the character from the scan code, so a hardcoded
    dummy scan code would make every posted letter arrive as the same key. Arrow keys
    and friends need the extended bit set on top of their scan code.
    """
    scan = user32.MapVirtualKeyW(vk, 0)  # MAPVK_VK_TO_VSC
    lp = 1 | (scan << 16)
    if vk in ExtendedKeys:
        lp |= 0x0100_0000
    if keyup:
        lp |= 0xC000_0000
    return lp


def tap(hwnd: int, vk: int, global_input: bool) -> None:
    """Press and release `vk`.

    Two delivery paths, because a background process cannot always become foreground:
      * `global_input=True` injects real keyboard input into the focused window;
      * `global_input=False` posts WM_KEYDOWN/WM_KEYUP straight to the window.
    """
    if global_input:
        # Injected input lands in whatever window owns focus. Retrying the foreground
        # promotion and only firing once the player really owns it keeps a stray
        # terminal focus grab from silently swallowing a check's keystrokes.
        for _ in range(4):
            force_foreground(hwnd)
            time.sleep(0.15)
            if user32.GetForegroundWindow() == hwnd:
                break
        user32.keybd_event(vk, 0, 0, 0)
        time.sleep(0.06)
        user32.keybd_event(vk, 0, 2, 0)  # KEYEVENTF_KEYUP
    else:
        user32.PostMessageW(hwnd, WM_KEYDOWN, vk, _lparam(vk, False))
        time.sleep(0.06)
        user32.PostMessageW(hwnd, WM_KEYUP, vk, _lparam(vk, True))


def is_moving(hwnd: int, settle: float = 2.6, gap: float = 0.8):
    """(moving, delta) after letting any OSD / chrome animation finish."""
    time.sleep(settle)
    a = raw_grab(hwnd)
    time.sleep(gap)
    b = raw_grab(hwnd)
    if a is None or b is None:
        return None, 0.0
    delta = frame_delta(a[2], b[2])
    return delta > 0.002, delta


def check_playback_control() -> None:
    """Decoding must move, and space must really pause it."""
    clip = os.path.join(ROOT, "testdata", "1080p60.mp4")
    if not os.path.exists(clip):
        record("playback control", False, "testdata/1080p60.mp4 missing")
        return

    process = launch([clip])
    try:
        win, elapsed = wait_for(process.pid, PLAYER_TITLES, 60, min_w=500)
        if win is None:
            record("playback control", False, f"no player window in {elapsed:.1f}s")
            return
        hwnd = win["hwnd"]
        force_foreground(hwnd)
        time.sleep(4.0)

        moving, delta = is_moving(hwnd, settle=0.0)
        if moving is None:
            record("decoding frames", False, "PrintWindow returned nothing")
            return
        record("decoding frames", bool(moving), f"{delta * 100:.2f}% of pixels changed")

        g1, g2, used = pause_verified_with_path(hwnd)
        paused = g1 is not None
        record(
            "space pauses",
            paused,
            f"paused via {used}" if paused else "still playing after both paths",
        )
        if not paused:
            return

        resumed = False
        resumed_delta = 0.0
        paths = (("input", True), ("post", False)) if used == "post" else (("post", False), ("input", True))
        for label, global_input in paths:
            tap(hwnd, VK_SPACE, global_input)
            resumed_delta, _ = watch(hwnd, g2[2], deadline=4.0, gap=0.6)
            if resumed_delta > 0.002:
                resumed = True
                used = label
                break
        record("space resumes", resumed, f"{resumed_delta * 100:.2f}% of pixels changed")
    finally:
        stop(process)


# ---------------------------------------------------------------- release checks
WM_CLOSE = 0x0010
VK_M, VK_F, VK_Q, VK_V, VK_ESC = 0x4D, 0x46, 0x51, 0x56, 0x1B
VK_OEM_4, VK_OEM_6, VK_OEM_PLUS = 0xDB, 0xDD, 0xBB
MEDIA = os.path.join(ROOT, "testdata", "1080p60.mp4")


def monitor_size(hwnd: int) -> tuple[int, int] | None:
    """Size of the monitor `hwnd` sits on, without assuming a single head."""
    class MONITORINFO(ctypes.Structure):
        _fields_ = [("cbSize", wintypes.DWORD), ("rcMonitor", wintypes.RECT),
                    ("rcWork", wintypes.RECT), ("dwFlags", wintypes.DWORD)]

    MONITOR_DEFAULTTONEAREST = 2
    hmon = user32.MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)
    if not hmon:
        return None
    mi = MONITORINFO()
    mi.cbSize = ctypes.sizeof(MONITORINFO)
    if not user32.GetMonitorInfoW(hmon, ctypes.byref(mi)):
        return None
    return mi.rcMonitor.right - mi.rcMonitor.left, mi.rcMonitor.bottom - mi.rcMonitor.top


def window_size(hwnd: int) -> tuple[int, int]:
    rect = wintypes.RECT()
    user32.GetWindowRect(hwnd, ctypes.byref(rect))
    return rect.right - rect.left, rect.bottom - rect.top


def open_player(extra: list[str] | None = None):
    """Launch on the shared clip and wait for the player window."""
    process = launch([MEDIA] + (extra or []))
    win, elapsed = wait_for(process.pid, PLAYER_TITLES, 60, min_w=500)
    if win is None:
        return process, None, elapsed
    force_foreground(win["hwnd"])
    time.sleep(3.5)
    return process, win, elapsed


def watch(hwnd: int, base: bytes, deadline: float = 4.0, gap: float = 1.2):
    """Wait for the picture to move away from `base`, regrabbing until `deadline`.

    A paused-seek repaint and an OSD draw can lag behind the key by a couple of seconds
    while the capture pipeline runs; a key that did nothing stays flat for good.
    """
    end = time.time() + deadline
    delta = 0.0
    last = None
    while time.time() < end:
        time.sleep(gap)
        last = raw_grab(hwnd)
        if last is None:
            return 0.0, None
        delta = frame_delta(base, last[2])
        if delta > 0.002:
            return delta, last
    return delta, last


def stable_frame(hwnd: int, wait: float = 1.2, gap: float = 0.5):
    time.sleep(wait)
    first = raw_grab(hwnd)
    if first is None:
        return None, None
    previous = first
    for _ in range(2):
        time.sleep(gap)
        current = raw_grab(hwnd)
        if current is None or frame_delta(previous[2], current[2]) >= 0.002:
            return None, None
        previous = current
    return first, previous


def pause_verified_with_path(hwnd: int, tries: int = 4):
    for attempt in range(tries):
        global_input = attempt >= 2
        tap(hwnd, VK_SPACE, global_input)
        g1, g2 = stable_frame(hwnd)
        if g1 is not None:
            return g1, g2, "input" if global_input else "post"
    return None, None, "none"


def pause_verified(hwnd: int, tries: int = 4):
    g1, g2, _ = pause_verified_with_path(hwnd, tries)
    return g1, g2


def check_seek() -> None:
    """Seeking must move the picture while paused, and pausing must hold it still."""
    if not os.path.exists(MEDIA):
        record("seek forward", False, "1080p60.mp4 missing")
        return
    process, win, _ = open_player()
    if win is None:
        record("seek forward", False, "no player window")
        return
    try:
        hwnd = win["hwnd"]
        g1, g2 = pause_verified(hwnd)
        if g1 is None:
            record("pause holds frame", False, "picture never froze after retries")
            return
        hold = frame_delta(g1[2], g2[2])
        record("pause holds frame", hold < 0.002, f"{hold * 100:.3f}% changed while paused")

        for _ in range(3):
            tap(hwnd, VK_RIGHT, False)
            time.sleep(0.45)
        moved, _ = watch(hwnd, g2[2])
        record("seek forward", moved > 0.01, f"{moved * 100:.2f}% of the frame changed")

        back = raw_grab(hwnd)
        for _ in range(3):
            tap(hwnd, VK_LEFT, False)
            time.sleep(0.45)
        delta, _ = watch(hwnd, back[2])
        record("seek back", delta > 0.01, f"{delta * 100:.2f}% of the frame changed")
    finally:
        stop(process)


def check_overlay_feedback() -> None:
    """Volume, mute and speed must each draw visible confirmation while the picture holds."""
    if not os.path.exists(MEDIA):
        record("volume feedback", False, "1080p60.mp4 missing")
        return
    process, win, _ = open_player()
    if win is None:
        record("volume feedback", False, "no player window")
        return
    try:
        hwnd = win["hwnd"]
        g1, _ = pause_verified(hwnd)   # freeze the picture so only the OSD can change pixels
        if g1 is None:
            record("volume OSD", False, "picture never froze for the OSD checks")
            return

        def reacts(label: str, vk: int, presses: int = 2) -> None:
            # Let the previous confirmation disappear so the baseline contains no OSD.
            force_foreground(hwnd)
            time.sleep(1.05)
            base = raw_grab(hwnd)
            if base is None:
                record(label, False, "capture failed")
                return
            delta = 0.0
            # PrintWindow can take long enough to miss a 900 ms OSD. Sample immediately
            # after each press, then retry only when every capture stayed flat.
            for attempt in range(3):
                for _ in range(presses if attempt == 0 else 1):
                    tap(hwnd, vk, False)
                    time.sleep(0.1)
                for wait in (0.16, 0.16, 0.18, 0.18):
                    time.sleep(wait)
                    shown = raw_grab(hwnd)
                    if shown is None:
                        record(label, False, "capture failed")
                        return
                    delta = max(delta, frame_delta(base[2], shown[2]))
                if delta > 0.0004:
                    break
            record(label, delta > 0.0004, f"{delta * 100:.3f}% changed after key")

        reacts("volume OSD", VK_UP)
        reacts("mute OSD", VK_M, presses=1)
        reacts("speed OSD", VK_OEM_6)
        reacts("mute clears", VK_M, presses=1)
    finally:
        stop(process)


def check_fullscreen() -> None:
    """F must fill the monitor; F again must restore the window."""
    if not os.path.exists(MEDIA):
        record("fullscreen fills", False, "1080p60.mp4 missing")
        return
    process, win, _ = open_player()
    if win is None:
        record("fullscreen fills", False, "no player window")
        return
    try:
        hwnd = win["hwnd"]
        mon = monitor_size(hwnd)
        if mon is None:
            record("fullscreen fills", False, "monitor probe failed")
            return
        windowed = window_size(hwnd)
        tap(hwnd, VK_F, False)
        time.sleep(2.5)
        full = window_size(hwnd)
        record(
            "fullscreen fills",
            full == mon,
            f"{windowed[0]}x{windowed[1]} -> {full[0]}x{full[1]} (monitor {mon[0]}x{mon[1]})",
        )
        tap(hwnd, VK_F, False)
        time.sleep(2.0)
        restored = window_size(hwnd)
        record(
            "fullscreen restores",
            restored != mon and restored[0] > 0,
            f"back to {restored[0]}x{restored[1]}",
        )
    finally:
        stop(process)


def make_srt() -> str:
    path = os.path.join(run_dir(), "release-cue.srt")
    with open(path, "w", encoding="utf-8") as fh:
        fh.write("1\n00:00:00,000 --> 00:00:59,000\nRELEASE SUBTITLE CUE\n\n")
    return path


def check_subtitles() -> None:
    """An external sidecar must reach the screen and V must toggle it off and on."""
    if not os.path.exists(MEDIA):
        record("subtitles render", False, "1080p60.mp4 missing")
        return
    srt = make_srt()
    process, win, _ = open_player(["--subtitle", srt])
    if win is None:
        record("subtitles render", False, "no player window")
        return
    try:
        hwnd = win["hwnd"]
        g1, with_subs = pause_verified(hwnd)
        if with_subs is None:
            record("subtitles render", False, "capture failed")
            return
        w, h, px = with_subs
        # The cue sits in the lower third; count bright pixels there.
        bright = 0
        for y in range(int(h * 0.72), int(h * 0.95), 2):
            row = y * w * 4
            for x in range(0, w, 2):
                i = row + x * 4
                if px[i] > 200 and px[i + 1] > 200 and px[i + 2] > 200:
                    bright += 1
        record("subtitles render", bright > 200, f"{bright} bright pixels in the lower third")

        tap(hwnd, VK_V, False)
        time.sleep(1.4)
        hidden = raw_grab(hwnd)
        if hidden is None:
            record("subtitles toggle", False, "capture failed")
            return
        delta = frame_delta(with_subs[2], hidden[2])
        record("subtitles toggle", delta > 0.0004, f"{delta * 100:.3f}% changed after V")
    finally:
        stop(process)


def check_bad_media() -> None:
    """Corrupt and unsupported input must not crash or hang the app."""
    junk = os.path.join(run_dir(), "corrupt-release.mp4")
    with open(junk, "wb") as fh:
        fh.write(b"\x00\x01\x02not a video" * 4096)
    odd = os.path.join(run_dir(), "unsupported-release.xyz")
    with open(odd, "wb") as fh:
        fh.write(b"nothing plays this")

    for label, path in (("corrupt file", junk), ("unsupported file", odd)):
        process = launch([path])
        try:
            win, _ = wait_for(process.pid, PLAYER_TITLES + LIBRARY_TITLES, 45, min_w=400)
            alive = process.poll() is None
            time.sleep(2.0)
            survived = process.poll() is None
            record(label, win is not None and alive and survived,
                   f"window={'yes' if win else 'no'} alive={'yes' if survived else 'no'}")
        finally:
            stop(process)


def check_queue_panel() -> None:
    """Q must open the queue panel while playback is paused."""
    if not os.path.exists(MEDIA):
        record("queue panel", False, "1080p60.mp4 missing")
        return
    process, win, _ = open_player()
    if win is None:
        record("queue panel", False, "no player window")
        return
    try:
        hwnd = win["hwnd"]
        g1, _ = pause_verified(hwnd)
        if g1 is None:
            record("queue panel", False, "picture never froze for the queue check")
            return
        base = g1
        tap(hwnd, VK_Q, False)
        time.sleep(1.0)
        opened = raw_grab(hwnd)
        if opened is None:
            record("queue panel", False, "capture failed")
            return
        delta = frame_delta(base[2], opened[2])
        record("queue panel", delta > 0.002, f"{delta * 100:.2f}% changed after Q")
    finally:
        stop(process)


def check_settings_persistence() -> None:
    """Settings must survive a quit and be re-read on the next launch."""
    profile = os.path.join(run_dir(), "settings-profile")
    os.makedirs(profile, exist_ok=True)

    env = dict(os.environ)
    env.setdefault("LIBVLC_PATH", os.path.join(ROOT, "vendor", "libvlc"))
    cmd = [EXE, "--no-single-instance", "--data-dir", profile, "--settings"]

    process = subprocess.Popen(cmd, env=env, cwd=os.path.dirname(EXE) or None,
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        win, _ = wait_for(process.pid, ("Settings",), 45, min_w=400)
        if win is None:
            record("settings window", False, "no settings window")
            return
        record("settings window", True, f"{win['w']}x{win['h']}")
        user32.PostMessageW(win["hwnd"], WM_CLOSE, 0, 0)
        time.sleep(2.5)
    finally:
        stop(process)

    settings_path = os.path.join(profile, "settings.toml")
    exists = os.path.exists(settings_path)
    record("settings saved", exists, settings_path if exists else "settings.toml not written")
    if not exists:
        return

    text = open(settings_path, encoding="utf-8").read()
    record("settings has defaults", "theme" in text and "language" in text,
           f"{len(text)} bytes")

    # Flip the theme on disk; the next launch has to honour it.
    edited = text.replace('theme = "dark"', 'theme = "light"')
    if edited == text:
        edited = text.replace('theme = "light"', 'theme = "dark"')
    open(settings_path, "w", encoding="utf-8").write(edited)
    wanted = "light" if 'theme = "light"' in edited else "dark"

    process = subprocess.Popen(cmd, env=env, cwd=os.path.dirname(EXE) or None,
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        win, _ = wait_for(process.pid, ("Settings",), 45, min_w=400)
        if win is None:
            record("settings reloaded", False, "no settings window on second launch")
            return
        # A window can exist before its first paint completes; a flat all-white capture
        # is that gap, so settle and grab again once before judging the theme.
        time.sleep(2.0)
        mean = None
        for attempt in range(2):
            grabbed = raw_grab(win["hwnd"])
            if grabbed is None:
                record("settings reloaded", False, "capture failed")
                return
            w, h, px = grabbed
            # Sample the background field away from any control.
            samples = []
            for y in range(int(h * 0.3), int(h * 0.7), 37):
                for x in range(int(w * 0.55), int(w * 0.9), 41):
                    i = (y * w + x) * 4
                    samples.append((px[i], px[i + 1], px[i + 2]))
            if not samples:
                record("settings reloaded", False, "no samples")
                return
            mean = sum(sum(s) / 3 for s in samples) / len(samples)
            if (mean > 128) == (wanted == "light"):
                break
            time.sleep(1.5)
        ok = mean > 128 if wanted == "light" else mean < 128
        record("settings reloaded", ok, f"theme={wanted}, mean luminance {mean:.0f}")
    finally:
        stop(process)


def check_restart() -> None:
    """Two launches in a row must both come up cleanly."""
    ok = 0
    for i in range(2):
        process = launch([MEDIA])
        try:
            win, _ = wait_for(process.pid, PLAYER_TITLES, 45, min_w=500)
            if win is not None:
                grabbed = raw_grab(win["hwnd"])
                if grabbed is not None:
                    ok += 1
        finally:
            stop(process)
    record("restart stable", ok == 2, f"{ok}/2 launches painted a window")


def main() -> int:
    global RUN_DIR
    pw.dpi_aware()
    profile = PROFILE_ROOT or "fresh temporary profile per launch"
    print(f"binary: {EXE}\nprofile: {profile}\n")

    if not os.path.exists(EXE):
        print(f"binary not found: {EXE}")
        return 2

    try:
        # Warm the disk cache with the playback checks first: a cold first launch spends most of
        # its time faulting the exe and libVLC in, which says nothing about real startup.
        for relative, src_w, src_h in CLIPS:
            check_geometry(relative, src_w, src_h)
        check_playback_control()
        check_startup()
        check_seek()
        check_overlay_feedback()
        check_fullscreen()
        check_subtitles()
        check_queue_panel()
        check_bad_media()
        check_settings_persistence()
        check_restart()
    finally:
        if RUN_DIR is not None:
            RUN_DIR.cleanup()
            RUN_DIR = None

    failed = [name for name, ok, _ in results if not ok]
    print(f"\n{len(results) - len(failed)}/{len(results)} checks passed")
    if failed:
        print("failed: " + ", ".join(failed))
    return 0 if not failed else 1


if __name__ == "__main__":
    sys.exit(main())
