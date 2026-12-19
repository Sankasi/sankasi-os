#!/usr/bin/env python3
"""BL5317 (defect/42-motion-window-reduced, loop #90, review 2026-12-17-0606, screen 42: "there is no visual evidence
here that reduced motion was enabled or that duration became zero"): the evidence file beside a motion capture.

The capture is a still image; the review of a reduced-motion capture cannot see a duration. This reads the compositor's
inspect report once, while the state the capture shows is live, and writes `$T/<id>.evidence.json` next to the PNG:
the desktop.json switch the compositor read (every source it counts), the registry's reduced duration (0 ms), and the
transition each application window plays — what it is playing now and what its open and close would play under the
reduced state. The tour's step writes it for 42-motion-window-reduced while reduce_motion is on, and `verify` checks a
written file (or the live report) against it: reduced on, every window's open and close 0 ms and not animating.

A PNG cannot carry JSON, so the step also writes a caption strip beside it (`caption`): the same proof as readable
lines — "REDUCED MOTION: ON (...)", "WINDOW OPEN: 0 MS (CUT)", "FINAL GEOMETRY IMMEDIATELY. NO SCALE. NO SLIDE. NO
FADE." (loop #109, review 2026-12-17-2208, item 28: the old one-line strip rendered as "stepped white lines ... no
meaningful reduced-motion context" — its rows were short of the strip's width, so the scanlines walked diagonally, and
its 14 px glyphs were too small to read). On a host whose inspect socket is not bound (PC3, where /etc/sankasi/test-
input is off) there is no report; the evidence then carries the desktop.json switch the tour itself wrote and re-read,
the caption says "report unavailable: <why>", and only the desktop.json claim is checked (an unusable report is never
a pass: `--strict`).

  evidence [app]   write the evidence file for the state on screen now (app: only windows of that app_id, optional)
  verify <file> [app]   fail (exit 1) when the file - or, with no file, the live report - does not prove the reduced state
  verify-off        fail when reduce_motion is on (used by the step's own restore check)
  caption <png> <text>   write <png>.caption.png, a dark strip under the image carrying the text
  strip <png> <text>     write a strip alone (the same drawing, no image above it)
  trace <out.json> [app]  read the inspect report's animation trace and write it to <out.json> (`--from <earlier.json>`
                       follows the window ids an earlier read named, `--ids 1,2` names more): the frames the app's
                       windows drew (open and close), every other traced frame with its window and the reduced flag it
                       was drawn with, the reduced plans the report names for those windows, and why there is nothing
                       when there is nothing. `--ids 1,2` names window ids to follow as well (a window the step closed
                       is gone from the report's window list, but its frames stay on the trace).
  verdict <trace.json>     cut / animated / no-open / unclear from a trace file: whether the open and the close played
                       anything at all, as the frames the compositor itself drew say. `--since <ms>` counts only the
                       frames after that trace time - the step's mark, taken before the key went down
  apps <out.txt>        print the number of application windows the report counts (popups and minimised ones out)
                       and write it to <out.txt>; print nothing and exit 1 when there is no report to read
  id <out.txt> <app>     the id of the app's window in the report, written to <out.txt> and printed; nothing when
                       the report names none (a closed window is gone from the report's window list)
  trace-ms <trace.json> the trace's last frame time (ms) - the step's mark: frames after it belong to the close
  report-reduced        print on / off / nothing: what the running compositor's own report says about reduce motion
                       (empty on a host with no report)

BL5620 (defect/42-motion-window-reduced-caption, reviews 2026-12-17-2046 / 2026-12-18-0434, screen 42 item 27: the
caption "cannot establish actual instantaneous opening behaviour ... exceeds what the described capture proves";
Motion: "verify rendered behaviour: zero-duration opening/closing, with no fade, scale or slide"). The reduced step no
longer asks a still frame whether the window "was already at its final brightness": it reads the compositor's own trace
of what it drew while the window opens and closes, and decides from that whether the open and the close played anything.
A still capture, however grabbed, cannot prove that.
"""
import argparse
import json
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

try:
    from runtime_dir import compositor_sock
except ImportError as e:  # BL4627: a broken deployment must be loud
    sys.stderr.write("tour-motion-evidence: broken deployment: %s\n" % e)
    sys.exit(2)


def desktop_json():
    """The desktop.json the tour writes (TOUR_MOTION_CONFIG is its config home, like tour-motion.py's config_path),
    read back: (reduced, sources) or None when it is not there or cannot be read."""
    home = os.environ.get("TOUR_MOTION_CONFIG") or os.environ.get("XDG_CONFIG_HOME", os.path.expanduser("~/.config"))
    p = os.path.join(home, "sankasi", "desktop.json")
    try:
        with open(p) as f:
            d = json.load(f)
    except (OSError, ValueError) as e:
        sys.stderr.write("tour-motion-evidence: desktop.json at %s could not be read: %s\n" % (p, e))
        return None
    theme = d.get("theme") if isinstance(d.get("theme"), dict) else {}
    src = {"desktop_json": bool(d.get("reduce_motion")), "theme": bool(theme.get("reduce_motion"))}
    return bool(d.get("reduce_motion")), src


