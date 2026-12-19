#!/usr/bin/env python3
"""BL5622 (defect/40-motion-window-open-settled-caption, review 2026-12-18-0247, screen 40 item 27 1/5: "Its 'content
drawn' description conflicts with the accompanying image, which visibly contains no Files window. A mean-grey statistic
cannot validate window presence or correct content.").

The tour's settled endpoint shipped a strip that said "the same Files window at rest, content drawn" beside a frame of
the bare desktop, because the one number it had was a mean grey and the desktop's grey was close to the window's. A
mean says nothing about what is on the frame. This tool reads the frames themselves and answers the question the
strip asks, from the pixels: is the window on this frame, where is it, and is anything drawn inside it?

  extent <desk.png> <frame.png> <ref.png>
      how far the frame sits from each of the two ends, in cells of the coarse grid:

        window cells_desk=2242 bbox=3,0,71,53 cells_ref=4 levels=61
        missing cells_desk=3   bbox=25,2,27,2  cells_ref=2241 levels=-
        unreadable why=...

      cells_desk is what the frame drew over the bare desktop and cells_ref what still differs from the settled
      reference of the same window. A frame of the bare desktop is missing (cells_desk near 0, cells_ref near the
      whole window); the settled window is window with cells_ref near 0; a frame part way through the open is the one
      that is away from BOTH ends. The step reads a window's open with this instead of a mean grey: measured on PC3
      (18 Dec 2026) a dark Files window over the dark ribbon wallpaper moves the frame's mean grey by half a level
      (38.0 against 37.5) while 2242 of 5184 coarse cells change, so a brightness difference says nothing about
      whether the window is on the frame - the wallpaper decides the sign.

  content <desk.png> <frame.png> [<ref.png>]
      the bare desktop, the frame to judge, and - when the step has one - a settled reference of the very window
      (which says where that window sits). Prints one line:

        window  cells=2150 bbox=80,10,900,540 levels=37 ref=480 placed=93
        scatter cells=... bbox=... - the changed cells are spread thin over the frame: no single window region
        missing cells=0   - the frame is the desktop: no window is on it
        flat    cells=1400 bbox=... levels=2  - the region changed but nothing is drawn inside it
        misplaced cells=... bbox=... ref=480 placed=4 - the changed region is not where the reference's window is
        noref   ref=0     - the reference frame shows no window either: there is no window to place
        unreadable ...     - a frame could not be read (no ImageMagick, a missing or corrupt PNG)

      cells/bbox/levels/ref/placed are the coarse grid's numbers (96x54 = 5184 cells), so the caption can cite what
      was measured instead of asserting it. The verdict is never a guess: anything it cannot read or place is not
      "window".
"""
import argparse
import os
import re
import subprocess
import sys

# the coarse grid the tour's other measurements use (96x54 = 5184 cells): a window smaller than this is noise,
# not a window on the frame
GW, GH = 96, 54
CELLS = GW * GH
# a window covers at least this share of the frame's cells; the diff must fill at least this share of its own
# bounding box (scattered clock digits and a stray cursor are not a window); a drawn window carries at least
# this many distinct grey levels inside that box (a flat fill has one or two)
MIN_CELLS = 300
FILL = 0.35
MIN_LEVELS = 4
MIN_PLACED = 70  # % of the frame's changed cells that must lie inside the reference window's box


def fail(msg):
    sys.stderr.write("tour-window-proof: %s\n" % msg)
    sys.exit(2)


def grid(path):
    """The frame as a GW x GH list of grey levels (0-255); None when it cannot be read."""
    if not os.path.isfile(path):
        return None
    try:
        out = subprocess.run(
            ["convert", path, "-colorspace", "Gray", "-alpha", "off", "-scale", "%dx%d!" % (GW, GH),
             "-depth", "8", "txt:-"],
            capture_output=True, text=True, timeout=30)
    except (OSError, subprocess.SubprocessError):
        return None
    if out.returncode != 0:
        return None
    px = {}
    for line in out.stdout.splitlines():
        m = re.match(r"^(\d+),(\d+): \((\d+)", line)
        if m:
            x, y = int(m.group(1)), int(m.group(2))
            if 0 <= x < GW and 0 <= y < GH:
                px[(x, y)] = int(m.group(3))
    if len(px) != CELLS:
        return None
    return [[px[(x, y)] for x in range(GW)] for y in range(GH)]


def diff(a, b, tol=6):
    """(changed cells, bounding box x0,y0,x1,y1 inclusive, the changed cells) of two grids; the box is None when
    nothing changed."""
    cells, x0, y0, x1, y1 = [], None, None, None, None
    for y in range(GH):
        for x in range(GW):
            if abs(a[y][x] - b[y][x]) > tol:
                cells.append((x, y))
                x0 = x if x0 is None or x < x0 else x0
                x1 = x if x1 is None or x > x1 else x1
                y0 = y if y0 is None or y < y0 else y0
                y1 = y if y1 is None or y > y1 else y1
    return len(cells), ((x0, y0, x1, y1) if cells else None), cells


def levels_of(frame, cells):
    """The distinct grey levels of the cells that changed: what the frame drew over the desktop."""
    return len({frame[y][x] for x, y in cells})


def in_box(box, x, y):
    x0, y0, x1, y1 = box
    return x0 <= x <= x1 and y0 <= y <= y1


