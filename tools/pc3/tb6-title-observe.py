#!/usr/bin/env python3
"""Read-only TB6 observation of real focus and the native bar's declared label."""
import argparse
import datetime
import json
import math
from pathlib import Path
import socket
import sys
import time


def inspect(path, timeout):
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as connection:
        connection.settimeout(timeout)
        connection.connect(str(path))
        chunks = []
        size = 0
        deadline = time.monotonic() + timeout
        while True:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise TimeoutError("inspect report did not finish before its deadline")
            connection.settimeout(remaining)
            chunk = connection.recv(65536)
            if not chunk:
                break
            size += len(chunk)
            if size > 16 * 1024 * 1024:
                raise ValueError("inspect report exceeds 16 MiB")
            chunks.append(chunk)
    report = json.loads(b"".join(chunks))
    if not isinstance(report, dict):
        raise ValueError("inspect report must be a JSON object")
    return report


def nodes(tree):
    if not isinstance(tree, dict):
        return
    yield tree
    for child in tree.get("children", []):
        yield from nodes(child)


def observed_title(report, app):
    focused = [w for w in report.get("windows", []) if w.get("focused") is True and not w.get("minimized", False)]
    if len(focused) != 1 or focused[0].get("id") != report.get("focused_window"):
        raise ValueError("inspect report has no single consistent focused window")
    window = focused[0]
    name = window.get("app_id", "").lower().rsplit(".", 1)[-1]
    for prefix in ("sankasi-", "sankasi-"):
        name = name.removeprefix(prefix)
    if name != app.lower():
        raise ValueError(f"focused app is {window.get('app_id')!r}, awaiting {app}")
    expected = f"{app} — Sankasi OS"
    labels = []
    for band in report.get("bands", []):
        if band.get("kind") != "TopBar" or band.get("namespace") != "sankasi-top-bar":
            continue
        bounds = band.get("bounds", {})
        for node in nodes(band.get("a11y", {}).get("tree")):
            if node.get("role_name", node.get("role")) != "label":
                continue
            rect = node.get("bounds", node)
            try:
                x, y, w, h = [float(rect[k]) for k in ("x", "y", "w", "h")]
                visible = all(math.isfinite(v) for v in (x, y, w, h)) and x >= 0 and y >= 0 and w > 0 and h > 0 and x + w <= bounds["w"] + 1 and y + h <= bounds["h"] + 1
            except (KeyError, TypeError, ValueError):
                continue
            if visible:
                labels.append(node.get("name"))
    if expected not in labels:
        raise ValueError(f"bar title is {labels!r}, expected {expected!r}; native bar must publish its inspection tree")
    return {"app": app, "app_id": window["app_id"], "window_id": window["id"],
            "title": labels[labels.index(expected)], "observed_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
            "inspect_report": report}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--socket", type=Path, required=True)
    parser.add_argument("--app", choices=("Terminal", "Files"), required=True)
    parser.add_argument("--timeout", type=float, default=10)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    if not math.isfinite(args.timeout) or args.timeout <= 0:
        parser.error("--timeout must be positive and finite")
    deadline = time.monotonic() + args.timeout
    last_error = "no report received"
    while time.monotonic() < deadline:
        try:
            report = inspect(args.socket, min(2, max(.01, deadline - time.monotonic())))
            result = observed_title(report, args.app)
            args.output.parent.mkdir(parents=True, exist_ok=True)
            temporary = args.output.with_suffix(args.output.suffix + ".tmp")
            temporary.write_text(json.dumps(result, ensure_ascii=False, indent=2) + "\n")
            temporary.replace(args.output)
            return 0
        except (OSError, ValueError, TypeError, KeyError, AttributeError, RecursionError) as error:
            last_error = str(error)
        time.sleep(min(.1, max(0, deadline - time.monotonic())))
    print(f"{args.app}: {last_error}", file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main())
