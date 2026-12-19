#!/usr/bin/env python3
"""BL5315 (defect/40-motion-window-open-settled, reviews 2026-12-17-1859 / -2046 / -2139, screen 40 3/5: "Byte-identical to
the settled capture. Opening timing, easing and intermediate rendering cannot be judged."). The tour's open step launched
Files, grabbed blind and called the frame "mid-open"; on every host of the last three loops the frame was the settled
window. A still frame cannot say when it was taken, and nothing in the step proved it was taken inside the open at all.

This reads the compositor's inspect report while the window is opening and writes the pose the compositor itself reports
beside the capture: the window's open plan (event, duration in ms), the open it is playing now (elapsed, progress,
opacity, scale, when it began on the trace's CLOCK_MONOTONIC clock, the report's own clock), and every frame of the open
the compositor has drawn so far (the animation trace). It checks the report: the open must be the window open the plan
names, it must be playing, and the pose the report gives must be part way - not the first frame of a cut and not the
endpoint. The step fails the capture when it does not.

  probe <out.json> [app]        read the live report for `app` (default org.sankasi.files), write the evidence, check it
  evidence <out.json>           re-check a written evidence file
  caption <out.json>             write <out.json minus .json>.caption.png, one line a still-image review can read
  strip <png> <text>             write a caption strip alone (tour-motion-evidence.py's drawing)
  windows [app]                  what the report says about the windows up now (BL5621: the cause of a failed launch)
"""
import argparse
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

try:
    from runtime_dir import compositor_sock
except ImportError as e:  # a broken deployment must be loud, not a silent skip (BL4627)
    sys.stderr.write("tour-open-probe: broken deployment: %s\n" % e)
    sys.exit(2)

# The sibling that draws the caption strip and reads the report, loaded by path: -I keeps this directory off the
# module search path, and a module of the same name from elsewhere (an installed tour, another checkout) must never
# be picked up instead of the one shipped beside this tool.
import importlib.util as _ilu

_spec = _ilu.spec_from_file_location(
    "tour_motion_evidence", os.path.join(os.path.dirname(os.path.abspath(__file__)), "tour-motion-evidence.py"))
ev = _ilu.module_from_spec(_spec)
_spec.loader.exec_module(ev)


# the app id of a Files window as the desktop reports it: the xdg app id the app sets (apps/files/src/main.rs,
# "sankasi-files"); matched separator-insensitively so the desktop id (org.sankasi.files) matches too
DEFAULT_APP = "sankasi-files"


def read_report(path=None):
    return ev.read_report(path)


def windows_of(rep, app):
    return [w for w in (rep or {}).get("windows", []) if isinstance(w, dict) and w.get("kind") != "popup" and app_matches(w, app)]


def open_samples(rep, window_id):
    """The frames the compositor drew of a window's open so far, on the trace's clock."""
    trace = (rep or {}).get("motion", {}).get("trace") or []
    return [e for e in trace if e.get("window_id") == window_id and e.get("kind") == "open" and not e.get("reversed_motion")]


def squash(app):
    return app.lower().replace(".", "").replace("-", "").replace("_", "")


ORG = "org."


def app_matches(w, app):
    """A window of the app: the report's app id, or the same app written as its desktop id (org.sankasi-files and
    sankasi-files name one app; the launcher's name and the xdg app id may use either)."""
    id = w.get("app_id") or ""
    if not id:
        return False
    if id == app:
        return True
    # the desktop id of the app the step names (or that the report names), with its separators ignored:
    # "org.sankasi.files" and "sankasi-files" are one app
    a, b = id.lower(), app.lower()
    return squash(a) == squash(b) or squash(a) == squash(b.removeprefix(ORG)) or squash(b) == squash(a.removeprefix(ORG))