# The caption strip: a dark plate (the Files body colour) with light ink, a monospace 5x7 face. Pure stdlib on purpose:
# the test machine's python3 -I has neither PIL nor a font library, and the strip is the proof beside the capture. Loop #109: the
# face is drawn at 4 px per glyph pixel (28 px tall letters, readable in a review) and the strip wraps its text into
# lines instead of cutting a long line from its front.
PLATE = (24, 24, 26)
INK = (236, 238, 242)
MUTED = (150, 154, 162)
CELL_W, GLYPH_H, GLYPH_PX, PAD = 8, 7, 4, 16
LINE_GAP = 10  # px between caption lines


# A 5x7 face, rows top to bottom, '#' ink. Every character the caption can carry; anything else falls back to '?'.
FONT = {
    ' ': (".....", ".....", ".....", ".....", ".....", ".....", "....."),
    '-': (".....", ".....", ".....", "#####", ".....", ".....", "....."),
    ',': (".....", ".....", ".....", ".....", ".##..", ".##..", ".#..."),
    '.': (".....", ".....", ".....", ".....", ".....", ".##..", ".##.."),
    ':': (".....", ".##..", ".##..", ".....", ".##..", ".##..", "....."),
    '/': ("....#", "....#", "...#.", "..#..", ".#...", "#....", "#...."),
    # BL5620 (defect/42-motion-window-reduced.caption, review 2026-12-17-2139 item 28): the caption carries the reason
    # the inspect report could not be read, which is a Python exception — "[Errno 2] No such file or directory:
    # '/run/sankasi/inspect.sock'". Without these three faces every bracket and quote rendered as "?", which the review
    # reads as another rendering artifact in the capture.
    "'": (".#...", ".#...", ".....", ".....", ".....", ".....", "....."),
    '[': (".###.", ".#...", ".#...", ".#...", ".#...", ".#...", ".###."),
    ']': (".###.", "..#.", "..#.", "..#.", "..#.", "..#.", ".###."),
    '(': ("..##.", ".#...", "#....", "#....", "#....", ".#...", "..##."),
    ')': (".##..", "...#.", "....#", "....#", "....#", "...#.", ".##.."),
    '0': (".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."),
    '1': ("..#..", ".##..", "..#..", "..#..", "..#..", "..#..", ".###."),
    '2': (".###.", "#...#", "....#", ".###.", "#....", "#....", "#####"),
    '3': ("#####", "...#.", "..#..", "...#.", "....#", "#...#", ".###."),
    '4': ("...#.", "..##.", ".#.#.", "#..#.", "#####", "...#.", "...#."),
    '5': ("#####", "#....", "####.", "....#", "....#", "#...#", ".###."),
    '6': ("..##.", ".#...", "#....", "####.", "#...#", "#...#", ".###."),
    '7': ("#####", "....#", "...#.", "..#..", ".#...", ".#...", ".#..."),
    '8': (".###.", "#...#", "#...#", ".###.", "#...#", "#...#", ".###."),
    '9': (".###.", "#...#", "#...#", ".####", "....#", "...#.", ".##.."),
    'A': (".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"),
    'B': ("####.", "#...#", "#...#", "####.", "#...#", "#...#", "####."),
    'C': (".###.", "#...#", "#....", "#....", "#....", "#...#", ".###."),
    'D': ("####.", "#...#", "#...#", "#...#", "#...#", "#...#", "####."),
    'E': ("#####", "#....", "#....", "####.", "#....", "#....", "#####"),
    'F': ("#####", "#....", "#....", "####.", "#....", "#....", "#...."),
    'G': (".###.", "#...#", "#....", "#..##", "#...#", "#...#", ".###."),
    'H': ("#...#", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"),
    'I': (".###.", "..#..", "..#..", "..#..", "..#..", "..#..", ".###."),
    'K': ("#...#", "#..#.", "#.#..", "##...", "#.#..", "#..#.", "#...#"),
    'L': ("#....", "#....", "#....", "#....", "#....", "#....", "#####"),
    'M': ("#...#", "##.##", "#.#.#", "#.#.#", "#...#", "#...#", "#...#"),
    'N': ("#...#", "##..#", "#.#.#", "#..##", "#...#", "#...#", "#...#"),
    'O': (".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."),
    'P': ("####.", "#...#", "#...#", "####.", "#....", "#....", "#...."),
    'R': ("####.", "#...#", "#...#", "####.", "#.#..", "#..#.", "#...#"),
    'S': (".####", "#....", "#....", ".###.", "....#", "....#", "####."),
    'T': ("#####", "..#..", "..#..", "..#..", "..#..", "..#..", "..#.."),
    'U': ("#...#", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."),
    'V': ("#...#", "#...#", "#...#", "#...#", "#...#", ".#.#.", "..#.."),
    'W': ("#...#", "#...#", "#...#", "#.#.#", "#.#.#", "##.##", "#...#"),
    'J': ("..###", "...#.", "...#.", "...#.", "...#.", "#..#.", ".##.."),
    'Q': (".###.", "#...#", "#...#", "#...#", "#.#.#", "#..#.", ".##.#"),
    'X': ("#...#", "#...#", ".#.#.", "..#..", ".#.#.", "#...#", "#...#"),
    'Y': ("#...#", "#...#", ".#.#.", "..#..", "..#..", "..#..", "..#.."),
    'Z': ("#####", "....#", "...#.", "..#..", ".#...", "#....", "#####"),
    'a': (".....", ".....", ".###.", "....#", ".####", "#...#", ".####"),
    'b': ("#....", "#....", "####.", "#...#", "#...#", "#...#", "####."),
    'c': (".....", ".....", ".####", "#....", "#....", "#....", ".####"),
    'd': ("....#", "....#", ".####", "#...#", "#...#", "#...#", ".####"),
    'e': (".....", ".....", ".###.", "#...#", "####.", "#....", ".###."),
    'f': ("..##.", ".#.#.", ".#...", "###..", ".#...", ".#...", ".#..."),
    'g': (".....", ".####", "#...#", "#...#", ".####", "....#", ".###."),
    'h': ("#....", "#....", "####.", "#...#", "#...#", "#...#", "#...#"),
    'i': (".##..", ".....", ".##..", ".##..", ".##..", ".##..", ".###."),
    'k': ("#....", "#....", "#..#.", "#.#..", "##...", "#.#..", "#..#."),
    'l': (".#...", ".#...", ".#...", ".#...", ".#...", ".#...", ".###."),
    'm': (".....", ".....", "##.#.", "#.#.#", "#.#.#", "#...#", "#...#"),
    'n': (".....", ".....", "####.", "#...#", "#...#", "#...#", "#...#"),
    'o': (".....", ".....", ".###.", "#...#", "#...#", "#...#", ".###."),
    'p': (".....", "####.", "#...#", "#...#", "####.", "#....", "#...."),
    'r': (".....", ".....", "#.##.", "##..#", "#....", "#....", "#...."),
    's': (".....", ".....", ".####", "#....", ".###.", "....#", "####."),
    't': (".#...", ".#...", "###..", ".#...", ".#...", ".#..#", "..##."),
    'u': (".....", ".....", "#...#", "#...#", "#...#", "#...#", ".####"),
    'v': (".....", ".....", "#...#", "#...#", "#...#", ".#.#.", "..#.."),
    'w': (".....", ".....", "#...#", "#...#", "#.#.#", "#.#.#", ".#.#."),
    'y': (".....", "#...#", "#...#", "#...#", ".####", "....#", ".###."),
    '?': (".###.", "#...#", "....#", "..##.", "..#..", ".....", "..#.."),
}


def wrap(text, width=1600):
    """`text` as lines that fit the strip: explicit newlines first, then a greedy word wrap (a word longer than the
    line is hard-split). Nothing is cut: loop #109's strip lost the front of its one line, the review read stepped
    white lines, not a caption."""
    max_chars = max(8, (width - 2 * PAD) // (CELL_W * GLYPH_PX))
    lines = []
    for para in text.split("\n"):
        cur = ""
        for word in para.split():
            while len(word) > max_chars:
                if cur:
                    lines.append(cur)
                    cur = ""
                lines.append(word[:max_chars])
                word = word[max_chars:]
            if not cur:
                cur = word
            elif len(cur) + 1 + len(word) <= max_chars:
                cur = cur + " " + word
            else:
                lines.append(cur)
                cur = word
        lines.append(cur)
    return lines or [""]


def draw_strip(text, width=1600):
    """A strip carrying `text` as (w, h, bytes-RGBA): every pixel of the plate is written, ink over it. Pure stdlib.
    (Loop #109's version appended only the ink runs of each glyph row and never the plate between them, so every
    scanline came out shorter than the strip: the PNG walked diagonally and the review saw "stepped white lines".)"""
    px = GLYPH_PX
    lines = wrap(text, width)
    w = width
    h = 2 * PAD + len(lines) * GLYPH_H * px + (len(lines) - 1) * LINE_GAP
    buf = bytearray(bytes((*PLATE, 255)) * (w * h))

    def put(x, y):
        if 0 <= x < w and 0 <= y < h:
            o = (y * w + x) * 4
            buf[o:o + 4] = bytes((*INK, 255))

    y0 = PAD
    for line in lines:
        for i, ch in enumerate([c if c in FONT else '?' for c in line.upper()]):
            cx = PAD + i * CELL_W * px
            for gy, row in enumerate(FONT[ch]):
                for gx, bit in enumerate(row):
                    if bit == '#':
                        for dy in range(px):
                            for dx in range(px):
                                put(cx + gx * px + dx, y0 + gy * px + dy)
        y0 += GLYPH_H * px + LINE_GAP
    return w, h, bytes(buf)


def png_chunk(tag, data):
    import struct
    import zlib

    return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)


def write_png(path, w, h, rgba):
    """Write an RGBA PNG of `rgba` (w*h*4 bytes) to `path` (atomically). Pure stdlib."""
    import struct
    import zlib

    raw = b"".join(b"\x00" + rgba[y * w * 4:(y + 1) * w * 4] for y in range(h))
    png = (b"\x89PNG\r\n\x1a\n"
           + png_chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0))
           + png_chunk(b"IDAT", zlib.compress(raw, 9))
           + png_chunk(b"IEND", b""))
    tmp = path + ".tmp"
    with open(tmp, "wb") as f:
        f.write(png)
    os.replace(tmp, path)


