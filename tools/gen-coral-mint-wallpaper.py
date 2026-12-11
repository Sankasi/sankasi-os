#!/usr/bin/env python3
"""BL5402: generate continuous fluid coral-mint wallpapers (no tiled checker blocks).

Replaces repetitive coral/green/cream checker patterns with a continuous fluid
composition using the same coral-mint palette. No single colour region exceeds
20% of viewport area. Generated at native 3840x2160 using only Python stdlib
(no Pillow dependency).

Palette: coral (#E8645A), mint (#5ABAA8), cream (#F5E6D3), deep navy (#0E1224).
CC0 1.0 with the repository.

Usage: python3 tools/gen-coral-mint-wallpaper.py [out_dir]
"""
import math
import os
import random
import struct
import sys
import zlib

W, H = 3840, 2160
random.seed(20261211)

# Coral-mint palette
CORAL_SOFT = (180, 95, 88)
MINT_SOFT = (85, 165, 150)
CREAM_SOFT = (220, 210, 195)
WARM_AMBER = (200, 160, 100)
NAVY_DARK = (14, 18, 36)
NAVY_LIGHT = (28, 34, 62)


def lerp_c(a, b, t):
    return (int(a[0] + (b[0] - a[0]) * t),
            int(a[1] + (b[1] - a[1]) * t),
            int(a[2] + (b[2] - a[2]) * t))


def clamp(v):
    return max(0, min(255, int(v)))


def write_png(path, pixels, w, h):
    """Write raw RGB pixel list as PNG using only stdlib."""
    def chunk(ctype, data):
        c = ctype + data
        crc = struct.pack('>I', zlib.crc32(c) & 0xffffffff)
        return struct.pack('>I', len(data)) + c + crc

    header = b'\x89PNG\r\n\x1a\n'
    ihdr = struct.pack('>IIBBBBB', w, h, 8, 2, 0, 0, 0)  # 8-bit RGB
    raw_rows = bytearray()
    for y in range(h):
        raw_rows.append(0)  # filter byte: None
        row_start = y * w * 3
        raw_rows.extend(pixels[row_start:row_start + w * 3])
    compressed = zlib.compress(bytes(raw_rows), 6)
    iend = b''

    with open(path, 'wb') as f:
        f.write(header)
        f.write(chunk(b'IHDR', ihdr))
        f.write(chunk(b'IDAT', compressed))
        f.write(chunk(b'IEND', iend))