def pick(rep, app):
    ws = windows_of(rep, app)
    out = {
        "written_at": int(ev.time.time()),
        "source": "inspect" if rep is not None else None,
        "source_why": None if rep is not None else "the report could not be read",
        "app": app,
        "windows": [],
    }
    for w in ws:
        m = w.get("motion") or {}
        out["windows"].append({
            "id": w.get("id"),
            "app_id": w.get("app_id"),
            "title": w.get("title"),
            "bounds": w.get("bounds"),
            "playing": m.get("playing"),
            "opening": m.get("opening"),
            "open_plan": m.get("open_plan"),
            "now_ms": m.get("now_ms"),
            "samples": open_samples(rep, w.get("id"))[-40:],
            "trace_now_ms": (rep.get("motion") or {}).get("now_ms") if isinstance(rep, dict) else None,
        })
    return out


def problems(out):
    """What the review asked of the step: the report says the window is opening, part way through the window open, with a
    pose that is neither a cut's first frame nor the endpoint."""
    bad = []
    if out.get("source") != "inspect":
        return ["the inspect report could not be read (%s): the step cannot prove a window was opening" % out.get("source_why")]
    if not out["windows"]:
        return ["no window of %s is in the report" % out["app"]]
    for w in out["windows"]:
        plan, playing, o = w.get("open_plan") or {}, w.get("playing"), w.get("opening")
        if plan.get("event") != "window.open" or not (plan.get("duration_ms") or 0) > 0:
            bad.append("window %s: the open plan is not the window open (%r, %r ms)" % (w["id"], plan.get("event"), plan.get("duration_ms")))
            continue
        dur = plan["duration_ms"]
        if playing is None:
            bad.append("window %s: nothing is playing: the open had ended before the report was read" % w["id"])
            continue
        if playing.get("event") != "window.open":
            bad.append("window %s: the window is playing %r, not the window open" % (w["id"], playing.get("event")))
            continue
        if not o:
            bad.append("window %s: the report names no pose for the open (an older compositor: rebuild and rerun the tour)" % w["id"])
            continue
        el, op, sc = o.get("elapsed_ms"), o.get("opacity"), o.get("scale")
        if el is None or not 0 <= el < dur:
            bad.append("window %s: the open is %r ms into a %r ms open: not part way" % (w["id"], el, dur))
            continue
        if op is None or not 0.02 < op < 0.999:
            bad.append("window %s: the pose at %r ms is opacity %r: the capture would show %s" % (w["id"], el, op, "a cut, not a fade" if op < 0.02 else "the settled window"))
        if sc is None or not 0.9 < sc < 0.9999:
            bad.append("window %s: the pose at %r ms is scale %r: not part way from 0.96 to 1" % (w["id"], el, sc))
        if o.get("done"):
            bad.append("window %s: the open is done at %r ms" % (w["id"], el))
    return bad


def elapsed_consistency(out):
    """The report's clock and the trace's clock are one CLOCK_MONOTONIC clock (BL5315: the pose is `started_at_ms` old)."""
    notes = []
    for w in out["windows"]:
        o, start, now = w.get("opening") or {}, w.get("now_ms"), w.get("trace_now_ms")
        if o and start and now and isinstance(o.get("started_at_ms"), int):
            gap = abs((now - start) - o["started_at_ms"])
            if gap > 2000:
                notes.append("window %s: the report's clock is %r ms off the trace's clock" % (w["id"], gap))
    return notes


def line(out):
    """The one line the caption strip carries."""
    if not out.get("windows") and out.get("source") != "inspect":
        return "Open probe: no report (%s)" % (out.get("source_why") or "?")
    parts = []
    for w in out["windows"]:
        o = w.get("opening") or {}
        plan = w.get("open_plan") or {}
        dur = plan.get("duration_ms")
        parts.append("%s open %g ms: %r ms in, opacity %r, scale %r" % (
            w.get("title") or w.get("id"), dur if dur is not None else -1, o.get("elapsed_ms"), o.get("opacity"), o.get("scale")))
    return "Window open probe (%s): %s" % (out["app"], "; ".join(parts) if parts else "no window in the report")


