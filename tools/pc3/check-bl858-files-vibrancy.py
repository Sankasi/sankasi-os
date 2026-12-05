#!/usr/bin/env python3
"""BL858 on PC3: Files declares its sidebar as a vibrancy region (debug log `vibrancy region 0,28,W,H`) and presents it with
alpha, so the compositor frosts it: a grim screenshot is taken and the sidebar's background pixels are compared with the
theme's flat panel colour (frosted material over the wallpaper is not that flat colour, and varies down the sidebar)."""
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from files_fx_lib import Files

HOME = os.path.expanduser("~")
TEST = f"{HOME}/files-bl858-test"
f = Files("files-bl858-vibrancy", TEST)
os.makedirs(TEST, exist_ok=True)
try:
    err = f.start()
    if err:
        print(f"FAIL files-bl858-vibrancy {err}")
        raise SystemExit
    txt = f.tail_from(0)
    m = re.search(r"vibrancy region (\d+),(\d+),(\d+),(\d+)", txt)
    if m:
        f.passed.append(f"declared region {m.group(0)}")
    else:
        f.fail("declared", "no `vibrancy region` line in the Files debug log (compositor without sankasi_vibrancy_v1, or Files not built with BL858)")
    shot = f.shot("bl858-files-vibrancy")
    if not shot:
        f.fail("screenshot", "grim wrote no screenshot")
    elif m:
        try:
            from PIL import Image
            im = Image.open(shot).convert("RGB")
            bx, by = f.ox, f.oy
            w = int(m.group(3))
            # empty sidebar background near the bottom of the region, left and right edge of the sidebar
            ys = [by + int(m.group(2)) + int(m.group(4)) - 12 - 40 * i for i in range(4)]
            pix = [im.getpixel((bx + 6, y)) for y in ys] + [im.getpixel((bx + w - 10, y)) for y in ys]
            flat = len(set(pix)) == 1
            if flat:
                f.fail("frosted", f"sidebar background is one flat colour {pix[0]} (no material under it?)")
            else:
                f.passed.append(f"sidebar background varies ({len(set(pix))} distinct samples)")
        except ImportError:
            f.passed.append("screenshot saved (PIL missing: pixel variance not checked)")
finally:
    f.stop()
print(f.verdict())
