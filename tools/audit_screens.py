"""Full visual audit: every page, fullscreen with several source aspects, small window."""
import ctypes, os, subprocess, sys, time
from ctypes import wintypes
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))) + "/tools")
import print_window as pw
from pw_png import write_png
from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE = os.path.join(ROOT, "target", "release", "VFM.exe")
LIBVLC = os.path.join(ROOT, "vendor", "libvlc")
DATA = r"D:\vfm-audit"
# Scratch output: gitignored, and the curated shots that ship live in docs/compare as
# phase-N-*.png. Pass a second argument as the destination to write somewhere else.
OUT = os.path.join(ROOT, "testdata", "audit-out")
u = pw.user32; g = pw.gdi32
pw.dpi_aware()

def make_png(path, w, h):
    if os.path.exists(path):
        return
    buf = bytearray()
    for y in range(h):
        for x in range(w):
            buf += bytes((int(255*x/w), int(255*y/h), 120, 255))
    write_png(path, w, h, bytes(buf))

def prepare():
    os.makedirs(DATA, exist_ok=True)
    os.makedirs(OUT, exist_ok=True)
    src = r"D:\vfm-fs-test\settings.toml"
    text = open(src, encoding="utf-8").read()
    text = text.replace("onboarding_done = false", "onboarding_done = true")
    text = text.replace('theme = "system"', 'theme = "dark"')
    open(os.path.join(DATA, "settings.toml"), "w", encoding="utf-8").write(text)

def grab(hwnd, path):
    r = wintypes.RECT(); u.GetWindowRect(hwnd, ctypes.byref(r))
    w, h = r.right - r.left, r.bottom - r.top
    if w <= 0 or h <= 0:
        return False
    screen = u.GetDC(None); mem = g.CreateCompatibleDC(screen); bmp = g.CreateCompatibleBitmap(screen, w, h)
    g.SelectObject(mem, bmp)
    if not u.PrintWindow(hwnd, mem, pw.PW_RENDERFULLCONTENT):
        u.PrintWindow(hwnd, mem, 0)
    info = pw.BITMAPINFO(); info.bmiHeader.biSize = ctypes.sizeof(pw.BITMAPINFOHEADER)
    info.bmiHeader.biWidth = w; info.bmiHeader.biHeight = -h; info.bmiHeader.biPlanes = 1
    info.bmiHeader.biBitCount = 32; info.bmiHeader.biCompression = pw.BI_RGB
    buf = ctypes.create_string_buffer(w * 4 * h)
    got = g.GetDIBits(mem, bmp, 0, h, buf, ctypes.byref(info), pw.DIB_RGB_COLORS)
    g.DeleteObject(bmp); g.DeleteDC(mem); u.ReleaseDC(None, screen)
    if not got:
        return False
    Image.frombuffer("RGBA", (w, h), buf.raw, "raw", "BGRA", 0, 1).convert("RGB").save(path)
    return True

def wins_of(pid):
    out = []
    proc = ctypes.WINFUNCTYPE(ctypes.c_bool, wintypes.HWND, wintypes.LPARAM)
    def cb(h, _):
        o = wintypes.DWORD(); u.GetWindowThreadProcessId(h, ctypes.byref(o))
        if o.value != pid:
            return True
        n = u.GetWindowTextLengthW(h); b = ctypes.create_unicode_buffer(n + 1); u.GetWindowTextW(h, b, n + 1)
        if b.value and u.IsWindowVisible(h):
            r = wintypes.RECT(); u.GetWindowRect(h, ctypes.byref(r))
            out.append((h, b.value, r.left, r.top, r.right - r.left, r.bottom - r.top))
        return True
    u.EnumWindows(proc(cb), 0)
    return out

def force_fg(hwnd):
    fg = u.GetForegroundWindow(); mine = ctypes.windll.kernel32.GetCurrentThreadId()
    theirs = u.GetWindowThreadProcessId(fg, None) if fg else 0
    att = bool(theirs) and theirs != mine
    if att:
        u.AttachThreadInput(mine, theirs, True)
    try:
        u.ShowWindow(hwnd, 9); u.BringWindowToTop(hwnd); u.SetForegroundWindow(hwnd); u.SetFocus(hwnd)
    finally:
        if att:
            u.AttachThreadInput(mine, theirs, False)

