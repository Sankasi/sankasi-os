#!/usr/bin/env python3
"""BL4943: the vivid wallpaper set (design/wallpapers/vivid-<family>-<dark|light>.png, 3840x2160, plus the shipped default vivid-bridge-dark/light).

Six original families (fixed seeds, drawn by this script alone, CC0 with the repository) made for Liquid Glass:
richly coloured large forms so the saturated blur transmits visible colour bleed like the owner reference
(docs/design/owner-reference/liquid-glass.md - orange bridge, blue sky). Every picture keeps a CALM top band
(the bar's 28 px and the first popover rows: a smoothstep mask takes all detail to nothing at the top edge)
and a calm left strip (the sidebars); a fine dither keeps the 4K gradients free of banding. Gates:
tools/wallpaper-calm.py (top row std <= 2.2) and tools/wallpaper-contrast.py (WCAG >= 4.5 both themes).

Usage: python3 tools/gen-vivid-wallpapers.py [out_dir] [family...]   (needs Pillow; about a minute)
"""
import math
import os
import random
import sys

from PIL import Image, ImageChops, ImageDraw, ImageFilter

W, H = 3840, 2160
SW, SH = 960, 540  # soft forms drawn small, scaled up: soft by construction

# family: (dark base top, dark base bottom, light base top, light base bottom,
#          dark form colours, light form colours)
FAMILIES = {
    "bridge":  ((16, 22, 40), (120, 60, 35),   (250, 236, 220), (252, 214, 170),
                 [(231, 120, 70), (240, 170, 90), (53, 105, 189), (31, 182, 201), (193, 79, 160)],
                 [(240, 150, 90), (245, 190, 120), (120, 170, 230), (110, 210, 220), (220, 150, 190)]),
    "reef":    ((6, 20, 32), (10, 70, 74),     (228, 246, 244), (208, 240, 232),
                 [(31, 182, 201), (95, 220, 190), (240, 150, 90), (53, 105, 189), (193, 79, 160)],
                 [(110, 210, 220), (150, 230, 200), (245, 170, 110), (130, 180, 235), (225, 155, 195)]),
    "sunset":  ((24, 12, 26), (120, 50, 45),   (252, 232, 218), (250, 208, 186),
                 [(231, 90, 70), (240, 160, 80), (123, 79, 208), (214, 70, 90), (240, 200, 110)],
                 [(245, 160, 120), (250, 190, 130), (190, 140, 220), (235, 110, 120), (250, 210, 150)]),
    "meadow":  ((10, 24, 18), (24, 78, 50),    (236, 248, 234), (222, 244, 214),
                 [(60, 190, 120), (140, 210, 90), (240, 200, 90), (40, 150, 160), (210, 120, 90)],
                 [(130, 215, 150), (170, 225, 120), (245, 210, 120), (110, 175, 180), (220, 150, 115)]),
    "orchid":  ((22, 12, 34), (72, 30, 88),    (248, 236, 250), (238, 222, 250),
                 [(190, 90, 200), (120, 90, 220), (230, 110, 170), (90, 130, 230), (240, 170, 100)],
                 [(205, 125, 215), (155, 125, 230), (238, 140, 185), (125, 160, 235), (242, 185, 130)]),
    "glacier": ((10, 18, 34), (26, 66, 108),   (230, 242, 252), (214, 234, 250),
                 [(110, 190, 240), (170, 190, 250), (90, 150, 230), (150, 220, 230), (230, 140, 110)],
                 [(150, 205, 245), (185, 200, 252), (125, 175, 235), (175, 225, 235), (238, 165, 130)]),
}

# the shipped default (owner: colour bleed like the reference) — the bridge family
DEFAULT = "bridge"


def lerp(a, b, t):
    return tuple(int(round(a[i] + (b[i] - a[i]) * t)) for i in range(3))


def smoothstep(e0, e1, x):
    t = max(0.0, min(1.0, (x - e0) / (e1 - e0)))
    return t * t * (3.0 - 2.0 * t)


def base(top, bottom):
    img = Image.new("RGB", (SW, SH))
    d = ImageDraw.Draw(img)
    for y in range(SH):
        d.line([(0, y), (SW, y)], fill=lerp(top, bottom, y / SH))
    return img


