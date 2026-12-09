#!/usr/bin/env python3
"""BL4627: shell-surface proof for the screen tour.

Loop 5b on PC4 (2026-12-06 14:20) shipped 14 captures of the bare desktop
for the launcher, overview, bar-popover, window-menu and switcher steps:
the input injector had failed silently, so nothing was ever open at the
grab and astra scored 1/5 against a desktop it had seen many times.

This check runs at the end of the tour and fails loudly when a shell-surface
step has no capture, or when the capture's pixels equal the bare desktop:

  python3 tour_shell_proof.py ~/tour

The comparison is against the tour's own 01-desktop capture (the session's
wallpaper, bar and dock as they actually were), so no fixed pixel values are
needed. A capture is the bare desktop when its pixels below the top bar match
01-desktop's below-bar body exactly (the clock ticks only inside the bar).
PNGs are read with the standard library only (8-bit RGB/RGBA, not interlaced),
as grim writes them — no Pillow needed.
"""
import struct
import sys
import zlib
from pathlib import Path

# Steps whose capture must show a shell surface open (manifest ids).
SHELL_STEPS = [
    "02-launcher-search",
    "02-overview",
    "03-launcher-grid",
    # BL4863: EVERY bar popover must be proven open, not only the bell — loop 9
    # (the test laptop, build 202612080021) shipped 9 bare-desktop bar captures because the
    # root-owned /tmp/pc3-input.lock silenced the injector, and only two of the
    # popovers were in this list, so the self-check caught too little too late.
    "04-bar-notifications",
    "04-bar-notifications-list",
    "04-bar-wifi",
    "04-bar-volume",
    "04-bar-power",
    "04-bar-user",
    "04-bar-datetime",
    "04-bar-controlcenter",
    "04-bar-keyboard",
    "20-settings-focus-ring",
    "31-switcher",
    "32-switcher-files",
]
BASELINE = "01-desktop"
# BL4863: the focus-ring shot must also be a DISTINCT state, not a copy of the
# plain Display pane (loop 9 shipped the two byte-identical).
DISTINCT_PAIRS = [("20-settings-focus-ring", "20-settings-display")]
BAR_HEIGHT = 28  # logical px of the top bar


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


def body_below_bar(png):
    """(w, h, bpp, rows) of a capture with the top bar rows dropped."""
    w, h, bpp, rows = png
    return w, h - BAR_HEIGHT, bpp, rows[BAR_HEIGHT:]


def same(a, b):
    """Equal when size and every below-bar byte match (the clock ticks only in the bar)."""
    return a[:3] == b[:3] and a[3] == b[3]


def main(d):
    d = Path(d).expanduser()
    matches = list(d.glob(f"*-{BASELINE}.png"))
    if not matches:
        print(f"shell-proof: no baseline capture {BASELINE} in {d}; nothing to compare", file=sys.stderr)
        return False
    try:
        base_body = body_below_bar(read_png(matches[0]))
    except (ValueError, zlib.error, struct.error) as e:
        print(f"shell-proof: cannot read baseline {matches[0].name}: {e}", file=sys.stderr)
        return False

    ok = True
    for key in SHELL_STEPS:
        caps = list(d.glob(f"*-{key}.png"))
        if not caps:
            print(f"shell-proof: MISSING capture for {key} (the shell surface was never opened)", file=sys.stderr)
            ok = False
            continue
        try:
            cap_body = body_below_bar(read_png(caps[0]))
        except (ValueError, zlib.error, struct.error) as e:
            print(f"shell-proof: cannot read {caps[0].name}: {e}", file=sys.stderr)
            ok = False
            continue
        if same(base_body, cap_body):
            print(f"shell-proof: {caps[0].name} is the BARE DESKTOP — the surface {key} wants was not open at the grab", file=sys.stderr)
            ok = False
    for a, b in DISTINCT_PAIRS:
        ca, cb = list(d.glob(f"*-{a}.png")), list(d.glob(f"*-{b}.png"))
        if not ca or not cb:
            print(f"shell-proof: MISSING capture for {a} or {b} (distinct-state pair)", file=sys.stderr)
            ok = False
            continue
        try:
            ba, bb = read_png(ca[0]), read_png(cb[0])
        except (ValueError, zlib.error, struct.error) as e:
            print(f"shell-proof: cannot read {a}/{b}: {e}", file=sys.stderr)
            ok = False
            continue
        if same(ba, bb):
            print(f"shell-proof: {ca[0].name} is byte-identical to {cb[0].name} — the distinct state was not captured", file=sys.stderr)
            ok = False
    if ok:
        print(f"shell-proof: ok — {len(SHELL_STEPS)} shell-surface captures differ from the bare desktop")
    return ok


if __name__ == "__main__":
    if len(sys.argv) != 2:
        print(__doc__)
        sys.exit(2)
    sys.exit(0 if main(sys.argv[1]) else 1)
