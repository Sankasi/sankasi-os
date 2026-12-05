#!/usr/bin/env python3
"""BL2039: stale capture detection for the review tour.

Every capture NN-name.png has a sidecar NN-name.build.json written by screen-tour.sh at the moment of the grab:
    {"capture": "NN-name.png", "build": "<package version of the session that was running>", "captured_at": <epoch seconds>}
The build identifier is the sankasi-core package version, `1:0.1.0+<UTC commit time YYYYmmddHHMM>.g<sha>`.

Usage: tour-builds.py DIR --build BUILD
Exit 1, naming each stale capture, when a capture
  - has no record (it did not come from this harness),
  - records a build other than the one under review, or
  - was taken before the build existed (its time is older than the commit time in BUILD's version).
Exit 0 when every capture is from the build under review.
"""
import argparse
import calendar
import json
import re
import sys
from pathlib import Path


def build_time(build):
    """Epoch seconds of the build's commit time (the +YYYYmmddHHMM part of its version), or None when it has none."""
    m = re.search(r"\+(\d{12})(?:\.|$)", build or "")
    if not m:
        return None
    t = m.group(1)
    return calendar.timegm((int(t[0:4]), int(t[4:6]), int(t[6:8]), int(t[8:10]), int(t[10:12]), 0))


def stale(directory, expected):
    found = []
    built = build_time(expected)
    for png in sorted(Path(directory).glob("*.png")):
        record = png.with_suffix(".build.json")
        if not record.exists():
            found.append((png.name, "no build record"))
            continue
        try:
            data = json.loads(record.read_text())
        except ValueError:
            found.append((png.name, "unreadable build record"))
            continue
        if data.get("build") != expected:
            found.append((png.name, "from build %s, not %s" % (data.get("build"), expected)))
        elif built is not None and float(data.get("captured_at", 0)) < built:
            found.append((png.name, "taken before the build existed (%s)" % expected))
    return found


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("directory")
    ap.add_argument("--build", required=True)
    args = ap.parse_args()
    bad = stale(args.directory, args.build)
    for name, why in bad:
        print("stale capture: %s: %s" % (name, why))
    sys.exit(1 if bad else 0)
