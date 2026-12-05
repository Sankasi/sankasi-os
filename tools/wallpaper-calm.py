#!/usr/bin/env python3
"""WP6: is the top of a wallpaper calm enough to sit under the glass bar and the first popover rows?

For each picture (3840x2160 or any 16:9 size): over the top band (the bar's 28 logical px and the first ~0.14 of the height) the rows may
change slowly from top to bottom (a gradient) but must be flat ACROSS: the standard deviation of the luminance along each row, after
removing the row's own slope, stays under MAX_ROW_STD levels (a dither of +-1 is about 1); and no row-to-row jump exceeds MAX_STEP levels
(8 px averages), i.e. no edge, ribbon or ring is behind the bar. The left strip (the sidebars, first 8 % of the width, from 0.3 H to 0.9 H)
is reported (its largest 64 px step); only a hard edge (MAX_SIDE_STEP) fails: the sidebars blur at the glass radius and have their own tint.

Usage: python3 tools/wallpaper-calm.py [files-or-dirs...]    (default: the sk-horizon/prism/bloom/strata pictures; needs Pillow)
Exit 1 when a picture is not calm.
"""
import glob
import os
import sys

from PIL import Image

MAX_ROW_STD = 2.2
MAX_STEP = 3.0
MAX_SIDE_STEP = 60.0   # only a hard edge: the sidebars blur at the glass radius and carry their own tint, so a band behind them is fine


def lumrows(im, y0, y1, x0=0, x1=None):
    w = im.size[0]
    x1 = x1 or w
    g = im.convert("L")
    out = []
    for y in range(y0, y1):
        row = list(g.crop((x0, y, x1, y + 1)).getdata()) if not hasattr(g, "get_flattened_data") else list(g.crop((x0, y, x1, y + 1)).get_flattened_data())
        out.append(row)
    return out


def measure(path):
    im = Image.open(path).convert("RGB")
    w, h = im.size
    top = int(h * 0.14)
    rows = lumrows(im, 0, top)
    worst_std = 0.0
    for row in rows:
        n = len(row)
        xs = range(n)
        mx, my = (n - 1) / 2.0, sum(row) / n
        den = sum((x - mx) ** 2 for x in xs)
        slope = sum((x - mx) * (v - my) for x, v in zip(xs, row)) / den
        resid = [v - (my + slope * (x - mx)) for x, v in zip(xs, row)]
        std = (sum(r * r for r in resid) / n) ** 0.5
        worst_std = max(worst_std, std)
    means = [sum(r) / len(r) for r in rows]
    blocks = [sum(means[i:i + 8]) / 8 for i in range(0, len(means) - 7, 8)]
    step = max(abs(a - b) for a, b in zip(blocks, blocks[1:]))
    side = lumrows(im, int(h * 0.30), int(h * 0.90), 0, int(w * 0.08))
    smeans = [sum(r) / len(r) for r in side]
    sblocks = [sum(smeans[i:i + 64]) / 64 for i in range(0, len(smeans) - 63, 64)]
    sstep = max(abs(a - b) for a, b in zip(sblocks, sblocks[1:])) if len(sblocks) > 1 else 0.0
    return worst_std, step, sstep


def main():
    args = sys.argv[1:]
    files = []
    for a in args or ["design/wallpapers"]:
        if os.path.isdir(a):
            files += sorted(glob.glob(os.path.join(a, "sk-horizon-*.png")) + glob.glob(os.path.join(a, "sk-prism-*.png")) + glob.glob(os.path.join(a, "sk-bloom-*.png")) + glob.glob(os.path.join(a, "sk-strata-*.png")))
        else:
            files.append(a)
    bad = 0
    for f in files:
        std, step, sstep = measure(f)
        ok = std <= MAX_ROW_STD and step <= MAX_STEP and sstep <= MAX_SIDE_STEP
        bad += not ok
        print(f"{'ok ' if ok else 'BUSY'} {os.path.basename(f):26} top row std {std:4.2f}  top step {step:4.2f}  sidebar step {sstep:5.2f}")
    sys.exit(1 if bad else 0)


main()
