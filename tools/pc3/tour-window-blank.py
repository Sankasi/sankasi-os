#!/usr/bin/env python3
"""BL5617 (loop #44/#46, defect/50-browse-failure): is a window region of a capture still showing the wallpaper?

Usage: tour-window-blank.py IMAGE [REF_IMAGE] [X0 Y0 X1 Y1]   (logical px; default the whole image)

A browser that has drawn its toolbar and page fills the region with its own content; one whose surface was never
mapped (the loop-#44 and #46 50-browse-failure captures: Firefox up, window frame and title, and only the blurred
wallpaper inside) shows the wallpaper through it. The measure is the correlation of the region's luma with the same
region of REF_IMAGE (a capture of the desktop before the window existed, e.g. 01-desktop):

  corr >= 0.55  -> BLANK    (the region still is the wallpaper: the window drew nothing)
  corr <  0.55  -> DRAWN     (the region is the window's content)

Calibrated on design-review/2026-12-15-2054: the blank 50-browse-failure.png measures 0.77 over the window area,
every capture with a drawn window (Files, Store, Settings, Terminal, switcher, two windows) measures <= 0.48.
Without REF_IMAGE the region's own distinct-colour count is used instead (luma quantised to 8 levels): <= 8 levels
is a blurred checkerboard (BLANK), 9 or more is content (DRAWN).

Exit 0 with a BLANK/DRAWN line (the region was measured); exit 2 with a NO_CHECKER line (no image, unreadable PNG:
the caller must fall back to its plain wait and never treat an unreadable capture as proof). Standard library only:
PIL when installed, otherwise the PNG is decoded with zlib and the five PNG filters (as grim writes them) and both
images are sampled on a common 192-wide grid.
"""
import math
import re
import struct
import sys
import zlib
from pathlib import Path

BLANK_CORR_MIN = 0.55
BLANK_UNIQUE_MAX = 8
GRID_W = 192


def _load_gray(path):
    """(w, h, luma[x + y*w]) sampled onto a GRID_W-wide grid (h scaled to keep the aspect).

    PIL when installed; otherwise ImageMagick (the hosts that run the tour have it) resizes to PGM; otherwise the
    PNG is decoded here row by row.
    """
    try:
        import warnings

        from PIL import Image
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            im = Image.open(path).convert("L")
            w, h = im.size
            tw, th = GRID_W, max(1, round(GRID_W * h / w))
            if (w, h) != (tw, th):
                im = im.resize((tw, th))
            data = list(im.getdata())
        return tw, th, data
    except ImportError:
        pass
    try:
        import subprocess
        out = subprocess.run(["convert", path, "-resize", f"{GRID_W}!", "-colorspace", "Gray", "-depth", "8", "pgm:-"],
                             capture_output=True, timeout=30, check=True).stdout
        if out[:2] == b"P5":
            # header: P5, then tokens (width height [maxval]) separated by single whitespace; the raster follows
            m = re.search(rb"P5\s+(?:#[^\n]*\n)?\s*(\d+)\s+(\d+)(?:\s+(\d+))?", out)
            if m:
                i = m.end()
                while out[i:i + 1].isspace():
                    i += 1
                tw, th = int(m.group(1)), int(m.group(2))
                data = out[i:i + tw * th]
                if len(data) == tw * th:
                    return tw, th, list(data)
    except Exception:
        pass
    return _load_gray_pure(path)