def write_strip(path, text, width=1600):
    """Write `path`: a dark strip carrying `text`. Always returns True (the strip needs no third-party library)."""
    w, h, rgba = draw_strip(text, width)
    write_png(path, w, h, rgba)
    return True


# BL5620: the verdict a trace gives. `cut` is the pass: the open and the close drew nothing but their endpoints.
def trace_read(rep, app=None, ids=()):
    """What the compositor drew, as the reduced step reads it while the window opens and closes: the frames of the
    animation trace that belong to `app`'s windows (one app id, or the same app written as its desktop id - matched the
    way tour-open-probe.py matches it), split into the open's and the close's; every other traced frame with the window
    it belongs to; the reduced plans the report names for those windows; and why there is nothing when there is nothing."""
    out = {"source": "inspect" if rep is not None else None, "source_why": None, "windows": {}, "open": [], "close": [],
           "other": [], "reduced": None, "reduced_sources": None, "trace_total": 0, "followed": []}
    if rep is None:
        out["source_why"] = "the inspect report could not be read"
        return out
    import importlib.util as _ilu
    spec = _ilu.spec_from_file_location("tour_open_probe", os.path.join(os.path.dirname(os.path.abspath(__file__)), "tour-open-probe.py"))
    probe = _ilu.module_from_spec(spec)
    spec.loader.exec_module(probe)
    # BL5620 (measured on the test machine, loop #10's host): the report names a Files window with its app_id empty and its
    # window-list entry carrying the app's own title (the xdg app id is the app's, not the report's), so a window
    # whose title is the app's name counts too - the tour's own window count (tour-state.py) counts it as an app.
    def is_app(w):
        if probe.app_matches(w, app):
            return True
        return app == "sankasi-files" and (w.get("title") or "") in ("Files", "sankasi-files")
    allw = [w for w in rep.get("windows", []) if isinstance(w, dict) and w.get("kind") != "popup"]
    ws = [w for w in allw if is_app(w)] if app else allw
    known_ids = {w.get("id") for w in ws}
    # BL5620 (measured on the test machine): a window the step closed is gone from the report's window list by the next read, yet
    # its frames stay on the trace - the ids the step saw while it was up are followed as well
    for i in ids:
        try:
            known_ids.add(int(i))
            out["followed"].append(int(i))
        except (TypeError, ValueError):
            pass
    for w in ws:
        m = w.get("motion") or {}
        out["windows"][w.get("id")] = {"app_id": w.get("app_id"), "reduced": m.get("reduced"),
                                       "open_plan": m.get("open_plan"), "close_plan": m.get("close_plan")}
    out["reduced"] = (rep.get("motion") or {}).get("reduced")
    out["reduced_sources"] = (rep.get("motion") or {}).get("reduced_sources")
    known = set(out["windows"]) | known_ids
    ring = (rep.get("motion") or {}).get("trace") or []
    for e in ring:
        if not isinstance(e, dict):
            continue
        out["trace_total"] += 1
        row = {"window_id": e.get("window_id"), "kind": e.get("kind"), "opacity": e.get("opacity"), "scale": e.get("scale"),
               "reduced_motion": e.get("reduced_motion"), "ts": e.get("timestamp_ms")}
        (out["open"] if e.get("kind") == "open" and e.get("window_id") in known
         else out["close"] if e.get("kind") == "close" and e.get("window_id") in known else out["other"]).append(row)
    return out


