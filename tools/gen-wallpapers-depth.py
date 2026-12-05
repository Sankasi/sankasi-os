#!/usr/bin/env python3
"""WP6: four more original default wallpapers with depth (design/wallpapers/sk-<family>-<dark|light>.png, 3840x2160, plus the
dynamic-<family>.png picker thumbnail), drawn by this script alone (fixed shapes, fixed seeds): no third-party art, CC0 with the repository.

  horizon  Obsidian palette: layered ridges under a luminous horizon, atmospheric perspective (far ridges pale, near ridges deep)
  prism    Obsidian palette: overlapping glass facets with lit edges, rising from the lower right
  bloom    Sankasi palette (coral, amber, teal): soft petal-shaped lobes of light round a warm core, low in the frame
  strata   Sankasi palette: smooth flowing bands with soft shadows, like layers of folded paper

Made to sit under the glass: every picture has a CALM top band (no detail behind the 28 px bar, the bar's blur and the first popover
rows) and a calm left edge (the Settings and Files sidebars), the picture's structure living in the lower two thirds. The shapes are
masked, not just placed there: a smoothstep ramp takes every detail layer to nothing at the top edge. A fine dither noise keeps the
gradients free of banding at 4K. Check them with tools/wallpaper-contrast.py (WCAG >= 4.5 for the bar and popover text under both themes)
and tools/wallpaper-calm.py (the top band and sidebar edge are smooth).

Usage: python3 tools/gen-wallpapers-depth.py [out_dir] [family...]      (needs Pillow; about a minute)
"""
import math
import os
import random
import sys

from PIL import Image, ImageChops, ImageDraw, ImageFilter

W, H = 3840, 2160
SW, SH = 960, 540          # soft glows are drawn at a quarter of the size and scaled up: they are blurs anyway
FAMILIES = ["horizon", "prism", "bloom", "strata"]


def hexc(h):
    h = h.lstrip("#")
    return tuple(int(h[i:i + 2], 16) for i in (0, 2, 4))


def lerp(a, b, t):
    return tuple(int(round(a[i] + (b[i] - a[i]) * t)) for i in range(3))


def smoothstep(e0, e1, x):
    t = max(0.0, min(1.0, (x - e0) / (e1 - e0)))
    return t * t * (3 - 2 * t)


def vgrad(stops):
    """stops: [(t, (r,g,b))] top to bottom -> a W x H image."""
    col = Image.new("RGB", (1, H))
    px = col.load()
    for y in range(H):
        t = y / (H - 1)
        for i in range(len(stops) - 1):
            t0, c0 = stops[i]
            t1, c1 = stops[i + 1]
            if t <= t1:
                px[0, y] = lerp(c0, c1, (t - t0) / (t1 - t0) if t1 > t0 else 0)
                break
        else:
            px[0, y] = stops[-1][1]
    return col.resize((W, H), Image.NEAREST)


def calm_mask(left):
    """255 where detail may show, fading to 0 at the top edge (the bar and the first popover rows) and, with `left`, to ~35 % at the left edge
    (the sidebars). Large opaque shapes (ridges, bands, facets) take only the top fade: they are calm in themselves, and dimming them at the
    left would show the glow behind. Fine detail (rim lines, rings) takes both. Built small, scaled up smoothly."""
    m = Image.new("L", (SW, SH))
    px = m.load()
    for y in range(SH):
        fy = smoothstep(0.03, 0.30, y / SH)
        for x in range(SW):
            fx = 0.30 + 0.70 * smoothstep(0.0, 0.13, x / SW) if left else 1.0
            px[x, y] = int(255 * fy * fx)
    return m.resize((W, H), Image.BICUBIC)


CALM = {}


def calm(left=True):
    if left not in CALM:
        CALM[left] = calm_mask(left)
    return CALM[left]


def put(base, layer_rgb, alpha_l, strength=1.0, left=True):
    """Composite `layer_rgb` over `base` through `alpha_l` ('L', calm-masked) at `strength`."""
    a = ImageChops.multiply(alpha_l, calm(left))
    if strength < 1.0:
        a = a.point(lambda v: int(v * strength))
    return Image.composite(layer_rgb, base, a)


