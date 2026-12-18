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
  verify <file> [app]   fail (exit 1) when the file — or, with no file, the live report — does not prove the reduced state
  verify-off        fail when reduce_motion is on (used by the step's own restore check)
  caption <png> <text>   write <png>.caption.png, a dark strip under the image carrying the text
  strip <png> <text>     write a strip alone (the same drawing, no image above it)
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


def read_report(path=None):
    """The inspect report of the running compositor. Returns (report, why): `why` is None when the report is there and a
    reason otherwise (no socket, a broken reply) — an unusable report is never read as a proof."""
    import socket

    path = path or compositor_sock()
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    try:
        s.connect(path)
        # the compositor serves the report when the peer asks for it: send a request (tour-motion.py's pattern)
        try:
            s.sendall(b"{}\n")
        except OSError:
            pass
        s.settimeout(10)
        data = b""
        while True:
            chunk = s.recv(65536)
            if not chunk:
                break
            data += chunk
    except OSError as e:
        return None, "the inspect report at %s could not be read: %s" % (path, e)
    finally:
        s.close()
    if not data:
        return None, "the inspect report at %s answered nothing (an old compositor without the motion record)" % path
    try:
        return json.loads(data), None
    except ValueError as e:
        return None, "the inspect report is not JSON: %s" % e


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
        lines = [head, "Report unavailable (%s)." % (out.get("source_why") or "?"),
                 "Only the desktop.json switch is proven - not the transition."]
    return "\n".join(lines)


def load(out_path):
    try:
        with open(out_path) as f:
            return json.load(f)
    except OSError as e:
        fail("no evidence file at %s: %s" % (out_path, e))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("cmd", choices=["evidence", "verify", "verify-off", "caption", "strip"])
    ap.add_argument("path", nargs="?", help="the evidence file (verify), the PNG (caption), the strip (strip); for `evidence`, where to write it")
    ap.add_argument("text", nargs="?", help="the caption text (caption, strip)")
    ap.add_argument("--width", type=int, default=1600)
    ap.add_argument("--tour-dir", default=os.environ.get("TOUR_HOME", os.path.expanduser("~")) + "/tour")
    ap.add_argument("--app", default=os.environ.get("TOUR_MOTION_EVIDENCE_APP"), help="only windows of this app_id")
    ap.add_argument("--report", default=None, help="the inspect socket (default: the session's)")
    ap.add_argument("--live", action="store_true", help="verify the live report instead of a file")
    ap.add_argument("--strict", action="store_true", help="fail also when the inspect report is unavailable")
    args = ap.parse_args()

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
