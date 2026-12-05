#!/usr/bin/env python3
"""Generate the Sankasi XCursor theme (cursors/ inside the Sankasi and Sankasi-Dark icon themes).

Drawn from code with PIL (no third-party artwork): a dark pointer with a white outline for the light appearance (Sankasi) and a
white pointer with a dark outline for the dark appearance (Sankasi-Dark). Nominal sizes 24, 32, 48 (the Settings pointer sizes:
Normal, Large, Extra large) plus 64 and 96 so a 2x output still gets a sharp image. Hot spots are exact per shape.
Run: python3 tools/icons/gen_cursors.py   (needs Pillow; the output is committed, the SVG check does not compare cursors/)
"""
import math
import os
import struct

from PIL import Image, ImageChops, ImageDraw, ImageFilter

ROOT = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
THEMES = {"Sankasi": False, "Sankasi-Dark": True}
SIZES = [24, 30, 32, 40, 48, 60, 64, 96]   # 1x: 24/32/48; 1.25x: 30/40/60; 2x: 48/64/96 (a nominal size for every pointer size at every scale)
G = 32.0          # design grid: every shape is drawn on 32 x 32 units, the cursor image is size x size
SS = 4            # supersampling

# ---- shapes: each returns (list of draw callbacks on an ImageDraw in grid units, hotspot) -------------------------------
def poly(pts):
    return lambda d, s: d.polygon([(x * s, y * s) for x, y in pts], fill=255)
def rrect(x0, y0, x1, y1, r):
    return lambda d, s: d.rounded_rectangle([x0 * s, y0 * s, x1 * s, y1 * s], radius=r * s, fill=255)
def circle(cx, cy, r):
    return lambda d, s: d.ellipse([(cx - r) * s, (cy - r) * s, (cx + r) * s, (cy + r) * s], fill=255)
def ring(cx, cy, r, w):
    def f(d, s):
        d.ellipse([(cx - r) * s, (cy - r) * s, (cx + r) * s, (cy + r) * s], outline=255, width=max(1, int(w * s)))
    return f
def line(x0, y0, x1, y1, w):
    def f(d, s):
        d.line([(x0 * s, y0 * s), (x1 * s, y1 * s)], fill=255, width=max(1, int(w * s)))
        for x, y in ((x0, y0), (x1, y1)):
            d.ellipse([(x - w / 2) * s, (y - w / 2) * s, (x + w / 2) * s, (y + w / 2) * s], fill=255)
    return f
def rot(pts, deg, cx=16, cy=16):
    a = math.radians(deg); c, sn = math.cos(a), math.sin(a)
    return [(cx + (x - cx) * c - (y - cy) * sn, cy + (x - cx) * sn + (y - cy) * c) for x, y in pts]

ARROW = [(5, 2.5), (5, 24.5), (10.2, 19.6), (14, 28.2), (18, 26.4), (14.3, 18), (21.5, 17.8)]
def arrow(dx=0, dy=0, k=1.0):
    return poly([(5 + (x - 5) * k + dx, 2.5 + (y - 2.5) * k + dy) for x, y in ARROW])

DARROW = [(3, 16), (9.5, 9.5), (9.5, 13.6), (22.5, 13.6), (22.5, 9.5), (29, 16), (22.5, 22.5), (22.5, 18.4), (9.5, 18.4), (9.5, 22.5)]
def darrow(deg):
    return poly(rot(DARROW, deg))

def hand_parts(open_=False, fist=False):
    if fist:
        return [rrect(8, 13, 25, 27, 5), rrect(8.5, 11, 25, 17, 2.8), rrect(5.5, 15.5, 11, 23.5, 2.6)]
    if open_:
        return [rrect(8, 14, 25, 27, 5.5), rrect(8.5, 5, 12.6, 18, 2.0), rrect(12.6, 3, 16.7, 18, 2.0), rrect(16.7, 4, 20.8, 18, 2.0),
                rrect(20.8, 7, 24.9, 19, 2.0), rrect(4.5, 15, 10.5, 22.5, 2.6)]
    return [rrect(11.5, 2.5, 15.9, 17, 2.1), rrect(15.9, 10, 19.4, 20, 1.8), rrect(19.4, 11, 23, 20, 1.8), rrect(23, 12.5, 26.5, 20, 1.7),
            rrect(9, 14, 26.5, 27, 5.5), rrect(6, 15.5, 12, 23.5, 2.7)]

