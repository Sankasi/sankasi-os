#!/usr/bin/env python3
"""Generate the image assets of the Sankasi boot theme (Plymouth + GRUB) from code: the Sankasi logo at every scale tier, the
soft glow, the progress track and head spark, the glass password panel and field, a bullet dot and a lock glyph.

No text is ever drawn into an image: the brand name, prompts and messages are rendered live by Plymouth / GRUB.
Needs Pillow and rsvg-convert (dev tools; the PNGs are committed). Run: python3 tools/boot/gen_boot_theme.py
"""
import math
import os
import subprocess

from PIL import Image, ImageChops, ImageDraw, ImageFilter

import sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import prism      # the Frosted Prism artwork (BL1524)

ROOT = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
PLY = os.path.join(ROOT, "image", "boot-theme", "plymouth", "sankasi")
GRUB = os.path.join(ROOT, "image", "boot-theme", "grub", "sankasi")
TIERS = [100, 150, 200, 300]            # percent: the script picks the tier nearest the screen height / 1080
SS = 4

LOGO = os.path.join(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))), "design/brand/logo/sankasi-logo-1024.png")

def rr(size, box, radius, fill=None, outline=None, width=0):
    """Rounded rectangle on a supersampled RGBA canvas, returned at 1x (premultiplied-safe downsample)."""
    w, h = size
    im = Image.new("RGBA", (w * SS, h * SS), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    b = [v * SS for v in box]
    d.rounded_rectangle(b, radius=radius * SS, fill=fill, outline=outline, width=int(width * SS))
    return im

def down(im, size):
    return im.convert("RGBa").resize(size, Image.LANCZOS).convert("RGBA")

def radial(size, stops):
    """stops: [(t, (r,g,b,a))] with t in 0..1 from the centre to the edge."""
    w, h = size
    im = Image.new("RGBA", (w, h))
    px = im.load()
    cx, cy = (w - 1) / 2, (h - 1) / 2
    R = min(cx, cy) + 0.5
    for y in range(h):
        for x in range(w):
            t = min(1.0, math.hypot(x - cx, y - cy) / R)
            for i in range(len(stops) - 1):
                t0, c0 = stops[i]; t1, c1 = stops[i + 1]
                if t <= t1:
                    k = (t - t0) / (t1 - t0) if t1 > t0 else 0
                    px[x, y] = tuple(round(a + (b - a) * k) for a, b in zip(c0, c1))
                    break
    return im

def render_mark(path, px):
    # BL4345: the owner's mark (design/brand/logo), resampled
    from PIL import Image
    Image.open(LOGO).convert("RGBA").resize((px, px), Image.LANCZOS).save(path)

def glass_panel(t):
    w, h = round(560 * t), round(188 * t)
    pad = round(24 * t)                        # room for the shadow
    W, H = w + 2 * pad, h + 2 * pad
    sh = rr((W, H), (pad, pad + 6 * t, pad + w, pad + h + 6 * t), 24 * t, fill=(0, 0, 0, 120)).filter(ImageFilter.GaussianBlur(10 * t * SS))
    body = rr((W, H), (pad, pad, pad + w, pad + h), 24 * t, fill=(26, 30, 38, 214), outline=(255, 255, 255, 38), width=1.2 * t)
    # soft top highlight
    hl = Image.new("RGBA", (W * SS, H * SS), (0, 0, 0, 0))
    g = Image.linear_gradient("L").resize((W * SS, int(h * SS * 0.5))).point(lambda v: int((255 - v) * 0.10))
    mask = rr((W, H), (pad, pad, pad + w, pad + h), 24 * t, fill=(255, 255, 255, 255)).split()[3]
    top = Image.new("RGBA", (W * SS, H * SS), (255, 255, 255, 0))
    top.paste(Image.new("RGBA", g.size, (255, 255, 255, 255)), (0, pad * SS), g)
    top.putalpha(ImageChops.multiply(top.split()[3], mask))
    out = Image.alpha_composite(Image.alpha_composite(sh, body), top)
    return down(out, (W, H)), pad

def field(t):
    w, h = round(472 * t), round(48 * t)
    im = rr((w, h), (0, 0, w, h), 14 * t, fill=(255, 255, 255, 18), outline=(255, 255, 255, 46), width=1.2 * t)
    return down(im, (w, h))

def dot(t):
    d = round(11 * t)
    im = Image.new("RGBA", (d * SS, d * SS), (0, 0, 0, 0))
    ImageDraw.Draw(im).ellipse([0, 0, d * SS - 1, d * SS - 1], fill=(240, 244, 250, 240))
    return down(im, (d, d))

def lock(t):
    s = round(22 * t)
    im = Image.new("RGBA", (s * SS, s * SS), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    u = s * SS / 24.0
    col = (225, 231, 240, 235)
    d.rounded_rectangle([5 * u, 10.5 * u, 19 * u, 20.5 * u], radius=2.6 * u, fill=col)
    d.arc([7.5 * u, 3 * u, 16.5 * u, 14 * u], 180, 360, fill=col, width=int(1.9 * u))
    d.line([8.4 * u, 8.6 * u, 8.4 * u, 11 * u], fill=col, width=int(1.9 * u))
    d.line([15.6 * u, 8.6 * u, 15.6 * u, 11 * u], fill=col, width=int(1.9 * u))
    d.ellipse([11 * u, 14 * u, 13 * u, 16 * u], fill=(26, 30, 38, 255))
    return down(im, (s, s))

def grub_assets():
    """GRUB theme images: the background, the rounded selection (9 slices) and Inter bitmap fonts (grub-mkfont)."""
    os.makedirs(GRUB, exist_ok=True)
    # the backdrop is the splash's first frame (Obsidian, tricolour light bands, frosted glass) pre-rendered at 1080p and 4K;
    # no text in it: the menu's own labels are live
    prism.grub_background(1920, 1080).save(os.path.join(GRUB, "background.png"), optimize=True)
    prism.grub_background(3840, 2160).save(os.path.join(GRUB, "background-4k.png"), optimize=True)
    # selection: a 24 px rounded pill cut into the nine slices gfxmenu wants (corners 12 px)
    r = 12
    pill = down(rr((48, 48), (0, 0, 48, 48), r, fill=(255, 255, 255, 30), outline=(255, 255, 255, 52), width=1.2), (48, 48))
    c = 12
    cuts = {"nw": (0, 0, c, c), "n": (c, 0, 48 - c, c), "ne": (48 - c, 0, 48, c), "w": (0, c, c, 48 - c), "c": (c, c, 48 - c, 48 - c),
            "e": (48 - c, c, 48, 48 - c), "sw": (0, 48 - c, c, 48), "s": (c, 48 - c, 48 - c, 48), "se": (48 - c, 48 - c, 48, 48)}
    for name, box in cuts.items():
        pill.crop(box).save(os.path.join(GRUB, f"select_{name}.png"))
    # bitmap fonts from the Inter sources (the live text of the menu is drawn with these; GRUB has no TrueType)
    fonts = os.path.join(ROOT, "crates", "sankasi-toolkit", "fonts")
    for name, src, size, family in (("inter-regular-18", "Inter-Regular.ttf", 18, "Inter"), ("inter-regular-14", "Inter-Regular.ttf", 14, "Inter"),
                                    ("inter-semibold-28", "Inter-SemiBold.ttf", 28, "Inter SemiBold")):
        dst = os.path.join(GRUB, name + ".pf2")
        try:
            subprocess.run(["grub-mkfont", "-s", str(size), "-n", family, "-o", dst, os.path.join(fonts, src)], check=True, capture_output=True)
        except (OSError, subprocess.CalledProcessError) as e:
            print("grub-mkfont unavailable or failed; keeping the committed", name, e)

def main():
    os.makedirs(PLY, exist_ok=True)
    for t_pct in TIERS:
        t = t_pct / 100.0
        # BL4345: mark-/prism-/prismhc- are the logo (tools/boot/gen_logo_tiers.py)
        prism.spinner(t).save(os.path.join(PLY, f"spinner-{t_pct}.png"))
        prism.spinner(t, high_contrast=True).save(os.path.join(PLY, f"spinnerhc-{t_pct}.png"))
        prism.rest_dot(t).save(os.path.join(PLY, f"restdot-{t_pct}.png"))
        panel, pad = glass_panel(t)
        panel.save(os.path.join(PLY, f"panel-{t_pct}.png"))
        field(t).save(os.path.join(PLY, f"field-{t_pct}.png"))
        dot(t).save(os.path.join(PLY, f"dot-{t_pct}.png"))
        lock(t).save(os.path.join(PLY, f"lock-{t_pct}.png"))
    # GRUB: the mark at 1x and 2x (the theme draws one by the screen size)
    os.makedirs(GRUB, exist_ok=True)
    for px in (96, 192):
        render_mark(os.path.join(GRUB, f"mark-{px}.png"), px)
    grub_assets()
    print("boot theme assets written")

if __name__ == "__main__":
    main()