def kill_all():
    subprocess.run(["taskkill", "/F", "/IM", "VFM.exe"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(0.6)

def resize(hwnd, w, h):
    u.SetWindowPos(hwnd, 0, 60, 60, w, h, 0x0004)

def key(vk, times=1, gap=0.3):
    for _ in range(times):
        u.keybd_event(vk, 0, 0, 0); time.sleep(0.05)
        u.keybd_event(vk, 0, 2, 0); time.sleep(gap)

def shot(name, args, wait=8.0, title=None, dblclick=False, hotkey_f=False, size=None):
    kill_all()
    env = dict(os.environ); env["LIBVLC_PATH"] = LIBVLC
    p = subprocess.Popen([EXE, "--no-single-instance", "--data-dir", DATA] + args, env=env,
                         cwd=os.path.dirname(EXE), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        deadline = time.time() + wait
        hw = None
        while time.time() < deadline:
            ws = wins_of(p.pid)
            if title:
                for w in ws:
                    if w[1] == title:
                        hw = w[0]; break
            elif ws:
                ws.sort(key=lambda w: w[4] * w[5], reverse=True)
                hw = ws[0][0]
            if hw:
                break
            time.sleep(0.3)
        if not hw:
            print("FAIL", name, "no window"); return
        time.sleep(1.5)
        if size:
            resize(hw, size[0], size[1]); time.sleep(1.2)
        if dblclick or hotkey_f:
            force_fg(hw); time.sleep(0.5)
            if dblclick:
                r = wintypes.RECT(); u.GetWindowRect(hw, ctypes.byref(r))
                cx = (r.left + r.right) // 2; cy = (r.top + r.bottom) // 2
                u.SetCursorPos(cx, cy); time.sleep(0.2)
                for _ in range(2):
                    u.mouse_event(0x0002, 0, 0, 0, 0); u.mouse_event(0x0004, 0, 0, 0, 0); time.sleep(0.05)
            else:
                key(0x46)  # F: the shipped fullscreen binding, not F11
            time.sleep(2.2)
            u.SetCursorPos(2, 2); time.sleep(2.0)
        ws = wins_of(p.pid)
        for w in ws:
            if w[0] == hw:
                print(f"{name:22s} {w[1][:20]:20s} {w[4]}x{w[5]} @ {w[2]},{w[3]}")
        ok = grab(hw, os.path.join(OUT, f"{name}.png"))
        print("  ok" if ok else "  grab-failed", name)
    finally:
        p.terminate()
        try:
            p.wait(timeout=6)
        except Exception:
            p.kill()

prepare()
make_png(os.path.join(ROOT, "testdata", "portrait-test.png"), 900, 1200)
make_png(os.path.join(ROOT, "testdata", "fourthree-test.png"), 640, 480)
wide = os.path.join(ROOT, "testdata", "1080p60.mp4")
port = os.path.join(ROOT, "testdata", "portrait-test.png")
four = os.path.join(ROOT, "testdata", "fourthree-test.png")

which = sys.argv[1] if len(sys.argv) > 1 else "all"
if which in ("all", "pages"):
    shot("player", [wide], title="Vedio for me")
    shot("library", ["--library"], title="Library")
    shot("settings", ["--settings"], title="Settings")
    shot("hotkeys", ["--hotkeys"], title="Settings")
    shot("open", ["--open", "0"], title="Open media")
    shot("customize", ["--customize"], title="Customize controls")
    shot("onboarding", ["--onboarding"], title="Welcome to VFM")
    shot("subs", [wide, "--subs-search"], title="Vedio for me")
    for i in range(5):
        shot(f"sidebar{i}", [wide, "--sidebar", str(i)], title="Vedio for me")
if which in ("all", "fs"):
    # Every fullscreen route: the double-click preference, the F hotkey, and the startup
    # flag. Each should reach monitor size and cover it; probe_shots.py checks the padding.
    shot("fs-16x9-dbl", [wide], title="Vedio for me", dblclick=True)
    shot("fs-16x9-fkey", [wide], title="Vedio for me", hotkey_f=True)
    shot("fs-portrait", ["--fullscreen", port], title="Vedio for me")
    shot("fs-4x3", ["--fullscreen", four], title="Vedio for me")
    shot("fs-16x9-flag", ["--fullscreen", wide], title="Vedio for me")
if which in ("all", "small"):
    shot("small-player", [wide], title="Vedio for me", size=(900, 600))
    shot("small-library", ["--library"], title="Library", size=(900, 600))
kill_all()