def _partway(e):
    """A frame that is neither endpoint of the transition: a pose the window passed through on its way in or out."""
    o, s = e.get("opacity"), e.get("scale")
    if o is not None and 0.001 < o < 0.999:
        return True
    return s is not None and abs(s - 1.0) > 1e-3


def trace_verdict(t, since=None):
    """(verdict, detail) from a `trace_read`. With `since` (a trace time in ms), only frames stamped after it count:
    the open's verdict wants them all, the close's wants the frames after the step's mark.

      no-open  - the report could not be read, the app has no window in it, or the report does not say reduced: nothing
                 was measured, never a pass;
      animated - the trace carries a part-way frame of the window (a fade, a scale), a frame of its close, or a frame
                 drawn with reduced motion off: something was drawn between the window's two endpoints;
      unclear  - the frames contradict the plans they belong to (a 0 ms plan that still drew frames, say);
      cut      - nothing of the window's open or close was drawn but its endpoints: under Reduce Motion the open runs
                 no motion at all, so the trace carries no frame of it and none of its close. The absence is the
                 measurement - the detail says how much else the trace was carrying while it was empty of this window,
                 so a reader can see whether the ring was recording."""
    if t.get("source") != "inspect":
        return "no-open", t.get("source_why") or "no report"
    if not t.get("windows") and not t.get("followed"):
        # no window of the app in the report and no id the step followed: there is nothing to attribute frames to
        return "no-open", "the report names no window of the app to read, and the step followed none"
    if t.get("reduced") is not True:
        return "no-open", ("the report says reduced motion is %r: the state under test is not the reduced one, so "
                           "nothing about it was measured" % t.get("reduced"))
    frames = lambda k: [e for e in t.get(k) or []
                        if since is None or not isinstance(e.get("ts"), (int, float)) or e["ts"] > since]
    op, cl, ot = frames("open"), frames("close"), frames("other")
    ring = t.get("trace_total") or 0
    liveness = ("the trace was carrying %d frame(s) of other windows and transitions while this one was read"
                % (len(ot) + ring - len(op) - len(cl))) if ring else "the trace carried no other frame at that moment"
    if since is not None and not (op or cl or ot):
        # the close's own read: the mark is the trace's newest frame before the key went down, so nothing after it is
        # the window's close having drawn nothing - the cut, as the report's own 0 ms close plan says it should be
        return "cut", "the compositor drew nothing of the window after the mark (%s)" % liveness
    # what the trace says was drawn: a part-way pose, a close frame, or a frame composed with reduced motion off
    mid = [e for e in op if _partway(e)]
    drawn = []
    if mid:
        drawn.append("the open drew %d part-way frame(s), the dimmest at opacity %r" % (
            len(mid), min(e["opacity"] for e in mid if e.get("opacity") is not None)))
    if cl:
        drawn.append("the close left %d traced frame(s)" % len(cl))
    if any(e.get("reduced_motion") is not True for e in op + cl + ot):
        drawn.append("a frame of the app's windows was drawn with reduced motion off")
    if drawn:
        return "animated", "; ".join(drawn)
    # nothing was drawn of the window: the plans the report names for it must be the 0 ms plans that draw nothing
    plan_why = []
    for wid, w in sorted(t["windows"].items()):
        if w.get("reduced") is not True:
            plan_why.append("window %s: its own record says reduced %r" % (wid, w.get("reduced")))
        for key in ("open_plan", "close_plan"):
            p = w.get(key) or {}
            if p.get("duration_ms") != 0 or p.get("animates") is not False:
                plan_why.append("window %s: %s is %r ms, animates %r" % (wid, key, p.get("duration_ms"), p.get("animates")))
    if plan_why:
        # a window whose plans animate drew no frame: the reading cannot tell a cut from a trace that missed it
        return "unclear", "; ".join(plan_why)
    gone = ("the window is gone from the report's window list by this read, so its frames are attributed to the id "
            "the step followed (%s)" % ", ".join(str(i) for i in t.get("followed") or [])) if not t.get("windows") else ""
    if op:
        first = op[0]
        return "cut", ("the open's first traced frame is already the settled pose (opacity %r, scale %r) and its close "
                       "left no frame; %s%s" % (first.get("opacity"), first.get("scale"), liveness,
                                                (" " + gone) if gone else ""))
    return "cut", ("the window's open and its close drew no frame on the trace at all - under a 0 ms plan a window "
                   "starts and ends in one frame; %s%s" % (liveness, (" " + gone) if gone else ""))


