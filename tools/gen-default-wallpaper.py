#!/usr/bin/env python3
"""BL698: generate the default wallpaper (compositor/assets/wallpapers/aurora.png), 3840x2160.

Self-generated from nothing but this script (random seed fixed), so it carries no third-party art and no licence: it is
released under CC0 1.0 together with the repository. Soft aurora-like colour fields plus ribbons and fine detail, so
the frosted glass of the top bar, popovers and title bars has real structure to blur and reads as glass over it (the
old default was a near-flat dark gradient where blur was invisible). Kept dark enough for light text.

Usage: python3 tools/gen-default-wallpaper.py [out.png]   (needs Pillow)
"""
import math
import random
import sys

from PIL import Image, ImageChops, ImageDraw, ImageFilter

W, H = 3840, 2160
SMALL = (960, 540)  # blobs are drawn small and scaled up: soft by construction
random.seed(20261126)


def lerp(a, b, t):
    return tuple(int(a[i] + (b[i] - a[i]) * t) for i in range(3))


def base():
    top, bottom = (9, 12, 28), (26, 18, 58)
    img = Image.new("RGB", SMALL)
    d = ImageDraw.Draw(img)
    for y in range(SMALL[1]):
        d.line([(0, y), (SMALL[0], y)], fill=lerp(top, bottom, y / SMALL[1]))
    return img


def blob(img, cx, cy, rx, ry, colour, strength):
    layer = Image.new("RGB", SMALL, (0, 0, 0))
    mask = Image.new("L", SMALL, 0)
    ImageDraw.Draw(mask).ellipse([cx - rx, cy - ry, cx + rx, cy + ry], fill=int(255 * strength))
    mask = mask.filter(ImageFilter.GaussianBlur(min(rx, ry) * 0.55))
    layer = Image.new("RGB", SMALL, colour)
    return Image.composite(layer, img, mask)


def ribbon(img, y0, amp, phase, colour, width, strength):
    mask = Image.new("L", SMALL, 0)
    d = ImageDraw.Draw(mask)
    pts = [(x, y0 + amp * math.sin(x / 150.0 + phase) + 0.4 * amp * math.sin(x / 61.0 + 2 * phase)) for x in range(-10, SMALL[0] + 10, 4)]
    d.line(pts, fill=int(255 * strength), width=width, joint="curve")
    mask = mask.filter(ImageFilter.GaussianBlur(width * 0.9))
    return Image.composite(Image.new("RGB", SMALL, colour), img, mask)


img = base()
# colour fields
for cx, cy, rx, ry, col, s in [
    (170, 120, 330, 230, (31, 182, 201), 0.38),   # teal
    (520, 360, 380, 260, (53, 105, 189), 0.48),   # blue
    (820, 150, 300, 220, (123, 79, 208), 0.42),   # violet
    (700, 470, 260, 170, (193, 79, 160), 0.30),   # magenta
    (60, 470, 260, 150, (231, 145, 94), 0.20),    # warm hint
    (430, 40, 250, 120, (95, 220, 190), 0.18),    # mint
]:
    img = blob(img, cx, cy, rx, ry, col, s)
# aurora ribbons
for y0, amp, ph, col, w, s in [
    (170, 55, 0.4, (110, 235, 215), 26, 0.34),
    (260, 70, 1.9, (150, 130, 255), 34, 0.30),
    (360, 45, 3.3, (90, 170, 255), 22, 0.26),
]:
    img = ribbon(img, y0, amp, ph, col, w, s)

img = img.resize((W, H), Image.LANCZOS)

# fine detail at full size: thin flowing lines and a scatter of points, so a blur has edges to soften
detail = Image.new("RGB", (W, H), (0, 0, 0))
d = ImageDraw.Draw(detail)
for k in range(14):
    y0 = random.uniform(0.05, 0.95) * H
    amp = random.uniform(30, 160)
    ph = random.uniform(0, 6.28)
    fr = random.uniform(0.0012, 0.0035)
    c = random.choice([(120, 200, 255), (180, 150, 255), (110, 240, 220), (255, 170, 210)])
    pts = [(x, y0 + amp * math.sin(x * fr + ph) + 0.35 * amp * math.sin(x * fr * 3.1 + ph * 2)) for x in range(0, W + 16, 16)]
    d.line(pts, fill=tuple(int(v * 0.17) for v in c), width=random.choice([2, 3, 4]), joint="curve")
for _ in range(260):
    x, y = random.randrange(W), random.randrange(H)
    r = random.choice([2, 2, 3, 4])
    v = random.randint(50, 120)
    d.ellipse([x - r, y - r, x + r, y + r], fill=(v, v, min(255, v + 40)))
# mid-scale shapes with crisp edges (translucent discs and rings, like bokeh): a blur at glass radius removes their
# edges, so it is plain to see what the glass does
for _ in range(40):
    x, y = random.randrange(W), random.randrange(H)
    r = random.choice([50, 70, 90, 120, 160])
    c = random.choice([(110, 200, 255), (170, 140, 255), (110, 240, 220), (255, 160, 210), (255, 200, 150)])
    a = random.uniform(0.07, 0.13)
    col = tuple(int(v * a) for v in c)
    if random.random() < 0.5:
        d.ellipse([x - r, y - r, x + r, y + r], fill=col)
    else:
        d.ellipse([x - r, y - r, x + r, y + r], outline=tuple(min(255, v * 2) for v in col), width=max(3, r // 14))
detail = detail.filter(ImageFilter.GaussianBlur(1.2))
img = ImageChops.add(img, detail)

out = sys.argv[1] if len(sys.argv) > 1 else "compositor/assets/wallpapers/aurora.png"
img.save(out, optimize=True)
print("wrote", out, img.size)
