#!/usr/bin/env python3
"""WP: measure the contrast of bar and popover text over each wallpaper, as the glass draws it.

For each picture (3840x2160 or any 16:9 size) take the top-bar strip (28 logical px, 2x) and a popover-sized region
under it, blur it like the glass does (BAR_BLUR_RADIUS 36 logical), boost saturation 1.3, lay the theme's glass tint over
it at 0.65 (tools: compositor/src/shell/glass.rs, BL710), and compare the text colour of that theme with the worst
pixel (the 2nd/98th percentile) of the result. WCAG contrast must be >= 4.5 for the matching theme (dark wallpaper under
the dark theme, light under light) and for the opposite one, since any picture can be chosen under either theme.

Usage: python3 tools/wallpaper-contrast.py [--min 4.5] [dir-or-files...]   (default design/wallpapers; needs Pillow)
Exit 1 when a picture is under the minimum.
"""
import glob
import os
import sys

from PIL import Image, ImageFilter

THEMES = {  # glass tint (panel role) and text (fg) per theme, design/tokens.json
    "dark": ((0x15, 0x18, 0x1D), (0xF4, 0xF6, 0xF9)),
    "light": ((0xFB, 0xFC, 0xFD), (0x20, 0x24, 0x2B)),
}
TINT_ALPHA = 0.65


def lin(c):
    c /= 255.0
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def lum(rgb):
    return 0.2126 * lin(rgb[0]) + 0.7152 * lin(rgb[1]) + 0.0722 * lin(rgb[2])


def ratio(a, b):
    a, b = lum(a), lum(b)
    hi, lo = max(a, b), min(a, b)
    return (hi + 0.05) / (lo + 0.05)


def glass(img, box, scale):
    crop = img.crop(box).filter(ImageFilter.GaussianBlur(36 * scale / 2))
    px = list(crop.get_flattened_data()) if hasattr(crop, "get_flattened_data") else list(crop.getdata())
    out = []
    for r, g, b in px:
        l = 0.2126 * r + 0.7152 * g + 0.0722 * b
        out.append(tuple(max(0, min(255, l + (c - l) * 1.3)) for c in (r, g, b)))
    return out


def measure(path):
    img = Image.open(path).convert("RGB")
    w, h = img.size
    s = w / 1920.0  # pixels per logical px (the 4K picture drawn at 2x on a 1920 logical desktop)
    regions = {
        "bar": (0, 0, w, int(28 * s)),
        "popover": (int(w - 360 * s), int(28 * s), w, int(520 * s)),
    }
    res = {}
    for theme, (tint, fg) in THEMES.items():
        worst = 99.0
        for name, box in regions.items():
            comp = []
            for p in glass(img, box, s)[::37]:
                comp.append(tuple(TINT_ALPHA * tint[i] + (1 - TINT_ALPHA) * p[i] for i in range(3)))
            ls = sorted(lum(c) for c in comp)
            # the pixel text is least readable on: lightest for light text, darkest for dark text
            edge = ls[int(len(ls) * 0.98)] if theme == "dark" else ls[int(len(ls) * 0.02)]
            fl = lum(fg)
            hi, lo = max(edge, fl), min(edge, fl)
            worst = min(worst, (hi + 0.05) / (lo + 0.05))
        res[theme] = worst
    return res


def main():
    args = sys.argv[1:]
    minimum = 4.5
    if args[:1] == ["--min"]:
        minimum, args = float(args[1]), args[2:]
    files = []
    for a in args or ["design/wallpapers"]:
        files += sorted(glob.glob(os.path.join(a, "*.png")) + glob.glob(os.path.join(a, "*.jpg"))) if os.path.isdir(a) else [a]
    bad = 0
    for f in files:
        if "-1920" in f:
            continue
        r = measure(f)
        flag = "ok" if min(r.values()) >= minimum else "LOW"
        bad += flag == "LOW"
        print(f"{flag:3} {os.path.basename(f):32} dark-text {r['dark']:5.2f}  light-text {r['light']:5.2f}")
    sys.exit(1 if bad else 0)


main()
