#!/usr/bin/env python3
"""Original Sankasi wallpapers: layered translucent flowing waves (Liquid Glass style).
Usage: wpgen.py <palette> <out.png> [W H]"""
import sys

import numpy as np
from PIL import Image, ImageFilter

PALETTES = {
    # background top, background bottom, wave colours back -> front
    "ribbon": ((8, 14, 46), (24, 6, 40),
               [(40, 90, 255), (0, 190, 255), (130, 70, 255), (255, 60, 170), (255, 150, 60)]),
    "lagoon": ((2, 22, 48), (4, 10, 30),
               [(0, 120, 255), (0, 210, 200), (60, 230, 160), (120, 120, 255), (0, 170, 255)]),
    "sunset": ((40, 8, 50), (10, 6, 30),
               [(255, 90, 60), (255, 170, 60), (255, 70, 140), (150, 70, 255), (60, 120, 255)]),
    "light":  ((220, 232, 255), (246, 236, 255),
               [(120, 170, 255), (90, 220, 255), (180, 150, 255), (255, 150, 200), (255, 200, 140)]),
}

def smooth(t):
    return t * t * (3 - 2 * t)

def render(name, W=3840, H=2160, seed=7):
    bg0, bg1, cols = PALETTES[name]
    rng = np.random.default_rng(seed)
    y = np.linspace(0, 1, H)[:, None]
    x = np.linspace(0, 1, W)[None, :]
    img = np.zeros((H, W, 3), np.float32)
    for c in range(3):
        img[..., c] = bg0[c] + (bg1[c] - bg0[c]) * y + 0 * x
    n = len(cols)
    for i, col in enumerate(cols):
        # a wave boundary: sum of a few sines; band between two boundaries
        base = 0.30 + 0.55 * i / (n - 1)
        ph = rng.uniform(0, 2 * np.pi, 3)
        amp = 0.10 + 0.04 * rng.random()
        def edge(off):
            return (base + off + amp * np.sin(2 * np.pi * (0.55 * x) + ph[0])
                    + 0.5 * amp * np.sin(2 * np.pi * (1.3 * x) + ph[1])
                    + 0.18 * amp * np.sin(2 * np.pi * (3.1 * x) + ph[2]))
        top = edge(-0.05)
        d = y - top                       # >0 below the top edge
        thick = 0.22 + 0.06 * i / n
        band = np.clip(d / 0.004, 0, 1) * np.clip((thick - d) / 0.25, 0, 1)
        band = smooth(np.clip(band, 0, 1))
        # inner shading: brighter near the top edge (light catching the fold)
        shade = 0.55 + 0.45 * np.exp(-np.clip(d, 0, None) / 0.05)
        rim = np.exp(-((d - 0.002) / 0.0035) ** 2)   # thin bright rim on the crest
        alpha = 0.78 * band
        for c in range(3):
            cc = col[c] * shade
            img[..., c] = img[..., c] * (1 - alpha) + cc * alpha
            img[..., c] += 120 * rim * (0.35 + 0.65 * band.max()) * (col[c] / 255 * 0.6 + 0.4) * 0.6
    # soft vignette and a little grain to avoid banding
    vy = (y - 0.5) * 1.1; vx = (x - 0.5) * 1.6
    vig = 1 - 0.28 * np.clip(vx ** 2 + vy ** 2, 0, 1)
    img *= vig[..., None]
    img += rng.normal(0, 1.4, img.shape).astype(np.float32)
    out = Image.fromarray(np.clip(img, 0, 255).astype(np.uint8))
    out = out.filter(ImageFilter.GaussianBlur(1.2))
    return out

if __name__ == "__main__":
    name, path = sys.argv[1], sys.argv[2]
    W, H = (int(sys.argv[3]), int(sys.argv[4])) if len(sys.argv) > 4 else (3840, 2160)
    render(name, W, H).save(path, optimize=True)
    print(path)