def glow(cx, cy, rx, ry, colour, alpha):
    """A soft elliptical glow (centre/radii in 0..1 of the picture): returns (solid colour image, alpha mask)."""
    m = Image.new("L", (SW, SH), 0)
    ImageDraw.Draw(m).ellipse([(cx - rx) * SW, (cy - ry) * SH, (cx + rx) * SW, (cy + ry) * SH], fill=int(255 * alpha))
    m = m.filter(ImageFilter.GaussianBlur(min(rx * SW, ry * SH) * 0.62)).resize((W, H), Image.BICUBIC)
    return Image.new("RGB", (W, H), colour), m


def poly_mask(points, soft=0.0):
    """A polygon (normalised points) as a 4K 'L' mask, drawn at 2x and reduced for clean edges."""
    big = Image.new("L", (W * 2, H * 2), 0)
    ImageDraw.Draw(big).polygon([(x * W * 2, y * H * 2) for x, y in points], fill=255)
    m = big.resize((W, H), Image.LANCZOS)
    return m.filter(ImageFilter.GaussianBlur(soft)) if soft else m


def edge_mask(points, width=3.0, closed=True, soft=1.0):
    big = Image.new("L", (W * 2, H * 2), 0)
    pts = [(x * W * 2, y * H * 2) for x, y in points]
    if closed:
        pts = pts + [pts[0]]
    ImageDraw.Draw(big).line(pts, fill=255, width=int(width * 2), joint="curve")
    return big.resize((W, H), Image.LANCZOS).filter(ImageFilter.GaussianBlur(soft))


def lin_fill(c1, c2, x1, y1, x2, y2):
    """A W x H image fading c1 -> c2 along the line (x1,y1)-(x2,y2) (normalised)."""
    ramp = Image.linear_gradient("L").resize((W, H), Image.BICUBIC)       # 0 at the top .. 255 at the bottom
    ang = math.degrees(math.atan2((y2 - y1) * H, (x2 - x1) * W)) - 90.0
    big = ramp.rotate(-ang, resample=Image.BICUBIC, expand=False, fillcolor=0 if ang else 0)
    return Image.composite(Image.new("RGB", (W, H), c2), Image.new("RGB", (W, H), c1), big)


