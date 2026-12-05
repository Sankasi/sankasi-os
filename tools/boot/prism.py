#!/usr/bin/env python3
"""The "Frosted Prism" v2 boot splash artwork (docs/design/splash-v2.md, BL1627; v1 was BL1524), rendered from the spec numbers.

One module, no Plymouth or GRUB knowledge: it returns Pillow images, the generator (gen_boot_theme.py) writes them and the
test (tools/tests/test_bl1524_frosted_prism.py) measures them. Every number below is the spec at 1080p; `t` is the scale
(1.0 at 1080p, 2.0 at 4K). Colours are exact: saffron #FF9933, white #FFFFFF, India green #138808.

The glass is baked, because the Plymouth script plugin cannot blur. Three vertical light bands (120 wide, 40 apart between
edges, 280 tall, top edge 20 px below the glass top, saffron / white / green; alpha rising to its peak 30 % of the way down and
falling to transparent at the bottom; Gaussian 40; an additive 20 px glow pass on top; per-band peak alpha 35 / 22 / 35 %, 50 /
35 / 50 % in high contrast) sit behind a 480 x 320 rounded glass (radius 24, white 8 %, 12 % in high contrast; the bands under it
blurred a further Gaussian 40; 1 px white 12 % border, 2 px 30 % in high contrast; shadow 0 8 32 black 50 %, outside the glass
only). Gaussian sigma = the stated px; the shadow blur 32 is the CSS blur radius, so sigma 16. The spinner is 12 spokes of
2.5 px stroke in #4A6FA5 (#6B8FC7 in high contrast) with a 4 px 40 % halo (6 px 60 %) around the active spoke and a trail that
fades to 25 % (40 %).
Assumptions where the spec is open: "peak at 30 % from top" is a linear rise from 0 at the band's top to the peak, then a linear
fall to 0 at its bottom; the glow is band-shaped (same alpha profile blurred 20 px) added at half strength, after which each band
is rescaled so its peak alpha is exactly the specified one (the glow reshapes, it never raises the peak).
"""
import math

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

SAFFRON = (0xFF, 0x99, 0x33)
WHITE = (0xFF, 0xFF, 0xFF)
GREEN = (0x13, 0x88, 0x08)
SPIN = (0x4A, 0x6F, 0xA5)
SPIN_HC = (0x6B, 0x8F, 0xC7)
OBSIDIAN = (0x0A, 0x0A, 0x0A)

PANEL_W, PANEL_H, RADIUS = 480, 320, 24
BAND_W, BAND_H, BAND_GAP, BAND_TOP, BAND_PEAK_AT = 120, 280, 40, 20, 0.30
BAND_BLUR, GLOW_BLUR, GLOW_GAIN, GLASS_BLUR = 40, 20, 0.5, 40
PEAKS = (0.35, 0.22, 0.35)
PEAKS_HC = (0.50, 0.35, 0.50)
FILL_A, BORDER_A, BORDER_PX = 0.08, 0.12, 1
HC_FILL_A, HC_BORDER_A, HC_BORDER_PX = 0.12, 0.30, 2
SHADOW_DY, SHADOW_BLUR, SHADOW_A = 8, 32, 0.5
PAD = 150                        # canvas margin around the glass, room for the band bleed
SPOKES, SPIN_D, SPIN_STROKE = 12, 32, 2.5
SPIN_FLOOR, SPIN_FLOOR_HC = 0.25, 0.40
HALO, HALO_A, HALO_HC, HALO_A_HC = 4, 0.4, 6, 0.6
SPIN_CANVAS = 48                 # spinner canvas: the 32 px circle plus room for the halo all round
WORDMARK_A, WORDMARK_A_HC = 0.90, 1.0
STATUS_A, STATUS_A_HC = 0.70, 1.0
SS = 4


def blur(a, sigma):
    """Gaussian blur of an (h, w, c) float array by FFT (no scipy needed)."""
    if sigma <= 0:
        return a
    h, w = a.shape[:2]
    fy = np.fft.fftfreq(h)[:, None]
    fx = np.fft.rfftfreq(w)[None, :]
    k = np.exp(-2 * (math.pi * sigma) ** 2 * (fx ** 2 + fy ** 2))
    out = np.empty_like(a)
    for c in range(a.shape[2]):
        out[:, :, c] = np.fft.irfft2(np.fft.rfft2(a[:, :, c]) * k, s=(h, w))
    return out