def windows_report(rep, app, why):
    """BL5621 (defect/40-motion-window-open-caption, review 2026-12-18-0247, screen 40 item 26 1/5: the strip
    "establishes a failed launch attempt in the test record, without establishing its cause"). What the compositor's
    report says about windows right now, as lines the tour's step can read:

        no-report <why>            the report could not be read (no inspect socket on the review hosts)
        windows 0 files 0          the report lists no application window at all
        windows 1 files 1          ... then one line per window: id= app_id= title= bounds=x,y,w,h

    `files` counts the windows of `app` (None when no app was named), so the step can tell a launch that never
    mapped a window from one that mapped it somewhere the frame cannot see."""
    if rep is None:
        return ["no-report %s" % (why or "the report could not be read")]
    ws = [w for w in (rep.get("windows") or []) if isinstance(w, dict) and w.get("kind") != "popup"]
    files = sum(1 for w in ws if app and app_matches(w, app))
    out = ["windows %d files %d" % (len(ws), files)]
    for w in ws:
        b = w.get("bounds") or {}
        out.append("id=%s app_id=%s title=%s bounds=%s,%s,%s,%s" % (
            w.get("id"), w.get("app_id") or "-", (w.get("title") or "-").replace(" ", "_"),
            b.get("x", "?"), b.get("y", "?"), b.get("w", b.get("width", "?")), b.get("h", b.get("height", "?"))))
    return out


def write(out, path):
    out["png"] = os.path.splitext(os.path.basename(path))[0] + ".png"
    tmp = path + ".tmp"
    with open(tmp, "w") as f:
        json.dump(out, f, indent=1, sort_keys=True)
        f.write("\n")
    os.replace(tmp, path)


def load(path):
    try:
        with open(path) as f:
            return json.load(f)
    except (OSError, ValueError) as e:
        ev.fail("no evidence file at %s: %s" % (path, e))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("cmd", choices=["probe", "evidence", "caption", "strip", "windows"])
    ap.add_argument("path", nargs="?", help="probe/evidence: where to write the evidence; caption: the evidence file; strip: the PNG")
    ap.add_argument("--app", default=None, help="windows: the app whose windows are reported (default $TOUR_OPEN_PROBE_APP or sankasi-files)")
    ap.add_argument("rest", nargs="*", help="probe: the app id; caption: the caption text ('@' for the evidence's own line); strip: the text")
    ap.add_argument("--width", type=int, default=1600)
    ap.add_argument("--report", default=None)
    args = ap.parse_args()
    if args.cmd != "windows" and not args.path:
        ap.error("%s needs its path" % args.cmd)

    if args.cmd == "strip":
        if not args.rest:
            ev.fail("strip needs its text")
        ev.write_strip(args.path, args.rest[0], args.width)
        print("wrote %s" % args.path)
        return
    if args.cmd == "windows":
        app = args.app or os.environ.get("TOUR_OPEN_PROBE_APP") or DEFAULT_APP
        rep, why = read_report(args.report)
        for l in windows_report(rep, app, why):
            print(l)
        # a report that could not be read is not a pass: the caller reads the line, but the exit status says so too
        sys.exit(0 if rep is not None else 2)
    if args.cmd == "caption":
        out = load(args.path)
        text = line(out) if not args.rest or args.rest[0] == "@" else args.rest[0]
        strip = os.path.splitext(args.path)[0] + ".caption.png"
        ev.write_strip(strip, text, args.width)
        print("wrote %s: %s" % (strip, text))
        return

    app = (args.rest[0] if args.rest else None) or os.environ.get("TOUR_OPEN_PROBE_APP") or DEFAULT_APP
    if args.cmd == "probe":
        rep, why = read_report(args.report)
        out = pick(rep, app)
        if rep is None:
            out["source_why"] = why
    else:
        out = load(args.path)
    bad = problems(out)
    for n in elapsed_consistency(out):
        sys.stderr.write("tour-open-probe: NOTE: %s\n" % n)
    # a step that only reads the pose (the tour's poll) asks for /dev/null: nothing is written there
    if args.cmd == "probe" and args.path != os.devnull:
        write(out, args.path)
    if bad:
        ev.fail("; ".join(bad))
    print("wrote %s: %s" % (args.path, line(out)))


if __name__ == "__main__":
    main()