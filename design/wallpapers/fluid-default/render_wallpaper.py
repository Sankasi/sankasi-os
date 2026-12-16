#!/usr/bin/env python3
"""Coordinator renderer for astra's accepted v5b wallpaper designs (dark and light).
Same SVG (shapes, gradients, blur radii, top band); only the rendering differs:
each field is rasterised without filters by librsvg, then blurred with a true
float Gaussian (FFT) instead of librsvg's box-blur approximation, composited
source-over in float, and quantised once with static TPDF dither. Result: no ring
or step artefacts."""
import io
import re
import subprocess
import sys

import numpy as np
from PIL import Image

SVG, OUT = sys.argv[1], sys.argv[2]
src = open(SVG).read()
W, H = 3840, 2160
head = src[:src.index("<rect width=\"3840\" height=\"2160\"")]
ells = re.findall(r"<ellipse [^>]*/>", src)
sig = {"blurL": 260.0, "blurM": 200.0, "blurS": 160.0}

def raster(body):
    svg = head + body + "\n</svg>\n"
    png = subprocess.run(["rsvg-convert", "-w", str(W), "-h", str(H)], input=svg.encode(), capture_output=True, check=True).stdout
    return np.asarray(Image.open(io.BytesIO(png)).convert("RGBA"), dtype=np.float64) / 255.0

def gblur(a, s):
    out = a
    for ax, n in ((0, a.shape[0]), (1, a.shape[1])):
        pad = int(4 * s)
        padw = [(0, 0)] * a.ndim; padw[ax] = (pad, pad)
        x = np.pad(out, padw, mode="constant")
        N = x.shape[ax]
        f = np.fft.rfftfreq(N)
        k = np.exp(-2 * (np.pi * f * s) ** 2)
        shp = [1] * a.ndim; shp[ax] = len(k)
        y = np.fft.irfft(np.fft.rfft(x, axis=ax) * k.reshape(shp), n=N, axis=ax)
        out = np.take(y, range(pad, pad + n), axis=ax)
    return out

bh = re.search(r'<rect width="3840" height="2160" fill="#([0-9a-fA-F]{6})"', src).group(1)
base = np.array([int(bh[i:i+2], 16) for i in (0, 2, 4)], dtype=np.float64) / 255.0
tg = src[src.index('id="topSafe"'):]; tg = tg[:tg.index("</linearGradient>")]
st = re.findall(r'offset="([0-9.]+)%" stop-color="#([0-9a-fA-F]{6})" stop-opacity="([0-9.]+)"', tg)
toff = [float(o)/100 for o,_,_ in st]; top_a = [float(a) for _,_,a in st]
tc = np.array([int(st[0][1][i:i+2], 16) for i in (0, 2, 4)], dtype=np.float64) / 255.0
img = np.ones((H, W, 3)) * base
for e in ells:
    m = re.search(r'filter="url\(#(\w+)\)"', e)
    s = sig[m.group(1)]
    e2 = re.sub(r'\s*filter="[^"]*"', "", e)
    rgba = raster(e2)
    pm = rgba[..., :3] * rgba[..., 3:4]           # premultiply
    pm = gblur(pm, s); al = gblur(rgba[..., 3], s)[..., None]
    img = pm + img * (1.0 - np.clip(al, 0, 1))  # source-over
# top calm band: rect height 380, stops 0:0.95, 6%:0.7, 18%:0
y = np.arange(H, dtype=np.float64)
t = y / 380.0
a = np.interp(t, toff + [1e9], top_a + [0.0])
a[y >= 380] = 0
img = img * (1 - a[:, None, None]) + tc * a[:, None, None]
rng = np.random.default_rng(20261128)
d = (rng.random(img.shape) + rng.random(img.shape) - 1.0)
q = np.clip(np.round(img * 255.0 + d), 0, 255).astype(np.uint8)
Image.fromarray(q, "RGB").save(OUT, optimize=True)
print("ok", q.mean(axis=(0, 1)))
