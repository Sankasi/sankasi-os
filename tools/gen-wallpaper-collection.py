#!/usr/bin/env python3
"""WP: generate the Sankasi wallpaper collection (design/wallpapers/sk-<family>-<dark|light>.png), 3840x2160.

Eight families, each in a dark and a light variant (plus a `dynamic-<family>` entry that shows the light one by day and the dark one at night), drawn by this script alone (fixed seeds): no third-party art, no
licence, CC0 1.0 with the repository. Soft colour fields, flowing ribbons and a little crisp detail (rings, points,
thin lines) so the frosted glass of the bar, popovers and windows has structure to blur. Dark ones stay dark enough for
light text, light ones pale enough for dark text. A fine noise dithers the gradients (no banding at 4K).

Usage: python3 tools/gen-wallpaper-collection.py [out_dir] [--thumbs]  (--thumbs: only the dynamic-<family> pictures)   (needs Pillow)
"""
import math
import os
import random
import sys

from PIL import Image, ImageChops, ImageDraw, ImageFilter

W, H = 3840, 2160
SMALL = (960, 540)

# family: (dark base top, dark base bottom, light base top, light base bottom, accent colours (blob/ribbon hues))
FAMILIES = {
    "dusk":    ((11, 12, 32), (38, 20, 66),  (238, 232, 252), (252, 226, 236), [(123, 79, 208), (193, 79, 160), (53, 105, 189), (231, 145, 94)]),
    "lagoon":  ((6, 18, 30),  (8, 44, 58),   (228, 244, 248), (214, 240, 236), [(31, 182, 201), (53, 105, 189), (95, 220, 190), (60, 140, 220)]),
    "ember":   ((22, 10, 12), (58, 22, 20),  (252, 238, 226), (252, 222, 210), [(231, 120, 70), (214, 70, 90), (240, 180, 90), (170, 60, 120)]),
    "meadow":  ((8, 20, 16),  (20, 48, 34),  (234, 246, 232), (244, 248, 220), [(60, 170, 110), (140, 200, 90), (40, 140, 150), (210, 200, 90)]),
    "orchid":  ((20, 10, 28), (46, 18, 56),  (248, 232, 248), (240, 228, 252), [(190, 90, 200), (120, 90, 220), (230, 110, 170), (90, 130, 230)]),
    "slate":   ((12, 15, 19), (28, 34, 42),  (236, 240, 244), (222, 228, 236), [(110, 130, 160), (80, 110, 150), (140, 150, 170), (70, 130, 160)]),
    "glacier": ((8, 16, 28),  (18, 40, 66),  (232, 242, 252), (222, 236, 250), [(110, 190, 240), (150, 210, 250), (90, 150, 230), (170, 190, 250)]),
    "sand":    ((26, 20, 14), (56, 42, 30),  (250, 242, 228), (246, 232, 212), [(214, 160, 90), (190, 120, 80), (230, 190, 120), (160, 130, 110)]),
}


def lerp(a, b, t):
    return tuple(int(a[i] + (b[i] - a[i]) * t) for i in range(3))


def base(top, bottom):
    img = Image.new("RGB", SMALL)
    d = ImageDraw.Draw(img)
    for y in range(SMALL[1]):
        d.line([(0, y), (SMALL[0], y)], fill=lerp(top, bottom, y / SMALL[1]))
    return img


def blob(img, cx, cy, rx, ry, colour, strength):
    mask = Image.new("L", SMALL, 0)
    ImageDraw.Draw(mask).ellipse([cx - rx, cy - ry, cx + rx, cy + ry], fill=int(255 * strength))
    mask = mask.filter(ImageFilter.GaussianBlur(min(rx, ry) * 0.55))
    return Image.composite(Image.new("RGB", SMALL, colour), img, mask)


def ribbon(img, rnd, colour, strength):
    y0 = rnd.uniform(0.2, 0.85) * SMALL[1]
    amp = rnd.uniform(35, 80)
    ph = rnd.uniform(0, 6.28)
    fr = rnd.uniform(1 / 190.0, 1 / 110.0)
    width = rnd.choice([22, 28, 34])
    mask = Image.new("L", SMALL, 0)
    pts = [(x, y0 + amp * math.sin(x * fr + ph) + 0.4 * amp * math.sin(x * fr * 2.4 + 2 * ph)) for x in range(-10, SMALL[0] + 10, 4)]
    ImageDraw.Draw(mask).line(pts, fill=int(255 * strength), width=width, joint="curve")
    mask = mask.filter(ImageFilter.GaussianBlur(width * 0.9))
    return Image.composite(Image.new("RGB", SMALL, colour), img, mask)