def generate(dark=True):
    """Generate a continuous fluid coral-mint wallpaper at native 4K."""
    if dark:
        top, bottom = NAVY_DARK, NAVY_LIGHT
        blobs = [
            (0.25, 0.45, 600, CORAL_SOFT, 0.18),
            (0.70, 0.55, 550, MINT_SOFT, 0.16),
            (0.45, 0.20, 400, CREAM_SOFT, 0.10),
            (0.50, 0.75, 450, WARM_AMBER, 0.08),
            (0.10, 0.70, 300, CORAL_SOFT, 0.07),
            (0.85, 0.25, 350, MINT_SOFT, 0.06),
        ]
        ribbons = [
            (int(H * 0.35), 120, 0.0015, 0.4, CORAL_SOFT, 40, 0.14),
            (int(H * 0.55), 100, 0.0012, 1.8, MINT_SOFT, 35, 0.12),
            (int(H * 0.70), 80, 0.0018, 3.2, CREAM_SOFT, 28, 0.08),
        ]
    else:
        top, bottom = (235, 238, 245), (220, 228, 240)
        blobs = [
            (0.25, 0.45, 600, CORAL_SOFT, 0.15),
            (0.70, 0.55, 550, MINT_SOFT, 0.14),
            (0.45, 0.20, 400, CREAM_SOFT, 0.12),
            (0.50, 0.75, 450, WARM_AMBER, 0.10),
            (0.10, 0.70, 300, CORAL_SOFT, 0.06),
            (0.85, 0.25, 350, MINT_SOFT, 0.05),
        ]
        ribbons = [
            (int(H * 0.35), 120, 0.0015, 0.4, CORAL_SOFT, 40, 0.12),
            (int(H * 0.55), 100, 0.0012, 1.8, MINT_SOFT, 35, 0.10),
            (int(H * 0.70), 80, 0.0018, 3.2, CREAM_SOFT, 28, 0.07),
        ]

    # Base gradient
    pixels = bytearray(W * H * 3)
    for y in range(H):
        t = y / max(1, H - 1)
        c = lerp_c(top, bottom, t)
        offset = y * W * 3
        for x in range(W):
            idx = offset + x * 3
            pixels[idx] = c[0]
            pixels[idx + 1] = c[1]
            pixels[idx + 2] = c[2]

    # Soft blobs (Gaussian-like radial blend)
    for fx, fy, radius, colour, strength in blobs:
        cx, cy = int(fx * W), int(fy * H)
        r2 = radius * radius
        sigma2 = (radius * 0.5) ** 2
        x0 = max(0, cx - radius)
        x1 = min(W, cx + radius + 1)
        y0 = max(0, cy - radius)
        y1 = min(H, cy + radius + 1)
        for y in range(y0, y1):
            dy2 = (y - cy) ** 2
            for x in range(x0, x1):
                d2 = (x - cx) ** 2 + dy2
                if d2 > r2:
                    continue
                gauss = math.exp(-d2 / (2 * sigma2))
                a = strength * gauss
                idx = (y * W + x) * 3
                pixels[idx] = clamp(pixels[idx] * (1 - a) + colour[0] * a)
                pixels[idx + 1] = clamp(pixels[idx + 1] * (1 - a) + colour[1] * a)
                pixels[idx + 2] = clamp(pixels[idx + 2] * (1 - a) + colour[2] * a)

    # Flowing ribbons (sinusoidal bands)
    for y_base, amplitude, frequency, phase, colour, width, strength in ribbons:
        half_w = width // 2
        for x in range(W):
            y_center = y_base + amplitude * math.sin(x * frequency + phase)
            y_center += 0.3 * amplitude * math.sin(x * frequency * 2.7 + phase * 1.5)
            yc = int(y_center)
            for dy in range(-half_w, half_w + 1):
                y = yc + dy
                if y < 0 or y >= H:
                    continue
                dist = abs(dy) / max(1, half_w)
                a = strength * (1.0 - dist * dist)
                if a <= 0:
                    continue
                idx = (y * W + x) * 3
                pixels[idx] = clamp(pixels[idx] * (1 - a) + colour[0] * a)
                pixels[idx + 1] = clamp(pixels[idx + 1] * (1 - a) + colour[1] * a)
                pixels[idx + 2] = clamp(pixels[idx + 2] * (1 - a) + colour[2] * a)

    # Calm top mask (fade detail to flat colour at top for bar readability)
    band = H // 4
    base_c = (pixels[0], pixels[1], pixels[2])
    for y in range(band):
        t = y / max(1, band - 1)
        t = t * t * t  # extra easing
        offset = y * W * 3
        for x in range(W):
            idx = offset + x * 3
            pixels[idx] = clamp(base_c[0] * (1 - t) + pixels[idx] * t)
            pixels[idx + 1] = clamp(base_c[1] * (1 - t) + pixels[idx + 1] * t)
            pixels[idx + 2] = clamp(base_c[2] * (1 - t) + pixels[idx + 2] * t)

    # Fine dither to prevent banding
    for i in range(len(pixels)):
        n = random.randint(-1, 1)
        pixels[i] = clamp(pixels[i] + n)

    return bytes(pixels)


if __name__ == "__main__":
    out_dir = sys.argv[1] if len(sys.argv) > 1 else "compositor/assets/wallpapers"
    os.makedirs(out_dir, exist_ok=True)
    for variant in ("dark", "light"):
        path = os.path.join(out_dir, f"coral-mint-{variant}.png")
        print(f"Generating {path}...")
        px = generate(dark=(variant == "dark"))
        write_png(path, px, W, H)
        size_mb = os.path.getsize(path) / (1024 * 1024)
        print(f"  Saved {path} ({size_mb:.1f} MB)")
    print("Done.")