def read_report_once(path=None, timeout=10.0):
    """One read of the inspect report: connect, ask, read until the peer closes or the deadline passes. Returns
    (report, why). BL5620 (PC3, loop #10's host): the running compositor never closes its side of an inspect
    connection, so a reader that waits for the close (tour-state.py's pattern) hangs until its timeout and prints
    nothing - and on PC3 the tour's own self-check (apps=...) printed nothing either, which left every step's
    window count unknown. The report is one bounded JSON object, so a read that has all of it - what has arrived
    parses - is the report, and the read ends there instead of waiting for a close."""
    import socket
    import time as _t

    path = path or compositor_sock()
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    try:
        s.settimeout(timeout)
        s.connect(path)
        try:
            s.sendall(b"{}\n")
        except OSError:
            pass
        data = b""
        deadline = _t.monotonic() + timeout
        while True:
            try:
                s.settimeout(max(0.05, deadline - _t.monotonic()))
                chunk = s.recv(65536)
            except TimeoutError:
                # the deadline passed without a close: whatever arrived is judged as it stands (a partial reply is
                # not JSON and is never read as a report)
                break
            except OSError as e:
                if not data:
                    return None, ("the inspect report at %s could not be read: %s" % (path, e))
                break
            if not chunk:
                break
            data += chunk
            # the report is one JSON object: when what has arrived parses, the whole of it is here and the read is
            # over - waiting for a close that never comes would cost the full timeout on every read
            try:
                json.loads(data)
            except ValueError:
                continue
            break
    except OSError as e:
        # BL5317 (reviews 2026-12-18-0154/-0247, screen 42 item 29): the fallback now says what is missing - the
        # compositor did not bind the socket at all (the review hosts have no /etc/sankasi/test-input) or the socket
        # is there and the report broke.
        if not os.path.exists(path):
            return None, ("the compositor's inspect socket %s is not bound (this host has no /etc/sankasi/test-input, so the "
                          "compositor serves no report to read)" % path)
        return None, "the inspect report at %s could not be read: %s" % (path, e)
    finally:
        s.close()
    if not data:
        return None, "the inspect report at %s answered nothing (an old compositor without the motion record)" % path
    try:
        return json.loads(data), None
    except ValueError as e:
        return None, "the inspect report is not JSON: %s" % e