def dash(cx, cy, r0, r1, ang, w, alpha):
    """A round-capped radial dash at angle `ang`, drawn at `alpha` strength (255 * alpha in the mask)."""
    def f(d, s):
        x0, y0 = cx + r0 * math.cos(ang), cy + r0 * math.sin(ang)
        x1, y1 = cx + r1 * math.cos(ang), cy + r1 * math.sin(ang)
        v = int(255 * alpha)
        d.line([(x0 * s, y0 * s), (x1 * s, y1 * s)], fill=v, width=max(1, int(w * s)))
        for x, y in ((x0, y0), (x1, y1)):
            d.ellipse([(x - w / 2) * s, (y - w / 2) * s, (x + w / 2) * s, (y + w / 2) * s], fill=v)
    return f

def spinner_dots(frame, nframes=12, cx=16, cy=16, r0=6.0, r1=11.5, w=2.6, dashes=12):
    """An activity indicator: twelve dashes, the head one at full strength and a tail fading behind it; the head moves one dash a frame
    (12 frames, 80 ms each)."""
    out = []
    head = frame / nframes * dashes
    for i in range(dashes):
        age = (head - i) % dashes
        alpha = max(0.16, 1.0 - age / dashes * 0.92)
        out.append(dash(cx, cy, r0, r1, 2 * math.pi * i / dashes - math.pi / 2, w, alpha))
    return out

def q_mark(cx, cy, k):
    def f(d, s):
        x0, y0, x1, y1 = (cx - 3.2 * k) * s, (cy - 5.2 * k) * s, (cx + 3.2 * k) * s, (cy + 1.2 * k) * s
        d.arc([x0, y0, x1, y1], 200, 20, fill=255, width=max(1, int(1.6 * k * s)))
        d.line([(cx + 0.6 * k) * s, (cy - 0.8 * k) * s, cx * s, (cy + 2.2 * k) * s], fill=255, width=max(1, int(1.6 * k * s)))
        d.ellipse([(cx - 0.9 * k) * s, (cy + 3.4 * k) * s, (cx + 0.9 * k) * s, (cy + 5.0 * k) * s], fill=255)
    return f

# name -> (parts(frame), hotspot, nframes)
def cursors():
    c = {}
    c["left_ptr"] = (lambda f: [arrow()], (5, 2.5), 1)
    c["text"] = (lambda f: [rrect(10.5, 3, 21.5, 5.6, 1.2), rrect(14.8, 3.5, 17.2, 28.5, 1.0), rrect(10.5, 26.4, 21.5, 29, 1.2)], (16, 16), 1)
    c["pointer"] = (lambda f: hand_parts(), (13.7, 2.6), 1)
    c["grab"] = (lambda f: hand_parts(open_=True), (15, 16), 1)
    c["grabbing"] = (lambda f: hand_parts(fist=True), (15, 18), 1)
    c["crosshair"] = (lambda f: [rrect(15, 3, 17, 13, 0.9), rrect(15, 19, 17, 29, 0.9), rrect(3, 15, 13, 17, 0.9), rrect(19, 15, 29, 17, 0.9)], (16, 16), 1)
    c["ew-resize"] = (lambda f: [darrow(0)], (16, 16), 1)
    c["ns-resize"] = (lambda f: [darrow(90)], (16, 16), 1)
    c["nwse-resize"] = (lambda f: [darrow(45)], (16, 16), 1)
    c["nesw-resize"] = (lambda f: [darrow(-45)], (16, 16), 1)
    c["move"] = (lambda f: [darrow(0), darrow(90)], (16, 16), 1)
    c["not-allowed"] = (lambda f: [ring(16, 16, 10.5, 3.4), line(9, 9, 23, 23, 3.4)], (16, 16), 1)
    c["zoom-in"] = (lambda f: [ring(13, 13, 8, 3), line(19, 19, 27, 27, 3.6), line(9.5, 13, 16.5, 13, 2), line(13, 9.5, 13, 16.5, 2)], (13, 13), 1)
    c["zoom-out"] = (lambda f: [ring(13, 13, 8, 3), line(19, 19, 27, 27, 3.6), line(9.5, 13, 16.5, 13, 2)], (13, 13), 1)
    c["wait"] = (lambda f: spinner_dots(f), (16, 16), 12)
    c["progress"] = (lambda f: [arrow(k=0.92)] + spinner_dots(f, cx=23.5, cy=23.5, r0=2.6, r1=5.6, w=1.7), (5, 2.5), 12)
    c["help"] = (lambda f: [arrow(k=0.92), circle(23.5, 23.5, 7.2), ("cut", q_mark(23.5, 22.2, 0.9))], (5, 2.5), 1)
    c["copy"] = (lambda f: [arrow(k=0.92), circle(24, 24, 6.6), ("cut", line(20.4, 24, 27.6, 24, 1.8)), ("cut", line(24, 20.4, 24, 27.6, 1.8))], (5, 2.5), 1)
    return c

