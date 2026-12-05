#!/usr/bin/env python3
"""BL664: measure real X11 windows and all three SSD controls, without string heuristics."""
import json
import os
from pathlib import Path
import re
import shutil
import socket
import subprocess
import time
import uuid

ROW = "bl664-xwayland"
CONTROLS = ((232, 100, 90), (232, 180, 74), (90, 186, 168))
HOVER_CONTROLS = ((255, 112, 100), (255, 201, 82), (100, 208, 188))


def inspect(path):
    """Inspect publishes one report; it accepts no request bytes."""
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as client:
        client.settimeout(3)
        client.connect(str(path))
        chunks = []
        while chunk := client.recv(65536):
            chunks.append(chunk)
    return json.loads(b"".join(chunks))


def mapped_window(report, title):
    for window in report.get("windows", []):
        bounds = window.get("bounds", {})
        if (window.get("title") == title and "xterm" in window.get("app_id", "").lower()
                and window.get("focused") and not window.get("minimized")
                and bounds.get("w", 0) > 100 and bounds.get("h", 0) > 50):
            return window
    return None


def control_counts(image, window, output):
    """Translate logical window bounds into the primary screenshot's physical pixels."""
    logical_w, logical_h = output["logical_w"], output["logical_h"]
    sx, sy = image.width / logical_w, image.height / logical_h
    if abs(sx - sy) > 0.02:
        raise RuntimeError("screenshot aspect does not match the inspected primary output")
    bounds = window["bounds"]
    x = bounds["x"] - output.get("position_x", 0)
    y = bounds["y"] - output.get("position_y", 0)
    # The server decoration is 28 logical pixels above the imported X11 client.
    box = (round(x * sx), round((y - 28) * sy),
           round((x + bounds["w"]) * sx), round(y * sy))
    if box[0] < 0 or box[1] < 0 or box[2] > image.width or box[3] > image.height:
        raise RuntimeError("new xterm titlebar is outside the captured primary output")
    counts = [0, 0, 0]
    for pixel in image.convert("RGB").crop(box).getdata():
        for i, color in enumerate(CONTROLS):
            if any(all(abs(pixel[c] - candidate[c]) <= 16 for c in range(3))
                   for candidate in (color, HOVER_CONTROLS[i])):
                counts[i] += 1
                break
    required = max(8, round(8 * sx * sy))
    if any(count < required for count in counts):
        raise RuntimeError(f"SSD controls missing: coral/amber/teal counts={counts}, required={required}")
    return counts


def screenshot(directory):
    before = set(directory.glob("Screenshot*.png"))
    subprocess.run(["sudo", "-n", "/usr/local/bin/sk-press", "Print"],
                   check=True, timeout=15, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        new = set(directory.glob("Screenshot*.png")) - before
        if new:
            return max(new, key=lambda path: path.stat().st_mtime_ns)
        time.sleep(0.1)
    raise RuntimeError("Print produced no NEW screenshot within five seconds")


def wait_window(sock, title, process):
    deadline = time.monotonic() + 10
    last_error = "no matching mapped window"
    previous = None
    stable_since = None
    while time.monotonic() < deadline:
        if process.poll() is not None:
            raise RuntimeError("the owned xterm exited before its window mapped")
        try:
            report = inspect(sock)
            window = mapped_window(report, title)
            if window:
                geometry = (window["id"], tuple(sorted(window["bounds"].items())))
                if geometry != previous:
                    previous, stable_since = geometry, time.monotonic()
                elif time.monotonic() - stable_since >= 0.35:
                    return report, window
        except (OSError, ValueError) as error:
            last_error = str(error)
        time.sleep(0.1)
    raise RuntimeError(f"real xterm did not map and focus within ten seconds: {last_error}")


def stop(process):
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=3)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait(timeout=3)


def main():
    from PIL import Image
    runtime = Path(os.environ.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}")
    sock = runtime / "sankasi/compositor.sock"
    display_file = runtime / "sankasi/xwayland-display"
    xterm = shutil.which("xterm")
    if not xterm:
        raise RuntimeError("xterm is missing from the test image")
    evidence = Path.home() / ".local/state/sankasi/evidence" / f"bl664-{uuid.uuid4().hex}"
    evidence.mkdir(parents=True)
    launches = []
    for epoch in range(2):
        display = display_file.read_text().strip()
        if not re.fullmatch(r":\d+", display):
            raise RuntimeError("compositor display file does not contain a local X11 display")
        title = f"BL664-{uuid.uuid4().hex}"
        env = dict(os.environ, DISPLAY=display)
        with (evidence / f"xterm-{epoch}.log").open("wb") as log:
            process = subprocess.Popen([xterm, "-title", title, "-geometry", "48x12",
                                        "-e", "/bin/sleep", "30"],
                                       env=env, stdout=subprocess.DEVNULL, stderr=log)
            try:
                report, window = wait_window(sock, title, process)
                shot = screenshot(Path.home() / "Pictures/Screenshots")
                outputs = report.get("outputs") or [report["output"]]
                output = next((o for o in outputs if o.get("primary") and o.get("active", True)), outputs[0])
                with Image.open(shot) as image:
                    counts = control_counts(image, window, output)
                shutil.copy2(shot, evidence / f"xterm-{epoch}.png")
                launches.append({"display": display, "window": window, "controls": counts})
                (evidence / f"inspect-{epoch}.json").write_text(json.dumps(report, indent=2))
            finally:
                stop(process)
        deadline = time.monotonic() + 10
        while any(w.get("title") == title for w in inspect(sock).get("windows", [])):
            if time.monotonic() >= deadline:
                raise RuntimeError("the owned X11 window was not removed after client exit")
            time.sleep(0.1)
    (evidence / "result.json").write_text(json.dumps(launches, indent=2))
    print(f"PASS {ROW} {evidence}")


if __name__ == "__main__":
    try:
        main()
    except Exception as error:
        print(f"FAIL {ROW} {error}")
        raise SystemExit(1)
