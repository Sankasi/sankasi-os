#!/usr/bin/env python3
"""BL2051: the unchanged-capture report for the review pack.

Usage: tour-unchanged.py NEW_DIR PREV_DIR [--bar-height N]

A capture is *unchanged* when its pixels below the top bar (the rows from N down; N defaults to 28, the bar's height) are identical
to the capture of the same name in PREV_DIR (the previous build's tour). Differences inside the bar (the clock ticks) do not count.
A capture that is new, has another size, or differs in one pixel below the bar is not unchanged.

Prints one line per unchanged capture ("unchanged: NN-name.png") and a summary ("N of M captures unchanged (not touched since the
previous build)"). Exit 0 always: it is a report for reviewers, not a gate. PNGs are read with the standard library only (8-bit
RGB or RGBA, not interlaced), as grim writes them.
"""
import argparse
import struct
import sys
import zlib
from pathlib import Path


def read_png(path):
    """(width, height, bytes per pixel, rows as a list of bytes) of a PNG."""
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
    return w, h, bpp, rows


def unchanged(new_dir, prev_dir, bar_height=28):
    """Names of the captures in new_dir whose pixels below the bar equal the same-named capture's in prev_dir."""
    same, total = [], 0
    for png in sorted(Path(new_dir).glob("*.png")):
        total += 1
        old = Path(prev_dir) / png.name
        if not old.exists():
            continue
        try:
            a, b = read_png(png), read_png(old)
        except (ValueError, zlib.error, struct.error):
            continue
        if a[:3] == b[:3] and a[3][bar_height:] == b[3][bar_height:]:
            same.append(png.name)
    return same, total


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("new_dir")
    ap.add_argument("prev_dir")
    ap.add_argument("--bar-height", type=int, default=28)
    args = ap.parse_args()
    same, total = unchanged(args.new_dir, args.prev_dir, args.bar_height)
    for name in same:
        print("unchanged: " + name)
    print("%d of %d captures unchanged (not touched since the previous build)" % (len(same), total))
