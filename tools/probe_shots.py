"""Numeric audit of screenshots: black edge bands, coverage, and uniform-region checks."""
import os, sys
from PIL import Image

OUT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "docs", "compare")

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
    p = os.path.join(OUT, name)
    if not os.path.exists(p):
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

for n in sys.argv[1:] or sorted(f for f in os.listdir(OUT) if f.startswith("audit-")):
    report(n)
