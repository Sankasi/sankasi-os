#!/usr/bin/env python3
"""Generate compositor/assets/wallpapers/fjord.jpg: an original, procedural abstract wallpaper (no photographs, no
third-party art). Calm blue to teal: a deep-blue sky band, layered soft ridges like a fjord at dusk, and a luminous
teal haze in the middle third, so frosted glass over any part of the desktop still has colour to pick up.

Deterministic (fixed seed). 3840x2160, JPEG quality 92 with no chroma subsampling (as the photo it replaces).
Licence: part of Sankasi OS (Apache-2.0); original work.

    python3 tools/gen-fjord-wallpaper.py [out.jpg]
"""
import sys

import numpy as np
from PIL import Image

W, H = 3840, 2160
OUT = sys.argv[1] if len(sys.argv) > 1 else "compositor/assets/wallpapers/fjord.jpg"
rng = np.random.default_rng(1015)

y, x = np.mgrid[0:H, 0:W].astype(np.float32)
u, v = x / W, y / H


def mix(a, b, t):
    t = np.clip(t, 0.0, 1.0)[..., None]
    return a * (1.0 - t) + b * t


def col(hexstr):
    return np.array([int(hexstr[i:i + 2], 16) for i in (0, 2, 4)], np.float32) / 255.0


# vertical base: deep navy at the top, blue, a teal glow below the middle, deep teal at the bottom
sky_top, sky_mid, glow, deep = col("0b1e3f"), col("1d4f8c"), col("3fa7b5"), col("0c3b4a")
img = mix(sky_top, sky_mid, v / 0.45)
img = mix(img, glow, (v - 0.35) / 0.25)
img = mix(img, deep, (v - 0.62) / 0.38)

# a broad, soft light source left of centre, slightly above the horizon
d = np.sqrt(((u - 0.38) * 1.6) ** 2 + ((v - 0.47) * 2.4) ** 2)
img = img + (np.exp(-(d ** 2) / 0.09)[..., None] * (col("9fe3e6") - img) * 0.45)

# layered ridges: smooth sums of low-frequency sines, each darker and more teal than the one behind it
ridge_cols = [col("2a6f9e"), col("1f5e7d"), col("174d63"), col("103b4d"), col("0a2d3b")]
for i, rc in enumerate(ridge_cols):
    base = 0.50 + i * 0.085
    phase = rng.uniform(0, 2 * np.pi, 3)
    line = (base
            + 0.030 * np.sin(2 * np.pi * (u * (1.1 + 0.3 * i)) + phase[0])
            + 0.018 * np.sin(2 * np.pi * (u * (2.7 + 0.5 * i)) + phase[1])
            + 0.008 * np.sin(2 * np.pi * (u * (6.3 + i)) + phase[2]))
    edge = (v - line) / 0.012  # soft edge, about 26 px
    a = 1.0 / (1.0 + np.exp(-edge))
    shade = rc * (1.0 - 0.18 * np.clip((v - line) / 0.25, 0, 1))[..., None]
    img = img * (1.0 - 0.88 * a[..., None]) + shade * (0.88 * a[..., None])

# the glow reflected on the lowest band: a faint horizontal streak
streak = np.exp(-((v - 0.80) / 0.035) ** 2) * np.exp(-((u - 0.40) / 0.22) ** 2)
img = img + streak[..., None] * (col("5fc2c9") - img) * 0.35

# gentle vignette
vig = 1.0 - 0.22 * (((u - 0.5) * 1.4) ** 2 + ((v - 0.5) * 1.2) ** 2)
img = img * vig[..., None]

# fine film grain against banding in the smooth gradients
img = img + rng.normal(0.0, 0.006, img.shape).astype(np.float32)

out = np.clip(img * 255.0 + 0.5, 0, 255).astype(np.uint8)
Image.fromarray(out, "RGB").save(OUT, "JPEG", quality=92, subsampling=0, optimize=True)
print(OUT)