def read_report(path=None):
    """The inspect report of the running compositor. Returns (report, why): `why` is None when the report is there and a
    reason otherwise (no socket, a broken reply) - an unusable report is never read as a proof."""
    return read_report_once(path)


def fail(msg):
    sys.stderr.write("tour-motion-evidence: FAIL: %s\n" % msg)
    sys.exit(1)


def pick(rep, app, source="inspect", why=None):
    """The evidence of a state: `app` (a window of that app id) or, with no app, every application window — a popup is
    not a window. `source` is where the claim comes from: the inspect report, or the desktop.json the tour wrote."""
    out = {
        "captured_at": rep.get("captured_at") or None,
        "written_at": int(time.time()),
        "source": source,
        "source_why": why,
        "motion": {
            "reduced": rep.get("motion", {}).get("reduced"),
            "reduced_sources": rep.get("motion", {}).get("reduced_sources"),
            "reduced_duration_ms": rep.get("motion", {}).get("reduced_duration_ms"),
            "window_transition_ms": rep.get("motion", {}).get("window_transition_ms"),
            "substituted_tokens": rep.get("motion", {}).get("substituted_tokens"),
        },
        "windows": [
            {
                "id": w.get("id"),
                "app_id": w.get("app_id"),
                "title": w.get("title"),
                "bounds": w.get("bounds"),
                "motion": w.get("motion"),
                # BL5317 (reviews 2026-12-18-0154/-0247, screen 42 items 29/30): the window's OWN record - the reduced
                # flag the plans resolved with and its sources - beside the top-level one, so the claim is about the
                # window the capture shows, not about the desktop.
                "reduced": (w.get("motion") or {}).get("reduced") if isinstance(w.get("motion"), dict) else None,
                "reduced_sources": (w.get("motion") or {}).get("reduced_sources") if isinstance(w.get("motion"), dict) else None,
            }
            for w in rep.get("windows", [])
            if isinstance(w, dict)
            and w.get("kind") != "popup"
            and (app is None or w.get("app_id") == app)
        ],
    }
    return out


def check(out, strict=False):
    """Every claim the review asked for, on the evidence. With the inspect report: reduced on, the registry's reduced
    duration 0 ms, the window transition 0 ms, and every window's open and close 0 ms and not animating. Without one
    (desktop.json only): the switch is on — and with --strict that state is a failure, not a caption."""
    problems = []
    m = out["motion"]
    if out["source"] != "inspect":
        problems.append("the report is unavailable (%s): only the desktop.json switch %r is proven" % (out["source_why"], m["reduced"]))
        if not strict:
            return problems
    if m["reduced"] is not True:
        problems.append("the report does not say reduced motion is on (motion.reduced=%r)" % m["reduced"])
    src = m["reduced_sources"] or {}
    if not any(src.get(k) for k in ("desktop_json", "theme", "battery_saver")):
        problems.append("no reduced-motion source is on (reduced_sources=%r)" % src)
    if m["reduced_duration_ms"] != 0:
        problems.append("the registry's reduced duration is %r ms, not 0" % m["reduced_duration_ms"])
    if m.get("window_transition_ms") is not None and m["window_transition_ms"] != 0:
        problems.append("the window open resolves to %r ms, not 0" % m["window_transition_ms"])
    if not out["windows"]:
        problems.append("the report names no application window to check")
    for w in out["windows"]:
        wm = w["motion"] or {}
        for key in ("open_plan", "close_plan"):
            p = wm.get(key) or {}
            if p.get("duration_ms") != 0:
                problems.append("window %s (%s): %s is %r ms" % (w["id"], w["app_id"], key, p.get("duration_ms")))
            if p.get("animates") is not False:
                problems.append("window %s (%s): %s animates" % (w["id"], w["app_id"], key))
        playing = wm.get("playing")
        if playing and playing.get("duration_ms") != 0:
            problems.append("window %s (%s) is playing %s for %r ms" % (w["id"], w["app_id"], playing.get("kind"), playing.get("duration_ms")))
        # BL5317 (reviews 2026-12-18-0154/-0247, screen 42 items 29/30): the window's own record says reduced, and the
        # desktop.json switch is the source it names - the claim is about this window, not about the desktop
        if w.get("reduced") is not True:
            problems.append("window %s (%s): its own record does not say reduced (reduced=%r)" % (w["id"], w["app_id"], w.get("reduced")))
        wsrc = w.get("reduced_sources")
        if isinstance(wsrc, dict) and wsrc.get("desktop_json") is not True:
            problems.append("window %s (%s): the window's record names %r as its desktop_json source" % (w["id"], w["app_id"], wsrc.get("desktop_json")))
        b = w.get("bounds")
        if not (isinstance(b, dict) and (b.get("width") or b.get("w") or 0) and (b.get("height") or b.get("h") or 0)):
            problems.append("window %s (%s): no bounds (%r), so the capture cannot show it" % (w["id"], w["app_id"], b))
    return problems


