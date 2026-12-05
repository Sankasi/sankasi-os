#!/usr/bin/env python3
"""BL506: assess bounded session-log evidence; never connect to a desktop."""
import argparse
import json
from pathlib import Path
import re

LIMIT = 5_000_000
ANSI = re.compile(r"\x1b\[[0-9;]*m")
MATCH = "CG2: the first GPU frame matches"
START = "SANKASI_BOOT: compositor ready"


def assess(path, after_offset=0):
    with Path(path).open("rb") as stream:
        size = stream.seek(0, 2)
        if after_offset > size:
            raise ValueError("session log rotated or truncated during observation")
        start = max(0, size - LIMIT)
        stream.seek(start)
        data = stream.read(LIMIT)
    lines = []
    offset = start
    for raw in data.splitlines(keepends=True):
        if offset != start or start == 0:
            lines.append((offset, ANSI.sub("", raw.decode("utf-8", errors="replace")).strip()))
        offset += len(raw)
    boot = max((i for i, (_, line) in enumerate(lines) if START in line), default=-1)
    lines = lines[boot + 1:]
    markers = [i for i, (_, line) in enumerate(lines) if MATCH in line]
    diagnostics = [line for _, line in lines if "CG2:" in line or "fps_log" in line][-12:]
    result = {"passed": False, "session_log": str(path), "after_offset": after_offset,
              "diagnostics": diagnostics, "cg2": None, "fps": None}
    if not markers:
        result["reason"] = "no first-GPU-frame match in the current bounded session log"
        return result
    marker = markers[-1]
    result["cg2"] = lines[marker][1]
    reason = "no GPU composition sample after observed pointer motion"
    candidate = None
    for offset, line in lines[marker + 1:]:
        if "CG2:" in line and ("GPU composition failed" in line or "CPU draws from now on" in line):
            candidate = None
            reason = line
            break
        if offset < after_offset or "fps_log" not in line:
            continue
        fields = {}
        for name, pattern in [("gpu", r"\bgpu frames=(\d+)(?=\s|$)"),
                              ("cpu", r"\bdesktop_on_cpu=(\d+)(?=\s|$)"),
                              ("motion", r"\bmotion=(\d+)(?=\s|$)")]:
            match = re.search(pattern, line)
            if match:
                fields[name] = int(match.group(1))
        if len(fields) != 3:
            candidate = None
            reason = "malformed GPU/CPU/motion counters: " + line
        elif fields["cpu"] > 0:
            candidate = None
            reason = "desktop_on_cpu is nonzero: " + line
        elif fields["motion"] > 0:
            if fields["gpu"] > 0:
                candidate = line
            else:
                candidate = None
                reason = "pointer motion produced zero GPU frames: " + line
    result.update(passed=candidate is not None, fps=candidate,
                  reason="GPU frames > 0, desktop_on_cpu=0 after observed motion" if candidate else reason)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("session_log")
    parser.add_argument("--after-offset", type=int, default=0)
    parser.add_argument("--evidence", required=True)
    args = parser.parse_args()
    try:
        result = assess(args.session_log, args.after_offset)
    except (OSError, ValueError) as error:
        result = {"passed": False, "reason": str(error), "session_log": args.session_log}
    try:
        Path(args.evidence).write_text(json.dumps(result, indent=2) + "\n")
    except OSError as error:
        print(f"FAIL BL506 cannot write evidence: {error}")
        return 1
    if result["passed"]:
        print(f"PASS BL506 {args.evidence}")
        return 0
    details = " | ".join(result.get("diagnostics", []))
    print(f"FAIL BL506 {result['reason']} evidence={args.evidence}" + (f" CG2/counters: {details}" if details else ""))
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