def content(desk_path, frame_path, ref_path=None):
    desk, frame = grid(desk_path), grid(frame_path)
    if desk is None or frame is None:
        which = "the bare desktop" if desk is None else "the frame"
        return "unreadable", {"why": "%s could not be read" % which}
    n, box, cells = diff(desk, frame)
    ref = None
    if ref_path:
        ref = grid(ref_path)
        if ref is None:
            return "unreadable", {"why": "the settled reference could not be read"}
    r_n, r_box, _ = diff(ref, desk) if ref is not None else (0, None, [])
    out = {"cells": n, "bbox": box, "ref": r_n if ref is not None else None}
    if ref is not None and r_n < MIN_CELLS:
        out["verdict"] = "noref"
        return out["verdict"], out
    if n < MIN_CELLS or box is None:
        out["verdict"] = "missing"
        return out["verdict"], out
    area = (box[2] - box[0] + 1) * (box[3] - box[1] + 1)
    if n < FILL * area:
        out["verdict"] = "scatter"  # changed cells spread thin over the frame: no single window region
        return out["verdict"], out
    # where the change is, before what is in it: a changed region that is not where the reference's window sits
    # is not that window, whatever it drew
    if r_box is not None:
        placed = sum(1 for x, y in cells if in_box(r_box, x, y))
        out["placed"] = placed
        out["overlap"] = sum(1 for y in range(max(box[1], r_box[1]), min(box[3], r_box[3]) + 1)
                             for x in range(max(box[0], r_box[0]), min(box[2], r_box[2]) + 1))
        r_area = (r_box[2] - r_box[0] + 1) * (r_box[3] - r_box[1] + 1)
        if placed * 100 < MIN_PLACED * n or out["overlap"] * 2 < r_area:
            out["verdict"] = "misplaced"
            return out["verdict"], out
    lv = levels_of(frame, cells)
    out["levels"] = lv
    if lv < MIN_LEVELS:
        out["verdict"] = "flat"  # the region changed but carries nothing drawn
        return out["verdict"], out
    out["verdict"] = "window"
    return out["verdict"], out


def extent(desk_path, frame_path, ref_path):
    """How far a frame sits from each of the two ends, in coarse cells. A frame of the bare desktop is "missing"
    (nothing of the window on it); the settled window is "window" with cells_ref near 0; a frame part way through the
    open is away from both ends. Nothing here has a sign: a window darker than its wallpaper and one lighter than it
    are the same distance from the desktop."""
    desk, frame, ref = grid(desk_path), grid(frame_path), grid(ref_path)
    if desk is None or frame is None or ref is None:
        which = [n for n, g in (("the bare desktop", desk), ("the frame", frame), ("the settled reference", ref)) if g is None]
        return "unreadable", {"why": "%s could not be read" % " and ".join(which)}
    n, box, cells = diff(desk, frame)
    r_n, _, _ = diff(ref, frame)
    out = {"cells_desk": n, "bbox": box, "cells_ref": r_n, "levels": levels_of(frame, cells) if cells else "-"}
    return ("missing" if n < MIN_CELLS else "window"), out


def fmt_extent(verdict, d):
    parts = ["cells_desk=%s" % d.get("cells_desk"),
             "bbox=%s" % (",".join(str(v) for v in d["bbox"]) if d.get("bbox") else "-"),
             "cells_ref=%s" % d.get("cells_ref"), "levels=%s" % d.get("levels", "-")]
    if verdict == "unreadable":
        parts = ["why=%s" % d.get("why")]
    return " ".join(parts)


def fmt(verdict, d):
    parts = ["cells=%s" % d.get("cells"), "bbox=%s" % (",".join(str(v) for v in d["bbox"]) if d.get("bbox") else "-"),
             "levels=%s" % d.get("levels", "-"), "ref=%s" % d.get("ref", "-"), "placed=%s" % d.get("placed", "-")]
    if verdict == "unreadable":
        parts = ["why=%s" % d.get("why")]
    return " ".join(parts)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("cmd", choices=["content", "extent"])
    ap.add_argument("frames", nargs="+", help="content: <desk.png> <frame.png> [<ref.png>]; extent: <desk.png> <frame.png> <ref.png>")
    args = ap.parse_args()
    if args.cmd == "extent":
        if len(args.frames) != 3:
            fail("extent takes <desk.png> <frame.png> <ref.png>")
        verdict, d = extent(*args.frames)
        print("%s %s" % (verdict, fmt_extent(verdict, d)))
        # 0 when the window is on the frame, 1 when it is not (a readable answer), 2 when nothing could be read
        sys.exit(0 if verdict == "window" else (2 if verdict == "unreadable" else 1))
    if args.cmd != "content":
        fail("unknown command %s" % args.cmd)
    if len(args.frames) < 2 or len(args.frames) > 3:
        fail("content takes <desk.png> <frame.png> [<ref.png>]")
    ref = args.frames[2] if len(args.frames) == 3 else None
    verdict, d = content(args.frames[0], args.frames[1], ref)
    print("%s %s" % (verdict, fmt(verdict, d)))
    # a verdict other than "window" is a failure of the proof, not a pass: exit non-zero so a caller that checks
    # the exit status cannot ship a frame it never proved
    sys.exit(0 if verdict == "window" else 1)


if __name__ == "__main__":
    main()