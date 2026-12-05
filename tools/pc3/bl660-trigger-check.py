#!/usr/bin/env python3
"""Observe launcher visibility and before/open/closed trigger pixels; never sends to inspect."""
import argparse
import json
import math
from pathlib import Path
import shutil
import socket
import subprocess
import time


def inspect(path, deadline=None):
    deadline = min(deadline or float("inf"), time.monotonic() + 2)
    data = bytearray()
    with socket.socket(socket.AF_UNIX) as sock:
        sock.settimeout(2)
        sock.connect(str(path))
        while True:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise TimeoutError("inspect report deadline")
            sock.settimeout(remaining)
            part = sock.recv(65536)
            if not part:
                break
            data.extend(part)
            if len(data) > 16 * 1024 * 1024:
                raise ValueError("inspect report too large")
    report = json.loads(data)
    if not isinstance(report.get("bands"), list):
        raise ValueError("inspect report has no bands")
    return report


def wait_popup(path, opened):
    deadline = time.monotonic() + 10
    while True:
        report = inspect(path, deadline)
        if time.monotonic() >= deadline:
            raise TimeoutError("launcher observation deadline")
        actual = any(b.get("namespace") == "sankasi-launcher" for b in report["bands"])
        if actual == opened:
            return report
        if time.monotonic() >= deadline:
            raise TimeoutError(f"launcher visibility did not become {opened}")
        time.sleep(.1)


def measure(before, opened, closed, center, report):
    from PIL import Image
    output = next(o for o in report["outputs"] if o.get("primary") and o.get("active"))
    scale = float(output["scale"])
    if not math.isfinite(scale) or scale <= 0:
        raise ValueError("invalid output scale")
    bar = next(b["bounds"] for b in report["bands"] if b.get("kind") == "TopBar"
               and b["bounds"]["x"] == output.get("position_x", 0)
               and b["bounds"]["y"] == output.get("position_y", 0))
    y = bar["y"] - output.get("position_y", 0)
    box = tuple(round(v * scale) for v in (center - 11, y + 3, center + 11, y + 25))
    images = [Image.open(p).convert("RGB") for p in (before, opened, closed)]
    expected_size = (output["physical_w"], output["physical_h"])
    if any(img.size != expected_size for img in images):
        raise ValueError("screenshots do not match the primary output dimensions")
    if box[0] < 0 or box[1] < 0 or box[2] > expected_size[0] or box[3] > expected_size[1]:
        raise ValueError("trigger region lies outside screenshot")
    regions = [list(img.crop(box).getdata()) for img in images]
    selected = lambda p: all(abs(a - b) <= 3 for a, b in zip(p, (39, 58, 86)))
    counts = [sum(map(selected, region)) for region in regions]
    total = len(regions[0])
    changed = sum(a != b for a, b in zip(regions[0], regions[1]))
    result = dict(box=box, selected=counts, total=total, changed=changed)
    if not (counts[0] < total * .2 and counts[1] > total * .65 and counts[2] < total * .2 and changed > total * .6):
        raise ValueError(f"trigger did not gain and lose the selected fill: {result}")
    return result


def run(args):
    evidence = Path(args.evidence)
    evidence.mkdir(parents=True, exist_ok=True)
    screenshots = Path(args.screenshots)
    socket_path = Path(args.inspect)
    last_capture = 0

    def press(key):
        subprocess.run(["sudo", "-n", args.press, key], check=True, timeout=8,
                       stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)

    def capture(label):
        nonlocal last_capture
        # Screenshot names have one-second resolution. Avoid overwriting the
        # preceding capture; still poll for a NEW file after every Print.
        previous_files = list(screenshots.glob("Screenshot*.png"))
        recent_file = max((p.stat().st_mtime for p in previous_files), default=0)
        delay = max(1.1 - (time.monotonic() - last_capture),
                    1.1 - (time.time() - recent_file))
        if delay > 0:
            time.sleep(delay)
        old = set(screenshots.glob("Screenshot*.png"))
        press("Print")
        last_capture = time.monotonic()
        deadline = last_capture + 5
        while True:
            new = set(screenshots.glob("Screenshot*.png")) - old
            if new:
                source = max(new, key=lambda p: p.stat().st_mtime_ns)
                # Decode before accepting a file that may still be written.
                try:
                    from PIL import Image
                    with Image.open(source) as image:
                        image.load()
                    if time.monotonic() >= deadline:
                        raise TimeoutError(f"screenshot decode deadline for {label}")
                    destination = evidence / f"{label}.png"
                    shutil.copyfile(source, destination)
                    return destination
                except (OSError, ValueError):
                    pass
            if time.monotonic() >= deadline:
                raise TimeoutError(f"no new complete screenshot for {label}")
            time.sleep(.1)

    try:
        # Missing Pillow is a failure, never a screenshot-size PASS.
        from PIL import Image  # noqa: F401
        press("Escape")
        baseline = wait_popup(socket_path, False)
        (evidence / "before.json").write_text(json.dumps(baseline))
        before = capture("before")
        press("Super_L")
        opened = wait_popup(socket_path, True)
        (evidence / "open.json").write_text(json.dumps(opened))
        during = capture("open")
        press("Escape")
        closed = wait_popup(socket_path, False)
        (evidence / "closed.json").write_text(json.dumps(closed))
        after = capture("closed")
        result = measure(before, during, after, args.center_x, opened)
        (evidence / "pixels.json").write_text(json.dumps(result, indent=2))
        print(f"PASS BL660 {evidence}")
        return 0
    except Exception as error:
        (evidence / "failure.txt").write_text(str(error))
        print(f"FAIL BL660 {error}; evidence={evidence}")
        return 1
    finally:
        try:
            press("Escape")
        except Exception:
            pass


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--inspect", required=True)
    parser.add_argument("--screenshots", required=True)
    parser.add_argument("--evidence", required=True)
    parser.add_argument("--center-x", required=True, type=float)
    parser.add_argument("--press", default="/usr/local/bin/sk-press")
    raise SystemExit(run(parser.parse_args()))