ALIASES = {
    "left_ptr": ["default", "arrow", "top_left_arrow", "right_ptr", "dnd-ask", "context-menu"],
    "text": ["xterm", "ibeam", "vertical-text"],
    "pointer": ["hand1", "hand2", "pointing_hand", "alias", "link", "openhand"],
    "grab": ["openhand"], "grabbing": ["closedhand", "dnd-none", "dnd-move"],
    "crosshair": ["cross", "tcross", "cell"],
    "ew-resize": ["sb_h_double_arrow", "h_double_arrow", "col-resize", "e-resize", "w-resize", "left_side", "right_side", "split_h", "size_hor", "split-h"],
    "ns-resize": ["sb_v_double_arrow", "v_double_arrow", "row-resize", "n-resize", "s-resize", "top_side", "bottom_side", "split_v", "size_ver", "split-v"],
    "nwse-resize": ["nw-resize", "se-resize", "top_left_corner", "bottom_right_corner", "size_fdiag"],
    "nesw-resize": ["ne-resize", "sw-resize", "top_right_corner", "bottom_left_corner", "size_bdiag"],
    "move": ["fleur", "all-scroll", "size_all"],
    "not-allowed": ["X_cursor", "forbidden", "crossed_circle", "dnd-no-drop", "no-drop", "circle"],
    "wait": ["watch"], "progress": ["left_ptr_watch", "half-busy"],
    "help": ["question_arrow", "whats_this", "left_ptr_help"],
    "copy": ["dnd-copy"],
}
ALIASES["pointer"] = [a for a in ALIASES["pointer"] if a != "openhand"]

# ---- rendering ------------------------------------------------------------------------------------------------------------
def erf_t(r, sigma):  # threshold (0-255) that expands a blurred edge by r
    phi = 0.5 * (1 + math.erf((r / sigma) / math.sqrt(2)))
    return int(255 * (1 - phi))