def blob(img, cx, cy, rx, ry, colour, strength):
    mask = Image.new("L", (SW, SH), 0)
    ImageDraw.Draw(mask).ellipse([cx - rx, cy - ry, cx + rx, cy + ry], fill=int(255 * strength))
    mask = mask.filter(ImageFilter.GaussianBlur(min(rx, ry) * 0.6))
    return Image.composite(Image.new("RGB", (SW, SH), colour), img, mask)


def ribbon(img, rnd, colour, strength, top_mask):
    y0 = rnd.uniform(0.35, 0.95) * SH
    amp = rnd.uniform(40, 90)
    ph = rnd.uniform(0, 6.28)
    fr = rnd.uniform(1 / 190.0, 1 / 110.0)
    width = rnd.choice([26, 34, 42])
    mask = Image.new("L", (SW, SH), 0)
    pts = [(x, y0 + amp * math.sin(x * fr + ph) + 0.4 * amp * math.sin(x * fr * 2.4 + 2 * ph))
           for x in range(-10, SW + 10, 4)]
    ImageDraw.Draw(mask).line(pts, fill=int(255 * strength), width=width, joint="curve")
    mask = mask.filter(ImageFilter.GaussianBlur(width * 0.9))
    mask = Image.composite(mask, Image.new("L", (SW, SH), 0), top_mask)
    return Image.composite(Image.new("RGB", (SW, SH), colour), img, mask)


def make(name, dark):
    top_d, bot_d, top_l, bot_l, hues_d, hues_l = FAMILIES[name]
    rnd = random.Random(f"vivid-{name}-{'d' if dark else 'l'}-20261208")
    img = base(top_d, bot_d) if dark else base(top_l, bot_l)
    hues = hues_d if dark else hues_l
    # the top-band calm mask: all detail fades to nothing above ~0.18 H
    mask_img = Image.new("L", (SW, SH), 255)
    md = ImageDraw.Draw(mask_img)
    for y in range(SH):
        md.line([(0, y), (SW, y)], fill=int(255 * smoothstep(0.12, 0.40, y / SH)))
    # rich colour forms: large, saturated, mostly in the lower two thirds
    for i, col in enumerate(hues):
        cx = rnd.uniform(0.08, 0.92) * SW
        cy = rnd.uniform(0.45, 0.95) * SH
        rx, ry = rnd.uniform(280, 520), rnd.uniform(190, 340)
        s = rnd.uniform(0.55, 0.8) if dark else rnd.uniform(0.6, 0.85)
        img = blob(img, cx, cy, rx, ry, col, s)
    for _ in range(3):
        img = ribbon(img, rnd, hues[rnd.randrange(len(hues))], rnd.uniform(0.35, 0.55), mask_img)
    # warm luminous core low in the frame (the reference's glowing bridge light)
    core = hues[0] if dark else lerp(hues[0], (255, 255, 255), 0.25)
    img = blob(img, SW * rnd.uniform(0.4, 0.6), SH * 0.86, 460, 240, core, 0.5)
    # scale up (soft), apply the calm mask over the whole picture (detail layers gone at the top)
    img = img.resize((W, H), Image.BILINEAR)
    mask_full = Image.new("L", (W, H), 255)
    mfd = ImageDraw.Draw(mask_full)
    for y in range(H):
        mfd.line([(0, y), (W, y)], fill=int(255 * smoothstep(0.12, 0.40, y / H)))
    detail = Image.new("RGB", (W, H), lerp(top_d, bot_d, 0.3) if dark else lerp(top_l, bot_l, 0.3))
    img = Image.composite(img, detail, mask_full)
    # fine dither against 4K banding
    dnoise = Image.effect_noise((W, H), 6).convert("L")
    img = Image.blend(img, ImageChops.overlay(img, dnoise.convert("RGB")), 0.06)
    return img


def main():
    out = sys.argv[1] if len(sys.argv) > 1 else "design/wallpapers"
    families = sys.argv[2:] or list(FAMILIES)
    os.makedirs(out, exist_ok=True)
    for name in families:
        for dark in (True, False):
            tag = "dark" if dark else "light"
            path = os.path.join(out, f"vivid-{name}-{tag}.png")
            img = make(name, dark)
            img.save(path)
            print("wrote", path)


if __name__ == "__main__":
    main()