def _load_gray_pure(path):
    data = Path(path).read_bytes()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("not a PNG")
    pos, idat, header = 8, b"", None
    while pos < len(data):
        n, kind = struct.unpack(">I4s", data[pos:pos + 8])
        body = data[pos + 8:pos + 8 + n]
        if kind == b"IHDR":
            header = struct.unpack(">IIBBBBB", body)
        elif kind == b"IDAT":
            idat += body
        pos += 12 + n
    if header is None:
        raise ValueError("no header")
    w, h, depth, ctype, _, _, interlace = header
    if depth != 8 or ctype not in (2, 6) or interlace:
        raise ValueError("unsupported PNG (need 8-bit RGB/RGBA, not interlaced)")
    bpp = 3 if ctype == 2 else 4
    raw = zlib.decompress(idat)
    stride = w * bpp
    rows, prev = [], bytearray(stride)
    for y in range(h):
        f = raw[y * (stride + 1)]
        line = bytearray(raw[y * (stride + 1) + 1:(y + 1) * (stride + 1)])
        for i in range(stride):
            a = line[i - bpp] if i >= bpp else 0
            b = prev[i]
            c = prev[i - bpp] if i >= bpp else 0
            if f == 1:
                line[i] = (line[i] + a) & 255
            elif f == 2:
                line[i] = (line[i] + b) & 255
            elif f == 3:
                line[i] = (line[i] + ((a + b) >> 1)) & 255
            elif f == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[i] = (line[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        rows.append(bytes(line))
        prev = line
    tw, th = GRID_W, max(1, round(GRID_W * h / w))
    ys = [min(h - 1, y * h // th) for y in range(th)]
    xs = [min(w - 1, x * w // tw) for x in range(tw)]
    data = []
    for y in ys:
        row = rows[y]
        for x in xs:
            data.append((row[x * bpp] * 299 + row[x * bpp + 1] * 587 + row[x * bpp + 2] * 114) // 1000)
    return tw, th, data


def _corr(a, b):
    n = len(a)
    if not n:
        return 1.0
    ma = sum(a) / n
    mb = sum(b) / n
    cov = sum((x - ma) * (y - mb) for x, y in zip(a, b))
    va = sum((x - ma) ** 2 for x in a)
    vb = sum((y - mb) ** 2 for y in b)
    if va <= 0 or vb <= 0:
        return 1.0
    return cov / math.sqrt(va * vb)


def _box_to_grid(box, w, h):
    """The caller's logical box (device px of a 1920x1080 or 3840x2160 capture) mapped onto the sample grid."""
    if not box:
        return 0, 0, w, h
    x0, y0, x1, y1 = box
    if max(x1, y1) > w:  # the box is in the capture's px, the grid is GRID_W wide
        sx, sy = w / float(max(x1, 1)), h / float(max(y1, 1))
        x0, y0, x1, y1 = round(x0 * sx), round(y0 * sy), round(x1 * sx), round(y1 * sy)
    return max(0, min(w, x0)), max(0, min(h, y0)), max(0, min(w, x1)), max(0, min(h, y1))


def _is_num(a):
    try:
        float(a)
        return True
    except ValueError:
        return False


def main():
    argv = sys.argv[1:]
    if not argv:
        print("NO_CHECKER reason=usage")
        return 2
    img_path = argv[0]
    rest = argv[1:]
    ref_path = None
    for a in rest:
        if not _is_num(a):
            ref_path = a
            break
    nums = [float(a) for a in rest if _is_num(a)][:4]
    box = [int(v) for v in nums] if len(nums) >= 4 else None
    try:
        w, h, data = _load_gray(img_path)
    except Exception as e:
        print(f"NO_CHECKER image={img_path} reason=unreadable ({e})")
        return 2
    x0, y0, x1, y1 = _box_to_grid(box, w, h)
    if x1 - x0 < 8 or y1 - y0 < 8:
        print(f"NO_CHECKER image={img_path} reason=region-too-small")
        return 2
    if ref_path:
        try:
            rw, rh, rdata = _load_gray(ref_path)
        except Exception as e:
            print(f"NO_CHECKER ref={ref_path} reason=unreadable ({e})")
            return 2
        if (rw, rh) != (w, h):
            print(f"NO_CHECKER image={img_path} reason=ref-size-mismatch ({w}x{h} vs {rw}x{rh})")
            return 2
        a = [data[x + y * w] for y in range(y0, y1) for x in range(x0, x1)]
        b = [rdata[x + y * rw] for y in range(y0, y1) for x in range(x0, x1)]
        c = _corr(a, b)
        tag = "BLANK" if c >= BLANK_CORR_MIN else "DRAWN"
        print(f"{tag} image={img_path} region={x1 - x0}x{y1 - y0} corr={c:.3f} ref={ref_path}")
        return 0
    seen = set()
    n = 0
    for y in range(y0, y1):
        row = y * w
        for x in range(x0, x1):
            seen.add(data[row + x] >> 5)
            n += 1
    unique = len(seen)
    tag = "BLANK" if unique <= BLANK_UNIQUE_MAX else "DRAWN"
    print(f"{tag} image={img_path} region={x1 - x0}x{y1 - y0} unique={unique} pixels={n}")
    return 0


if __name__ == "__main__":
    sys.exit(main())