def render(parts, hot, size, dark, frame_parts=None):
    S = size * SS
    s = S / G
    body = Image.new("L", (S, S), 0)
    d = ImageDraw.Draw(body)
    cut = Image.new("L", (S, S), 0)
    cd = ImageDraw.Draw(cut)
    for p in parts:
        if isinstance(p, tuple):      # ("cut", fn): punched out of the body (the "?" and "+" of the badges)
            p[1](cd, s)
        else:
            p(d, s)
    # the hot spot is a whole pixel: shift the drawing so its tip lands exactly on it (a tip between pixels is blurry at 1.25x)
    hx, hy = hot[0] * size / G, hot[1] * size / G
    hpx, hpy = int(round(hx)), int(round(hy))
    dx, dy = int(round((hpx - hx) * SS)), int(round((hpy - hy) * SS))
    if dx or dy:
        body = ImageChops.offset(body, dx, dy)
        cut = ImageChops.offset(cut, dx, dy)
    r = 1.3 * (size / 24.0) * SS * 0.75   # outline radius in supersampled px
    sigma = max(r * 0.8, 1.0)
    outline = body.point(lambda v: 255 if v > 6 else 0).filter(ImageFilter.GaussianBlur(sigma)).point(lambda v, t=erf_t(r, sigma): 255 if v >= t else 0)
    shadow = outline.filter(ImageFilter.GaussianBlur(1.2 * (size / 24.0) * SS)).point(lambda v: int(v * 0.42))
    shadow = ImageChops.offset(shadow, 0, int(1.0 * (size / 24.0) * SS))
    top, bot = (("#FFFFFF", "#D3D9E3"), "#14171C") if dark else (("#2C323D", "#0D1015"), "#FFFFFF")
    out = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    out.paste(Image.new("RGBA", (S, S), (0, 0, 0, 255)), (0, 0), shadow)
    rim = bot
    out.paste(Image.new("RGBA", (S, S), rim), (0, 0), outline)
    # body gradient top -> bottom
    grad = Image.new("RGBA", (S, S))
    t0 = [int(top[0][i:i + 2], 16) for i in (1, 3, 5)]; t1 = [int(top[1][i:i + 2], 16) for i in (1, 3, 5)]
    gd = ImageDraw.Draw(grad)
    for y in range(S):
        k = y / (S - 1)
        gd.line([(0, y), (S, y)], fill=tuple(round(a + (b - a) * k) for a, b in zip(t0, t1)) + (255,))
    body = ImageChops.subtract(body, cut)
    out.paste(grad, (0, 0), body)
    # soft top highlight inside the body (gives it the lacquered look)
    hl = ImageChops.multiply(body, Image.linear_gradient("L").resize((S, S)).point(lambda v: max(0, 255 - v * 3) // 3 if True else 0))
    out.paste(Image.new("RGBA", (S, S), (255, 255, 255, 255)), (0, 0), hl.point(lambda v: v // 2) if not dark else hl.point(lambda v: v // 3))
    small = out.convert("RGBa").resize((size, size), Image.LANCZOS)
    px = small.tobytes()            # premultiplied RGBA
    argb = bytearray()
    for i in range(0, len(px), 4):
        argb += bytes((px[i + 2], px[i + 1], px[i], px[i + 3]))
    return bytes(argb), (hpx, hpy)

def xcursor(images):
    """images: list of (nominal, w, h, xhot, yhot, delay_ms, argb bytes)."""
    n = len(images)
    off = 16 + 12 * n
    toc, chunks = b"", b""
    for nominal, w, h, xh, yh, delay, data in images:
        toc += struct.pack("<III", 0xFFFD0002, nominal, off + len(chunks))
        chunks += struct.pack("<IIIIIIIII", 36, 0xFFFD0002, nominal, 1, w, h, xh, yh, delay) + data
    return b"Xcur" + struct.pack("<III", 16, 0x10000, n) + toc + chunks

def main():
    out_root = os.environ.get("SANKASI_ICON_OUT_ROOT") or os.path.join(ROOT, "design", "icon-theme")
    cs = cursors()
    for theme, dark in THEMES.items():
        d = os.path.join(out_root, theme, "cursors")
        os.makedirs(d, exist_ok=True)
        for name, (parts_fn, hot, nframes) in cs.items():
            imgs = []
            for size in SIZES:
                for f in range(nframes):
                    data, (xh, yh) = render(parts_fn(f), hot, size, dark)
                    imgs.append((size, size, size, xh, yh, 80 if nframes > 1 else 0, data))
            with open(os.path.join(d, name), "wb") as fh:
                fh.write(xcursor(imgs))
        for target, names in ALIASES.items():
            for a in names:
                p = os.path.join(d, a)
                if not os.path.lexists(p) and a != target:
                    os.symlink(target, p)
    print("wrote cursors to", out_root)

if __name__ == "__main__":
    main()