def rounded_mask(size, box, radius, ring=0):
    """Antialiased rounded-rect coverage 0..1 (only a ring of `ring` px inside the edge when ring > 0)."""
    w, h = size

    def one(b, r):
        im = Image.new("L", (w * SS, h * SS), 0)
        ImageDraw.Draw(im).rounded_rectangle([v * SS for v in b], radius=r * SS, fill=255)
        return np.asarray(im.resize((w, h), Image.BOX), dtype=np.float64) / 255.0

    m = one(box, radius)
    if ring:
        x0, y0, x1, y1 = box
        m = m - one((x0 + ring, y0 + ring, x1 - ring, y1 - ring), max(radius - ring, 0))
    return m


def canvas_size(t):
    return round(PANEL_W * t) + 2 * round(PAD * t), round(PANEL_H * t) + 2 * round(PAD * t)


def band_layers(t=1.0, high_contrast=False):
    """The three band alpha maps (saffron, white, green), each (h, w) with its peak at exactly its specified alpha."""
    W, H = canvas_size(t)
    pad, ph = round(PAD * t), round(PANEL_H * t)
    bw, gap, bh = BAND_W * t, BAND_GAP * t, BAND_H * t
    top = pad + BAND_TOP * t
    xs = np.arange(W)[None, :]
    ys = np.arange(H)[:, None] + 0.5
    v = (ys - top) / bh                                      # 0 at the band's top, 1 at its bottom
    prof = np.where((v >= 0) & (v <= 1), np.where(v < BAND_PEAK_AT, v / BAND_PEAK_AT, (1 - v) / (1 - BAND_PEAK_AT)), 0.0)
    out = []
    for i, peak in enumerate(PEAKS_HC if high_contrast else PEAKS):
        x0 = W / 2.0 - bw / 2.0 + (i - 1) * (bw + gap)
        u = (((xs >= x0) & (xs < x0 + bw)).astype(np.float64) * prof)[:, :, None]
        a = blur(u, BAND_BLUR * t)[:, :, 0] + GLOW_GAIN * blur(u, GLOW_BLUR * t)[:, :, 0]
        out.append(a * (peak / a.max()))
    return out


def prism(t=1.0, high_contrast=False, shadow=True):
    """The glass panel with its light bands behind it, as straight-alpha RGBA. Canvas = the panel plus PAD*t on every side."""
    pw, ph, pad = round(PANEL_W * t), round(PANEL_H * t), round(PAD * t)
    W, H = pw + 2 * pad, ph + 2 * pad
    box = (pad, pad, pad + pw, pad + ph)
    pre = np.zeros((H, W, 4))
    for col, a in zip((SAFFRON, WHITE, GREEN), band_layers(t, high_contrast)):
        for c in range(3):
            pre[:, :, c] += a * (col[c] / 255.0)
        pre[:, :, 3] += a
    soft = pre
    mask = rounded_mask((W, H), box, RADIUS * t)[:, :, None]
    behind = blur(soft, GLASS_BLUR * t)                      # the backdrop blur: what the glass sees of the bands
    layer = soft * (1 - mask) + behind * mask

    def over(top_pre, bottom_pre):
        return top_pre + bottom_pre * (1 - top_pre[:, :, 3:4])

    fa = (HC_FILL_A if high_contrast else FILL_A) * mask
    glass = np.concatenate([np.repeat(fa, 3, 2), fa], 2)
    bpx = (HC_BORDER_PX if high_contrast else BORDER_PX) * t
    ba = (HC_BORDER_A if high_contrast else BORDER_A) * rounded_mask((W, H), box, RADIUS * t, ring=bpx)[:, :, None]
    border = np.concatenate([np.repeat(ba, 3, 2), ba], 2)
    out = over(border, over(glass, layer))
    if shadow:
        sh = np.zeros((H, W, 4))
        sm = rounded_mask((W, H), (box[0], box[1] + SHADOW_DY * t, box[2], box[3] + SHADOW_DY * t), RADIUS * t)[:, :, None]
        sh[:, :, 3:4] = blur(sm, SHADOW_BLUR / 2.0 * t) * SHADOW_A * (1 - mask)     # black: premultiplied colour is 0
        out = over(out, sh)
    a = out[:, :, 3:4]
    rgb = np.where(a > 1e-9, out[:, :, :3] / np.maximum(a, 1e-9), 0.0)
    img = np.concatenate([rgb, a], 2)
    return Image.fromarray(np.clip(np.rint(img * 255), 0, 255).astype(np.uint8), "RGBA")


