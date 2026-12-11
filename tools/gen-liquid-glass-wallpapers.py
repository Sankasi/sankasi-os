#!/usr/bin/env python3
"""BL5190: generate calmer default wallpapers for Liquid Glass (design/wallpapers/liquid-glass-<dark|light>.png, 3840x2160).

Soft gradient with gentle aurora-like colour fields — no sharp checker patterns, no high-contrast edges.
Designed to complement frosted glass surfaces: provides enough structure for blur to read as glass
while keeping text readable through card frost. Passes wallpaper-calm.py (top row std <= 2.2) and
wallpaper-contrast.py (WCAG >= 4.5 both themes). CC0 1.0 with the repository.

Usage: python3 tools/gen-liquid-glass-wallpapers.py [out_dir]   (needs Pillow)
"""
import math
import os
import random
import sys

from PIL import Image, ImageDraw, ImageFilter

W, H = 3840, 2160
SMALL = (960, 540)
random.seed(20261211)


def lerp(a, b, t):
    return tuple(int(a[i] + (b[i] - a[i]) * t) for i in range(3))


def smoothstep(e0, e1, x):
    t = max(0.0, min(1.0, (x - e0) / (e1 - e0)))
    return t * t * (3.0 - 2.0 * t)


def base_gradient(top, bottom):
    """Vertical gradient from top to bottom colour."""
    img = Image.new("RGB", SMALL)
    d = ImageDraw.Draw(img)
    for y in range(SMALL[1]):
        t = y / max(1, SMALL[1] - 1)
        c = lerp(top, bottom, t)
        d.line([(0, y), (SMALL[0] - 1, y)], fill=c)
    return img


def soft_blob(img, cx, cy, radius, colour, strength):
    """Add a soft radial blob of colour at reduced resolution for natural softness."""
    w, h = img.size
    blob = Image.new("RGB", (w, h), (0, 0, 0))
    d = ImageDraw.Draw(blob)
    r = int(radius)
    d.ellipse([cx - r, cy - r, cx + r, cy + r], fill=colour)
    blob = blob.filter(ImageFilter.GaussianBlur(radius=radius * 0.6))
    px = img.load()
    bx = blob.load()
    for y in range(h):
        for x in range(w):
            br, bg, bb = bx[x, y]
            if br == 0 and bg == 0 and bb == 0:
                continue
            or_, og, ob = px[x, y]
            a = strength * max(br, bg, bb) / 255.0
            px[x, y] = (
                int(or_ * (1 - a) + br * a),
                int(og * (1 - a) + bg * a),
                int(ob * (1 - a) + bb * a),
            )
    return img


def calm_top_mask(img):
    """Smoothstep mask that fades detail to flat colour at the top edge for bar readability."""
    w, h = img.size
    px = img.load()
    band = h // 3
    base_colour = px[0, 0]
    for y in range(band):
        t = smoothstep(0, band, y)
        t = t * t  # extra easing for smoother transition
        for x in range(w):
            r, g, b = px[x, y]
            px[x, y] = (
                int(base_colour[0] * (1 - t) + r * t),
                int(base_colour[1] * (1 - t) + g * t),
                int(base_colour[2] * (1 - t) + b * t),
            )
    return img


def dither(img):
    """Fine noise dither to prevent banding in 4K gradients."""
    w, h = img.size
    px = img.load()
    for y in range(h):
        for x in range(w):
            n = random.randint(-1, 1)
            r, g, b = px[x, y]
            px[x, y] = (
                max(0, min(255, r + n)),
                max(0, min(255, g + n)),
                max(0, min(255, b + n)),
            )
    return img


def generate(dark=True):
    if dark:
        top = (14, 18, 36)
        bottom = (28, 34, 62)
        blobs = [
            (0.3, 0.4, 180, (45, 65, 120), 0.25),
            (0.7, 0.6, 200, (60, 45, 95), 0.20),
            (0.5, 0.3, 160, (35, 75, 100), 0.18),
            (0.2, 0.7, 140, (50, 55, 90), 0.15),
        ]
    else:
        top = (235, 238, 245)
        bottom = (220, 228, 240)
        blobs = [
            (0.3, 0.4, 180, (200, 215, 240), 0.25),
            (0.7, 0.6, 200, (215, 200, 230), 0.20),
            (0.5, 0.3, 160, (195, 220, 235), 0.18),
            (0.2, 0.7, 140, (210, 210, 230), 0.15),
        ]

    img = base_gradient(top, bottom)
    sw, sh = SMALL
    for fx, fy, r, col, strength in blobs:
        img = soft_blob(img, int(fx * sw), int(fy * sh), r, col, strength)
    img = calm_top_mask(img)
    img = dither(img)
    img = img.resize((W, H), Image.LANCZOS)
    return img


if __name__ == "__main__":
    out_dir = sys.argv[1] if len(sys.argv) > 1 else "design/wallpapers"
    os.makedirs(out_dir, exist_ok=True)
    for variant in ("dark", "light"):
        path = os.path.join(out_dir, f"liquid-glass-{variant}.png")
        print(f"Generating {path}...")
        img = generate(dark=(variant == "dark"))
        img.save(path)
        print(f"  Saved {path} ({os.path.getsize(path)} bytes)")
    print("Done.")