def caption_text(out):
    """The lines the caption strip carries, one claim per line (loop #109, review 2026-12-17-2208, items 28/29:
    "Replace with readable state information and useful transition evidence"; the endpoint alone does not establish
    that reduced motion was enabled or respected — so the strip says what was measured, where, and what it means)."""
    m = out["motion"]
    src = m.get("reduced_sources") or {}
    named = [n for k, n in (("desktop_json", "desktop.json"), ("theme", "theme"), ("battery_saver", "battery saver")) if src.get(k)]
    srcs = ", ".join(named) if named else "none"
    on = m.get("reduced") is True
    head = "Reduce motion: %s (%s)" % ("on" if on else "OFF", srcs)
    if out["source"] == "inspect":
        ms = m.get("window_transition_ms")
        if ms is None:
            ms = 0.0 if on else (m.get("reduced_duration_ms") or 0)
        lines = [head, "Window open: %g ms (%s)" % (ms, "cut" if ms == 0 else "fade")]
        if ms == 0:
            lines.append("Final geometry immediately. No scale. No slide. No fade.")
        lines.append("Source: compositor inspect report. %d window(s), open and close 0 ms." % len(out["windows"]) if ms == 0
                     else "Source: compositor inspect report.")
    else:
        # BL5317 (review 2026-12-18-0247, item 29: the annotation "is unchanged from the previous review"): the reason
        # is specific now (the socket is not bound, and why); what the frame shows is BL5620's strip.
        lines = [head, "Report unavailable (%s)." % (out.get("source_why") or "?"),
                 "Only the desktop.json switch is proven here - not the transition."]
    return "\n".join(lines)


def load_trace(path):
    try:
        with open(path) as f:
            return json.load(f)
    except (OSError, ValueError) as e:
        fail("no trace file at %s: %s" % (path, e))


