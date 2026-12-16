#!/usr/bin/env python3
"""BL1977: measure luminance and colour variation of a wallpaper at 1920x1080.

Pure-Python implementation — no Pillow dependency. Reads uncompressed 8-bit RGB PNGs
directly via zlib. Sufficient for test fixtures and shipped wallpapers.

Exit 0 when both metrics exceed their minimums; exit 1 otherwise.
Usage: python3 tools/wallpaper-detail.py [--min-lum N] [--min-colour N] FILE
"""
import math
import struct
import sys
import zlib


def load_png(path):
    with open(path, "rb") as f:
        sig = f.read(8)
        if sig != b"\x89PNG\r\n\x1a\n":
            raise ValueError(f"not a PNG: {path}")
        w = h = None
        idat = b""
        while True:
            hdr = f.read(8)
            if len(hdr) < 8: break
            length, ctype = struct.unpack(">I4s", hdr)
            data = f.read(length)
            f.read(4)
            if ctype == b"IHDR":
                w, h, bd, ct = struct.unpack(">IIBB", data[:10])
                if ct != 2 or bd != 8:
                    raise ValueError(f"only 8-bit RGB PNG supported (ct={ct} bd={bd})")
            elif ctype == b"IDAT": idat += data
            elif ctype == b"IEND": break
        raw = zlib.decompress(idat)
        # Store pixels as flat bytes for efficient filter processing
        pixels = bytearray()
        stride = w * 3 + 1
        prev_row = bytes(w * 3)
        for y in range(h):
            rs = y * stride
            filt = raw[rs]
            row = bytearray(w * 3)
            if filt == 0:
                # No filter: copy directly
                row[:] = raw[rs+1:rs+1+w*3]
            else:
                for x in range(w * 3):
                    raw_val = raw[rs + 1 + x]
                    a = row[x - 3] if x >= 3 else 0
                    b = prev_row[x]
                    c = prev_row[x - 3] if x >= 3 else 0
                    if filt == 1: val = (raw_val + a) & 0xFF
                    elif filt == 2: val = (raw_val + b) & 0xFF
                    elif filt == 3: val = (raw_val + (a + b) // 2) & 0xFF
                    elif filt == 4:
                        p = a + b - c
                        pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                        pr = a if pa <= pb and pa <= pc else (b if pb <= pc else c)
                        val = (raw_val + pr) & 0xFF
                    else: val = raw_val
                    row[x] = val
            pixels.extend(row)
            prev_row = bytes(row)
        # Convert flat bytearray to list of (R,G,B) tuples
        px = [(pixels[i], pixels[i+1], pixels[i+2]) for i in range(0, len(pixels), 3)]
        return w, h, px

def resize(w, h, px, tw=1920, th=1080):
    if w == tw and h == th: return tw, th, px
    out = []
    for ty in range(th):
        sy = int(ty * h / th)
        for tx in range(tw):
            sx = int(tx * w / tw)
            out.append(px[sy * w + sx])
    return tw, th, out

def measure(w, h, px):
    n = len(px)
    lums = [(0.2126*r + 0.7152*g + 0.0722*b)/255.0 for r,g,b in px]
    ml = sum(lums)/n
    lum_std = math.sqrt(sum((l-ml)**2 for l in lums)/n)
    def std(ch):
        m = sum(ch)/n
        return math.sqrt(sum((c-m)**2 for c in ch)/n)
    colour_std = (std([p[0] for p in px]) + std([p[1] for p in px]) + std([p[2] for p in px])) / 3.0
    return lum_std, colour_std

def main():
    args = sys.argv[1:]
    min_lum, min_colour, path = 0.04, 8.0, None
    i = 0
    while i < len(args):
        if args[i] == "--min-lum": min_lum = float(args[i+1]); i += 2
        elif args[i] == "--min-colour": min_colour = float(args[i+1]); i += 2
        else: path = args[i]; i += 1
    if not path:
        print("usage: wallpaper-detail.py [--min-lum N] [--min-colour N] FILE", file=sys.stderr)
        sys.exit(2)
    w, h, px = load_png(path)
    w, h, px = resize(w, h, px)
    ls, cs = measure(w, h, px)
    print(f"file={path}")
    print(f"resolution={w}x{h}")
    print(f"luminance_std={ls:.6f}")
    print(f"colour_std={cs:.2f}")
    print(f"min_luminance_std={min_lum}")
    print(f"min_colour_std={min_colour}")
    ok = ls >= min_lum and cs >= min_colour
    print(f"status={'PASS' if ok else 'FAIL'}")
    sys.exit(0 if ok else 1)

if __name__ == "__main__":
    main()