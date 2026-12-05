#!/usr/bin/env python3
"""BL927: judge a compositor field capture (compositor-timeline.json, OR19) of a pointer interaction that is not a window motion: a
window resize drag or control presses. Every presented pass is judged (the interaction is the load), idle gaps over 250 ms (the wait
between the scripted steps) are not counted.

usage: mo_frames.py <capture.json> [max_dropped_pct] [idle_ms]
(a gap longer than idle_ms is the wait between scripted steps, not a dropped frame: 250 for a continuous drag, 100 for separate presses)
Prints one line: presented=.. p95_ms=.. worst_ms=.. slow=.. dropped=.. dropped_pct=.. then the three slowest passes with their detail
(the budget phases and the longest named stretches of the loop, BL928) when the capture has them. Exit 0 within the allowance, 1 over it,
2 when the capture holds too few frames."""
import json
import sys


def analyse(doc, idle_ms=250.0):
    scene = (doc.get("scene", {}) or {}).get("end", {}) or {}
    hz = scene.get("refresh_hz") or 60
    interval = 1000.0 / hz
    shown = [f for f in doc.get("frames", []) if f.get("result") == "presented"]
    if len(shown) < 8:
        return None
    totals = sorted(f.get("total_ms", 0.0) for f in shown)
    p95 = totals[min(len(totals) - 1, int(len(totals) * 0.95))]
    slow = sum(1 for t in totals if t > interval)
    dropped = 0
    gaps = 0
    for a, b in zip(shown, shown[1:]):
        gap = b["tick_ms"] - a["tick_ms"]
        if gap < idle_ms:
            gaps += 1
            if gap > 1.5 * interval:
                dropped += max(1, round(gap / interval) - 1)
    worst = sorted(shown, key=lambda f: -f.get("total_ms", 0.0))[:3]
    return {
        "presented": len(shown), "p95_ms": round(p95, 2), "worst_ms": round(totals[-1], 2), "slow": slow, "dropped": dropped,
        "dropped_pct": round(100.0 * dropped / max(1, gaps), 1), "hz": hz, "worst_frames": worst,
    }


def main():
    doc = json.load(open(sys.argv[1]))
    allowed = float(sys.argv[2]) if len(sys.argv) > 2 else 5.0
    idle = float(sys.argv[3]) if len(sys.argv) > 3 else 250.0
    r = analyse(doc, idle)
    if r is None:
        print("too few presented frames in the capture")
        return 2
    print("presented=%d p95_ms=%s worst_ms=%s slow=%d dropped=%d dropped_pct=%s hz=%s" % (r["presented"], r["p95_ms"], r["worst_ms"], r["slow"], r["dropped"], r["dropped_pct"], r["hz"]))
    for f in r["worst_frames"]:
        laps = ", ".join("%s %.1f" % (l["stretch"], l["ms"]) for l in f.get("laps_ms", [])) or "no laps (compositor without BL928)"
        print("  slow pass %.1f ms: phases %s detail %s laps: %s" % (f.get("total_ms", 0), f.get("phases_ms"), f.get("detail_ms"), laps))
    return 0 if r["dropped_pct"] <= allowed else 1


if __name__ == "__main__":
    sys.exit(main())