def make(name, dark):
    top_d, bot_d, top_l, bot_l, hues = FAMILIES[name]
    rnd = random.Random(f"{name}-{'d' if dark else 'l'}-20261126")
    img = base(top_d, bot_d) if dark else base(top_l, bot_l)
    # colour fields: strong on dark, pastel on light
    for i, col in enumerate(hues):
        cx = rnd.uniform(0.05, 0.95) * SMALL[0]
        cy = rnd.uniform(0.05, 0.95) * SMALL[1]
        rx, ry = rnd.uniform(240, 420), rnd.uniform(160, 280)
        s = rnd.uniform(0.32, 0.5) if dark else rnd.uniform(0.35, 0.55)
        if not dark:
            col = lerp(col, (255, 255, 255), 0.35)
        img = blob(img, cx, cy, rx, ry, col, s)
    for i in range(3):
        col = hues[i % len(hues)]
        col = lerp(col, (255, 255, 255), 0.35 if dark else 0.6)
        img = ribbon(img, rnd, col, 0.28 if dark else 0.4)
    img = img.resize((W, H), Image.LANCZOS)

    # crisp detail at full size so a blur at glass radius has edges to soften
    detail = Image.new("RGB", (W, H), (0, 0, 0))
    d = ImageDraw.Draw(detail)
    for _ in range(12):
        y0 = rnd.uniform(0.05, 0.95) * H
        amp = rnd.uniform(30, 160)
        ph = rnd.uniform(0, 6.28)
        fr = rnd.uniform(0.0012, 0.0035)
        c = rnd.choice(hues)
        pts = [(x, y0 + amp * math.sin(x * fr + ph) + 0.35 * amp * math.sin(x * fr * 3.1 + ph * 2)) for x in range(0, W + 16, 16)]
        d.line(pts, fill=tuple(int(v * 0.2) for v in c), width=rnd.choice([2, 3, 4]), joint="curve")
    for _ in range(36):
        x, y = rnd.randrange(W), rnd.randrange(H)
        r = rnd.choice([50, 70, 90, 120, 160])
        c = rnd.choice(hues)
        a = rnd.uniform(0.08, 0.14)
        col = tuple(int(v * a) for v in c)
        if rnd.random() < 0.5:
            d.ellipse([x - r, y - r, x + r, y + r], fill=col)
        else:
            d.ellipse([x - r, y - r, x + r, y + r], outline=tuple(min(255, v * 2) for v in col), width=max(3, r // 14))
    detail = detail.filter(ImageFilter.GaussianBlur(1.2))
    img = ImageChops.add(img, detail) if dark else ImageChops.subtract(img, detail.point(lambda v: v // 2))

    # dither: +-1 level noise (small blocks so the PNG stays compact)
    noise = Image.effect_noise((W // 2, H // 2), 6).resize((W, H), Image.NEAREST)
    noise = noise.point(lambda v: (v - 128) // 40 + 128).convert("RGB")
    img = ImageChops.add(img, noise, 1, -128)
    return img


def dynamic_thumb(out, name):
    """dynamic-<family>.png: the picture Settings lists for the time-of-day wallpaper (the compositor shows the light
    variant 07:00-19:00 and the dark one otherwise): the light picture with the dark one under a diagonal."""
    size = (1280, 720)
    light = Image.open(os.path.join(out, f"sk-{name}-light.png")).convert("RGB").resize(size, Image.LANCZOS)
    dark = Image.open(os.path.join(out, f"sk-{name}-dark.png")).convert("RGB").resize(size, Image.LANCZOS)
    mask = Image.new("L", size, 0)
    ImageDraw.Draw(mask).polygon([(size[0], 0), (size[0], size[1]), (size[0] * 0.35, size[1]), (size[0] * 0.65, 0)], fill=255)
    p = os.path.join(out, f"dynamic-{name}.png")
    Image.composite(dark, light, mask).save(p, optimize=True)
    print("wrote", p, os.path.getsize(p) // 1024, "KiB")


def main():
    out = sys.argv[1] if len(sys.argv) > 1 else "design/wallpapers"
    only_thumbs = "--thumbs" in sys.argv
    sys.argv = [a for a in sys.argv if a != "--thumbs"]
    out = sys.argv[1] if len(sys.argv) > 1 else "design/wallpapers"
    os.makedirs(out, exist_ok=True)
    for name in FAMILIES:
        if not only_thumbs:
            for dark in (True, False):
                p = os.path.join(out, f"sk-{name}-{'dark' if dark else 'light'}.png")
                make(name, dark).save(p, optimize=True)
                print("wrote", p, os.path.getsize(p) // 1024, "KiB")
        dynamic_thumb(out, name)


if __name__ == "__main__":
    main()
