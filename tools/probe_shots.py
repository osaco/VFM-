"""Numeric audit of screenshots: black edge bands, coverage, and uniform-region checks.

With no arguments it probes everything audit_screens.py captured under testdata/audit-out.
Name a file to probe it, or give a bare name and it is looked up there first and then in
docs/compare, so curated phase screenshots can be checked too.
"""
import os, sys
from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SCRATCH = os.path.join(ROOT, "testdata", "audit-out")
CURATED = os.path.join(ROOT, "docs", "compare")

def resolve(name):
    if os.path.isabs(name) and os.path.exists(name):
        return name
    for d in (SCRATCH, CURATED):
        p = os.path.join(d, name)
        if os.path.exists(p):
            return p
    return None

def bands(img, axis, thr=10, edge=None):
    """Length of uniform-black band from each edge along `axis`."""
    w, h = img.size
    px = img.load()
    n = h if axis == "y" else w
    def black_line(i):
        if axis == "y":
            return all(max(px[x, i]) <= thr for x in range(0, w, 3))
        return all(max(px[i, y]) <= thr for y in range(0, h, 3))
    top = 0
    while top < n and black_line(top):
        top += 1
    bot = 0
    while bot < n and black_line(n - 1 - bot):
        bot += 1
    return top, bot

def report(name):
    p = resolve(name)
    if p is None:
        print(f"{name}: MISSING"); return
    img = Image.open(p).convert("RGB")
    w, h = img.size
    print(f"\n{name}  {w}x{h}")
    ty, by = bands(img, "y")
    lx, rx = bands(img, "x")
    print(f"  black bands: top={ty} bottom={by} (sum {ty+by}) | left={lx} right={rx} (sum {lx+rx})")
    # sample a grid to see how much of the frame is pure black
    px = img.load()
    black = tot = 0
    for y in range(0, h, 7):
        for x in range(0, w, 7):
            tot += 1
            if max(px[x, y]) <= 10:
                black += 1
    print(f"  pure-black coverage: {100*black/tot:.1f}%")

if sys.argv[1:]:
    for n in sys.argv[1:]:
        report(n)
else:
    names = sorted(os.listdir(SCRATCH)) if os.path.isdir(SCRATCH) else []
    if not names:
        print(f"nothing captured in {SCRATCH}; run tools/audit_screens.py first")
    for n in names:
        if n.endswith(".png"):
            report(n)
