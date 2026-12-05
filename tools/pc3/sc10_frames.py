#!/usr/bin/env python3
"""SC10: judge a compositor field capture (compositor-timeline.json, OR19) of a scripted window open/close.

usage: sc10_frames.py <capture.json> [budget_ms] [max_dropped_pct]

The capture marks each loop pass `animating` (a window motion was running) and `gpu` (the GPU path composed). Only the
animating passes are judged: an app starting up commits at its own pace and is not an animation. A vblank is *dropped* when
two consecutive animating presented frames are more than 1.5 refresh intervals apart (counted in missed intervals); a frame
is *slow* when its pass took more than the budget (default one refresh interval). Without the marks (an older compositor)
every presented frame is judged, and only a gap inside a steady stream counts.

Prints one line `animating_frames=.. p95_ms=.. worst_ms=.. slow=.. dropped=.. dropped_pct=.. gpu_share=.. phases_ms(avg of
animating)=clients/input/shell/present output=WxH hz=..` and exits 0 when the dropped share is within the allowance, 1 when
not, 2 when the capture holds too few frames to judge.
"""
import json
import sys


def analyse(doc, budget_ms=None):
    scene = doc.get("scene", {}).get("end", {}) or {}
    hz = scene.get("refresh_hz") or 60
    interval = 1000.0 / hz
    budget = budget_ms or interval
    frames = doc.get("frames", [])
    marked = any("animating" in f for f in frames)
    shown = [f for f in frames if f.get("result") == "presented"]
    if marked:
        shown = [f for f in shown if f.get("animating")]
    if not shown:
        return None
    totals = sorted(f.get("total_ms", 0.0) for f in shown)
    p95 = totals[min(len(totals) - 1, int(len(totals) * 0.95))]
    slow = sum(1 for t in totals if t > budget)
    dropped = 0
    for a, b in zip(shown, shown[1:]):
        gap = b["tick_ms"] - a["tick_ms"]
        if marked:
            if 1.5 * interval < gap < 250.0:
                dropped += max(1, round(gap / interval) - 1)
        else:
            # unmarked: a hiccup in a steady stream (the frames either side are on the refresh cadence)
            i = shown.index(a)
            before = a["tick_ms"] - shown[i - 1]["tick_ms"] if i > 0 else interval
            after = shown[i + 2]["tick_ms"] - b["tick_ms"] if i + 2 < len(shown) else interval
            if 1.5 * interval < gap < 4 * interval and before <= 1.5 * interval and after <= 1.5 * interval:
                dropped += max(1, round(gap / interval) - 1)
    n = len(shown)
    avg = lambda k: round(sum(f.get("phases_ms", {}).get(k, 0.0) for f in shown) / n, 2)
    return {
        "animating_frames" if marked else "frames": n,
        "p95_ms": round(p95, 2),
        "worst_ms": round(totals[-1], 2),
        "slow": slow,
        "dropped": dropped,
        "dropped_pct": round(100.0 * dropped / (n + dropped), 1),
        "gpu_share": round(sum(1 for f in shown if f.get("gpu")) / n, 2) if marked else "unknown",
        "phases_clients_input_shell_present_ms": "/".join(str(avg(k)) for k in ("clients", "input", "shell", "present")),
        "output": "%sx%s" % tuple(scene.get("output", ["?", "?"])),
        "hz": hz,
    }


def main(argv):
    doc = json.load(open(argv[1]))
    budget = float(argv[2]) if len(argv) > 2 and argv[2] else None
    allowed = float(argv[3]) if len(argv) > 3 else 5.0
    r = analyse(doc, budget)
    n = (r.get("animating_frames") or r.get("frames")) if r else 0
    if r is None or n < 10:
        print("animating_frames=%s too few presented frames to judge" % n)
        return 2
    print(" ".join("%s=%s" % kv for kv in r.items()))
    return 0 if r["dropped_pct"] <= allowed else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