def spinner(t=1.0, high_contrast=False):
    """12 spokes of 2.5 px stroke in a 32 px circle on a 48 px canvas: the active spoke (at the top) in #4A6FA5 (#6B8FC7) at full
    opacity with a soft halo around it, the trailing 11 fading to 25 % (40 %) counter-clockwise behind it, so the clockwise
    rotation reads as a comet. The canvas is centred on the circle, so rotating the image turns the spinner about its centre."""
    d = round(SPIN_CANVAS * t)
    col = SPIN_HC if high_contrast else SPIN
    floor = SPIN_FLOOR_HC if high_contrast else SPIN_FLOOR
    halo_px, halo_a = (HALO_HC, HALO_A_HC) if high_contrast else (HALO, HALO_A)
    im = Image.new("RGBA", (d * SS, d * SS), (0, 0, 0, 0))
    c = d * SS / 2.0
    r_out, r_in = SPIN_D * t * SS / 2.0 - 1 * SS * t, SPIN_D * t * SS / 2.0 * 0.52
    wpx = max(1.0, SPIN_STROKE * t * SS)

    def spoke(layer_im, k, alpha, width):
        ang = math.radians(-90 - 30 * k)          # up, then counter-clockwise
        dr = ImageDraw.Draw(layer_im)
        p0 = (c + r_in * math.cos(ang), c + r_in * math.sin(ang))
        p1 = (c + r_out * math.cos(ang), c + r_out * math.sin(ang))
        fill = col + (round(255 * alpha),)
        dr.line([p0, p1], fill=fill, width=round(width))
        for p in (p0, p1):
            dr.ellipse([p[0] - width / 2.0, p[1] - width / 2.0, p[0] + width / 2.0, p[1] + width / 2.0], fill=fill)

    # the halo: the active spoke grown by `halo_px` all round at halo_a, softened, behind everything
    halo = Image.new("RGBA", im.size, (0, 0, 0, 0))
    spoke(halo, 0, halo_a, wpx + 2 * halo_px * t * SS)
    halo = halo.filter(ImageFilter.GaussianBlur(halo_px * t * SS / 2.0))
    im = Image.alpha_composite(im, halo)
    for k in range(SPOKES - 1, -1, -1):           # tail first, so the active spoke is on top
        a = 1.0 - (1.0 - floor) * k / (SPOKES - 1)
        layer = Image.new("RGBA", im.size, (0, 0, 0, 0))
        spoke(layer, k, a, wpx)
        im = Image.alpha_composite(im, layer)
    return im.convert("RGBa").resize((d, d), Image.BOX).convert("RGBA")


def rest_dot(t=1.0):
    """Reduced motion: the spinner is a static 8 px dot in #4A6FA5, no halo, no trail."""
    d = round(8 * t)
    im = Image.new("RGBA", (d * SS, d * SS), (0, 0, 0, 0))
    ImageDraw.Draw(im).ellipse([0, 0, d * SS - 1, d * SS - 1], fill=SPIN + (255,))
    return im.convert("RGBa").resize((d, d), Image.BOX).convert("RGBA")


def grub_background(w, h):
    """The GRUB backdrop: the splash's first frame without its live text (Obsidian, bands, glass), pre-rendered for 1080p and
    4K. Flattened onto Obsidian: GRUB draws it opaque."""
    p = prism(h / 1080.0)
    bg = Image.new("RGBA", (w, h), OBSIDIAN + (255,))
    bg.alpha_composite(p, ((w - p.width) // 2, (h - p.height) // 2))
    return bg.convert("RGB")