def dither(img):
    noise = Image.effect_noise((W // 2, H // 2), 6).resize((W, H), Image.NEAREST)
    noise = noise.point(lambda v: (v - 128) // 40 + 128).convert("RGB")
    return ImageChops.add(img, noise, 1, -128)


# ---------------------------------------------------------------------------------------------------------- horizon
def ridge_points(rnd, base_y, amp, n=3):
    ph = [rnd.uniform(0, 6.28) for _ in range(n)]
    fr = [rnd.uniform(0.9, 1.4) * (k + 1) for k in range(n)]
    pts = []
    for i in range(161):
        x = i / 160.0
        y = base_y + amp * sum(math.sin(x * math.pi * 2 * fr[k] + ph[k]) / (k + 1.3) for k in range(n)) / 1.6
        pts.append((x, y))
    return pts


def horizon(dark):
    rnd = random.Random("horizon-2026")
    if dark:
        img = vgrad([(0, hexc("#080B10")), (0.30, hexc("#0C1219")), (0.55, hexc("#12202F")), (0.66, hexc("#1B3552")), (1.0, hexc("#090E15"))])
        glows = [(0.50, 0.66, 0.58, 0.11, hexc("#3F7BD9"), 0.55), (0.50, 0.665, 0.30, 0.035, hexc("#9CC4FF"), 0.38), (0.80, 0.665, 0.20, 0.05, hexc("#2FB8B0"), 0.20)]
        far, near = hexc("#18304A"), hexc("#04070B")
        rim, rim_a = hexc("#5C93E6"), 0.36
    else:
        img = vgrad([(0, hexc("#F7F9FD")), (0.35, hexc("#E9EFF8")), (0.58, hexc("#D8E4F6")), (0.66, hexc("#C6DAF6")), (1.0, hexc("#E7EDF7"))])
        glows = [(0.50, 0.66, 0.58, 0.11, hexc("#9CC0F2"), 0.60), (0.50, 0.665, 0.30, 0.035, hexc("#FFFFFF"), 0.75), (0.80, 0.665, 0.20, 0.05, hexc("#9EE0DA"), 0.35)]
        far, near = hexc("#D2DFF3"), hexc("#8FA9D2")
        rim, rim_a = hexc("#FFFFFF"), 0.85
    for cx, cy, rx, ry, c, a in glows:
        solid, m = glow(cx, cy, rx, ry, c, a)
        img = put(img, solid, m)
    n = 6
    for i in range(n):
        t = i / (n - 1)
        base_y = 0.665 + t * 0.27
        amp = 0.045 + 0.075 * t
        pts = ridge_points(rnd, base_y, amp, 3)
        poly = pts + [(1.02, 1.05), (-0.02, 1.05)]
        body = poly_mask(poly)
        col_top = lerp(far, near, t)
        col_bot = lerp(far, near, min(1.0, t + 0.25))
        fill = lin_fill(col_top, col_bot, 0.5, base_y - 0.04, 0.5, 1.0)
        img = put(img, fill, body, 0.94, left=False)
        rim_m = edge_mask(pts, width=3.2 - 1.2 * t, closed=False, soft=1.2)
        img = put(img, Image.new("RGB", (W, H), rim), rim_m, rim_a * (1.0 - 0.55 * t))
    return img


# ------------------------------------------------------------------------------------------------------------- prism
PRISM = [
    # (normalised points, tone 0 deep .. 2 light): large shards fanning out from the lower right, overlapping so their alpha blends
    ([(0.40, 1.02), (1.02, 0.50), (1.02, 1.02)], 1),
    ([(0.52, 1.02), (1.02, 0.66), (0.86, 1.02)], 2),
    ([(0.24, 1.02), (0.92, 0.58), (0.62, 1.02)], 0),
    ([(0.70, 0.74), (1.02, 0.44), (1.02, 0.80)], 2),
    ([(0.34, 0.96), (0.76, 0.68), (0.60, 1.02)], 1),
    ([(0.80, 0.90), (1.02, 0.70), (1.02, 1.02)], 0),
    ([(0.10, 1.02), (0.50, 0.84), (0.30, 1.02)], 2),
]


def prism(dark):
    if dark:
        img = vgrad([(0, hexc("#090C11")), (0.4, hexc("#0D131D")), (1.0, hexc("#101A2A"))])
        tones = [(hexc("#18305A"), hexc("#0B1830")), (hexc("#235A86"), hexc("#10304F")), (hexc("#3A86A8"), hexc("#16445E"))]
        edge, edge_a, alpha = hexc("#B9D4FF"), 0.30, 0.55
        leaks = [(0.86, 0.86, 0.34, 0.20, hexc("#4A94F0"), 0.32), (0.66, 0.97, 0.30, 0.10, hexc("#35C0C8"), 0.22)]
        shadow, shadow_a = (0, 0, 0), 0.34
    else:
        img = vgrad([(0, hexc("#F6F9FD")), (0.4, hexc("#EAF0FA")), (1.0, hexc("#DCE7F6"))])
        tones = [(hexc("#C2D6F4"), hexc("#E6EEFA")), (hexc("#D6E5F8"), hexc("#F2F7FD")), (hexc("#E9F2FC"), hexc("#FBFDFF"))]
        edge, edge_a, alpha = hexc("#FFFFFF"), 0.95, 0.62
        leaks = [(0.86, 0.86, 0.34, 0.20, hexc("#9CC4F5"), 0.45), (0.66, 0.97, 0.30, 0.10, hexc("#A8E2E6"), 0.35)]
        shadow, shadow_a = hexc("#6C86B4"), 0.20
    for g in leaks:
        solid, m = glow(*g)
        img = put(img, solid, m, left=False)
    # out-of-focus shards behind: the depth of field
    far = Image.new("L", (W, H), 0)
    far_d = ImageDraw.Draw(far)
    for pts in ([(0.30, 1.02), (0.74, 0.60), (0.55, 1.02)], [(0.58, 0.96), (1.02, 0.56), (1.02, 0.96)]):
        far_d.polygon([(x * W, y * H) for x, y in pts], fill=110)
    far = far.filter(ImageFilter.GaussianBlur(34))
    img = put(img, Image.new("RGB", (W, H), tones[1][0]), far, 0.6, left=False)
    for k, (pts, tone) in enumerate(PRISM):
        c1, c2 = tones[tone]
        xs = [p[0] for p in pts]
        ys = [p[1] for p in pts]
        fill = lin_fill(c1, c2, max(xs), min(ys), min(xs), max(ys))
        sh = poly_mask([(x - 0.004, y - 0.012) for x, y in pts], soft=30)
        img = put(img, Image.new("RGB", (W, H), shadow), sh, shadow_a, left=False)
        img = put(img, fill, poly_mask(pts, soft=0.6), alpha, left=False)
        img = put(img, Image.new("RGB", (W, H), edge), edge_mask(pts, width=2.6, soft=1.0), edge_a, left=False)
    return img


# ------------------------------------------------------------------------------------------------------------- bloom
def petal_mask(cx, cy, ang, length, width, a):
    """A teardrop petal (narrow at the core, round at the tip) pointing along `ang`, centre of the base at (cx, cy) (0..1), soft."""
    big = Image.new("L", (SW * 2, SH * 2), 0)
    d = ImageDraw.Draw(big)
    ux, uy = math.cos(ang), math.sin(ang) * (SH / SW) * 0.0 + math.sin(ang)
    bx, by = cx * SW * 2, cy * SH * 2
    steps = 40
    for i in range(steps):
        t = i / (steps - 1)
        r = width * SW * 2 * (0.15 + 0.85 * math.sin(min(1.0, t * 1.15) * math.pi * 0.5) ** 1.3) * (1.0 - 0.35 * t * t)
        px, py = bx + ux * length * SW * 2 * t, by + uy * length * SW * 2 * t * 0.62
        d.ellipse([px - r, py - r * 0.72, px + r, py + r * 0.72], fill=int(255 * a))
    return big.filter(ImageFilter.GaussianBlur(30)).resize((SW, SH), Image.LANCZOS)


def bloom(dark):
    cx, cy = 0.66, 0.80
    if dark:
        img = vgrad([(0, hexc("#0F0B0A")), (0.45, hexc("#17100E")), (1.0, hexc("#27150F"))])
        cols = [hexc("#F05A38"), hexc("#F08A3C"), hexc("#F5C06A"), hexc("#F08A3C"), hexc("#F05A38"), hexc("#D24E7C"), hexc("#58B4AC"), hexc("#D24E7C")]
        a_petal, core = 0.70, (hexc("#FFD9B0"), 0.34)
        screen = True
    else:
        img = vgrad([(0, hexc("#FEF8F2")), (0.5, hexc("#FCEFE3")), (1.0, hexc("#F9E3D2"))])
        cols = [lerp(hexc(c), (255, 255, 255), 0.40) for c in ("#F05A38", "#F08A3C", "#F5C06A", "#F08A3C", "#F05A38", "#D24E7C", "#58B4AC", "#D24E7C")]
        a_petal, core = 0.85, (hexc("#FFF3E4"), 0.75)
        screen = False
    n = len(cols)
    for k, c in enumerate(cols):
        ang = 2 * math.pi * k / n - math.pi / 2 + 0.2
        m = petal_mask(cx, cy, ang, 0.27, 0.080, a_petal)
        # petals fan out above the horizon more than below it: the lower half of the flower runs off the bottom edge
        mask = Image.new("L", (SW, SH), 0)
        mask.paste(m)
        mask = mask.resize((W, H), Image.BICUBIC)
        layer = Image.new("RGB", (W, H), c)
        if screen:
            a = ImageChops.multiply(mask, calm(False))
            img = Image.composite(ImageChops.screen(img, layer), img, a)
        else:
            img = put(img, layer, mask, left=False)
    solid, m = glow(cx, cy, 0.17, 0.10, core[0], core[1])
    img = put(img, solid, m, left=False)
    solid, m = glow(cx, cy, 0.07, 0.04, hexc("#FFFFFF"), 0.45 if dark else 0.55)
    img = put(img, solid, m, left=False)
    ring = Image.new("L", (W * 2, H * 2), 0)
    r = 0.27 * W * 2
    ImageDraw.Draw(ring).ellipse([cx * W * 2 - r, cy * H * 2 - r * 0.62, cx * W * 2 + r, cy * H * 2 + r * 0.62], outline=255, width=3)
    ring = ring.resize((W, H), Image.LANCZOS).filter(ImageFilter.GaussianBlur(1.1))
    img = put(img, Image.new("RGB", (W, H), hexc("#FFFFFF") if dark else hexc("#F05A38")), ring, 0.12 if dark else 0.14)
    return img


# ------------------------------------------------------------------------------------------------------------ strata
def band_curve(y0, amp, ph, fr, n=161):
    return [(i / (n - 1), y0 + amp * math.sin(i / (n - 1) * math.pi * 2 * fr + ph) + 0.35 * amp * math.sin(i / (n - 1) * math.pi * 2 * fr * 2.3 + ph * 1.7)) for i in range(n)]


def strata(dark):
    rnd = random.Random("strata-2026")
    if dark:
        img = vgrad([(0, hexc("#0E0A0A")), (0.5, hexc("#1A100E")), (1.0, hexc("#2B1612"))])
        left, mid, right = hexc("#B5421F"), hexc("#C8702C"), hexc("#2B7F7A")
        shadow_c, shadow_a = hexc("#0A0505"), 0.42
        hi, hi_a = hexc("#FFB48F"), 0.30
        alpha = 0.90
        for g in [(0.30, 0.86, 0.50, 0.22, hexc("#D2542C"), 0.34), (0.82, 0.90, 0.40, 0.18, hexc("#2FA39C"), 0.26)]:
            solid, m = glow(*g)
            img = put(img, solid, m, left=False)
    else:
        img = vgrad([(0, hexc("#FEF8F2")), (0.5, hexc("#FCF0E4")), (1.0, hexc("#F8E6D6"))])
        left, mid, right = hexc("#F5967A"), hexc("#F6B87A"), hexc("#8CD0C8")
        shadow_c, shadow_a = hexc("#C07A5A"), 0.28
        hi, hi_a = hexc("#FFFFFF"), 0.85
        alpha = 0.92
    n = 6
    for i in range(n):
        t = i / (n - 1)
        y0 = 0.55 + 0.085 * i
        amp = 0.020 + 0.016 * t
        up = band_curve(y0, amp, rnd.uniform(0, 6.28), rnd.uniform(0.55, 0.85))
        thick = 0.060 + 0.030 * t
        down = [(x, y + thick * (1.0 + 0.25 * math.sin(x * 5 + i))) for x, y in up]
        poly = up + down[::-1]
        body = poly_mask(poly)
        # a horizontal gradient: coral -> amber -> teal, shifted band by band
        shift = 0.12 * (i - 2)
        grad = Image.new("RGB", (W, 1))
        gp = grad.load()
        for x in range(W):
            u = max(0.0, min(1.0, x / W + shift))
            gp[x, 0] = lerp(left, mid, u / 0.5) if u < 0.5 else lerp(mid, right, (u - 0.5) / 0.5)
        grad = grad.resize((W, H), Image.NEAREST)
        sh = poly_mask([(x, y + 0.020) for x, y in poly], soft=34)
        img = put(img, Image.new("RGB", (W, H), shadow_c), sh, shadow_a, left=False)
        img = put(img, grad, body, alpha, left=False)
        img = put(img, Image.new("RGB", (W, H), hi), edge_mask(up, width=3.0, closed=False, soft=1.2), hi_a)
    return img


MAKERS = {"horizon": horizon, "prism": prism, "bloom": bloom, "strata": strata}


def dynamic_thumb(out, name):
    size = (1280, 720)
    light = Image.open(os.path.join(out, f"sk-{name}-light.png")).convert("RGB").resize(size, Image.LANCZOS)
    dark = Image.open(os.path.join(out, f"sk-{name}-dark.png")).convert("RGB").resize(size, Image.LANCZOS)
    mask = Image.new("L", size, 0)
    ImageDraw.Draw(mask).polygon([(size[0], 0), (size[0], size[1]), (size[0] * 0.35, size[1]), (size[0] * 0.65, 0)], fill=255)
    Image.composite(dark, light, mask).save(os.path.join(out, f"dynamic-{name}.png"), optimize=True)


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    out = args[0] if args and not args[0] in FAMILIES else "design/wallpapers"
    fams = [a for a in args if a in FAMILIES] or FAMILIES
    os.makedirs(out, exist_ok=True)
    for name in fams:
        for dark in (True, False):
            p = os.path.join(out, f"sk-{name}-{'dark' if dark else 'light'}.png")
            dither(MAKERS[name](dark)).save(p, optimize=True)
            print("wrote", p, os.path.getsize(p) // 1024, "KiB", flush=True)
        dynamic_thumb(out, name)


if __name__ == "__main__":
    main()