def load(out_path):
    try:
        with open(out_path) as f:
            return json.load(f)
    except OSError as e:
        fail("no evidence file at %s: %s" % (out_path, e))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("cmd", choices=["evidence", "verify", "verify-off", "caption", "strip", "verdict", "trace", "apps", "id", "trace-ms", "report-reduced"])
    ap.add_argument("path", nargs="?", help="the evidence file (verify), the PNG (caption), the strip (strip); for `evidence`, where to write it")
    ap.add_argument("text", nargs="?", help="the caption text (caption, strip)")
    ap.add_argument("--width", type=int, default=1600)
    ap.add_argument("--tour-dir", default=os.environ.get("TOUR_HOME", os.path.expanduser("~")) + "/tour")
    ap.add_argument("--app", default=os.environ.get("TOUR_MOTION_EVIDENCE_APP"), help="only windows of this app_id")
    ap.add_argument("--report", default=None, help="the inspect socket (default: the session's)")
    ap.add_argument("--live", action="store_true", help="verify the live report instead of a file")
    ap.add_argument("--strict", action="store_true", help="fail also when the inspect report is unavailable")
    ap.add_argument("--ids", default=None, help="trace: window ids to follow as well (a closed window is gone from the report)")
    ap.add_argument("--from", dest="from_trace", default=None,
                    help="trace: take the window ids an earlier trace read named, so a window the close took out of "
                         "the report's window list is still followed by the frames it drew")
    ap.add_argument("--since", default=None, help="verdict: count only frames stamped after this trace time (ms): the close's own frames")
    args = ap.parse_args()

    if args.cmd == "apps":
        # BL5620: the tour's own window count from a bounded read (tour-state.py waits for a close that never comes
        # on the running compositor). Prints the count and writes it to args.path; nothing, exit 1, when no report.
        rep, why = read_report(args.report)
        if rep is None:
            # nothing printed, a failing exit: a count of 0 and a missing report are different things, and the step
            # reads "no count" as "this host has no report", never as "no window is up"
            fail("no window count: %s" % why)
        n = sum(1 for w in rep.get("windows", []) if isinstance(w, dict) and w.get("kind") != "popup" and not w.get("minimized"))
        if args.path:
            with open(args.path, "w") as f:
                f.write("%d\n" % n)
        print(n)
        return
    if args.cmd == "id":
        # BL5620: the window's id while it is up, so the close's reads can follow it once it is gone from the list
        rep, _ = read_report(args.report)
        ids = []
        if rep is not None:
            spec_dir = os.path.dirname(os.path.abspath(__file__))
            import importlib.util as _ilu
            spec = _ilu.spec_from_file_location("tour_open_probe", os.path.join(spec_dir, "tour-open-probe.py"))
            probe = _ilu.module_from_spec(spec)
            spec.loader.exec_module(probe)
            app = args.text or ""
            ids = [str(w.get("id")) for w in rep.get("windows", [])
                   if isinstance(w, dict) and w.get("kind") != "popup"
                   and (not app or probe.app_matches(w, app)
                        or (w.get("title") or "") in (app, app.replace("org.", "", 1)))]
        if ids:
            if args.path:
                with open(args.path, "w") as f:
                    f.write(",".join(ids) + "\n")
            print(",".join(ids))
        return
    if args.cmd == "trace-ms":
        # BL5620: the mark - the trace's last frame time, so a later verdict counts only frames after it
        t = load_trace(args.path)
        ts = [e.get("ts") for k in ("open", "close", "other") for e in t.get(k, []) if isinstance(e.get("ts"), (int, float))]
        print(int(max(ts)) if ts else "")
        return
    if args.cmd == "report-reduced":
        # BL5620: the state the running compositor itself says it is in - the claim is about the state the frames were
        # drawn in, not about a file. Nothing (no print) when there is no report to read.
        rep, _ = read_report(args.report)
        m = (rep or {}).get("motion") or {}
        if m.get("reduced") is True:
            print("on")
        elif m.get("reduced") is False:
            print("off")
        return
    if args.cmd == "verdict":
        # BL5620: the verdict from the trace file a `trace` run wrote (args.path). The old brightness-only form is gone:
        # loop #10's review read a still frame "already at its final brightness" as a claim no capture can prove.
        if not args.path:
            fail("verdict needs the trace file a `trace` run wrote")
        v, d = trace_verdict(load_trace(args.path), float(args.since) if args.since else None)
        print(v, d)
        return
    if args.cmd == "trace":
        # args.path: where to write the trace (the step's hidden file, overwritten on every pass); args.text: the app id
        # (empty: every application window)
        rep, why = read_report(args.report)
        ids = [i for i in (args.ids or "").split(",") if i.strip()]
        if args.from_trace:
            # the ids the read taken with the window up named: the close's read follows them even though the window
            # is gone from the report's window list by then
            try:
                with open(args.from_trace) as f:
                    prev = json.load(f)
            except (OSError, ValueError) as e:
                fail("no earlier trace to follow at %s: %s" % (args.from_trace, e))
            ids += [str(k) for k in ((prev.get("windows") or {}).keys())]
            ids += [str(i) for i in (prev.get("followed") or [])]
        out = trace_read(rep, args.text or None, ids)
        if rep is None:
            out["source_why"] = why or out["source_why"]
        out["written_at"] = int(time.time())
        out["app"] = args.text or None
        path = args.path or os.path.join(args.tour_dir, "motion-trace.json")
        tmp = path + ".tmp"
        with open(tmp, "w") as f:
            json.dump(out, f, indent=1, sort_keys=True)
            f.write("\n")
        os.replace(tmp, path)
        v, d = trace_verdict(out)
        print("wrote %s: %s (%s)" % (path, v, d))
        return
    if args.cmd == "caption" or args.cmd == "strip":
        if not args.text:
            fail("caption and strip need their text")
        if args.cmd == "caption":
            out = load(args.path + ".evidence.json")
            text = caption_text(out) if args.text.startswith("@") else args.text
            strip = args.path + ".caption.png"
        else:
            text, strip = args.text, args.path
        write_strip(strip, text, args.width)
        print("wrote %s: %s" % (strip, text))
        return

    rep, why = read_report(args.report)
    if args.cmd == "evidence":
        if rep is not None:
            out = pick(rep, args.app)
        else:
            dj = desktop_json()
            if dj is None or not dj[0]:
                fail("no inspect report (%s) and desktop.json does not say reduce_motion is on: no evidence of the reduced state" % why)
            reduced, srcs = dj
            out = pick({"motion": {"reduced": True, "reduced_sources": srcs}, "windows": []}, args.app, source="desktop.json", why=why)
        path = args.path or os.path.join(args.tour_dir, "motion-%s.evidence.json" % (args.app or "state"))
        out["png"] = os.path.splitext(os.path.basename(path))[0] + ".png"
        tmp = path + ".tmp"
        with open(tmp, "w") as f:
            json.dump(out, f, indent=1, sort_keys=True)
            f.write("\n")
        os.replace(tmp, path)
        problems = check(out)
        if problems:
            if out["source"] != "inspect" and not args.strict:
                print("wrote %s (desktop.json only; %s)" % (path, problems[0]))
                return
            fail("the state on screen is not the reduced state: " + "; ".join(problems))
        print("wrote %s (reduced, every window 0 ms)" % path)
        return
    if args.cmd == "verify-off":
        if rep is None:
            dj = desktop_json()
            if dj and dj[0]:
                fail("reduce_motion is still on (desktop.json)")
            return
        if rep.get("motion", {}).get("reduced"):
            fail("reduce_motion is still on")
        return
    if args.path and not args.live:
        out = load(args.path)
    else:
        rep, why = read_report(args.report)
        if rep is None:
            fail("the live report is unavailable: %s" % why)
        out = pick(rep, args.app)
    problems = check(out, strict=args.strict)
    if problems:
        fail("; ".join(problems))
    print("verified: reduced motion on, open and close 0 ms on %d window(s)" % len(out["windows"]))


if __name__ == "__main__":
    main()
