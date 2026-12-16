#!/usr/bin/env python3
"""Coordinator-only BL543 measurements; --pad emits one owned virtual touchpad."""
import json
import math
import os
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROW = "bl543-touch-gestures"
HERE = Path(__file__).resolve().parent


def wait_for(read, timeout=10):
    deadline = time.monotonic() + timeout
    last = None
    while time.monotonic() < deadline:
        try:
            result = read()
            if result:
                return result
        except (OSError, ValueError, KeyError) as error:
            last = error
        time.sleep(0.05)
    raise RuntimeError(f"timed out waiting for measured state ({last})")


def report(path):
    # The inspect socket sends one report and closes. Never write to it.
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as stream:
        stream.settimeout(5)
        stream.connect(str(path))
        data = bytearray()
        while True:
            chunk = stream.recv(65536)
            if not chunk:
                break
            data.extend(chunk)
            if len(data) > 16 * 1024 * 1024:
                raise ValueError("inspect report is oversized")
    return json.loads(data)


def command(path, text):
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as stream:
        stream.settimeout(5)
        stream.connect(str(path))
        stream.sendall((text + "\n").encode())
        return stream.makefile("r").readline().strip()


def workspace(path):
    words = command(path, "workspaces").split()
    if len(words) != 3 or words[0] != "ok":
        raise ValueError("invalid workspace report")
    return tuple(map(int, words[1:]))


def blue_pixels(path, bounds, logical_size):
    from PIL import Image
    x, y, w, h = (int(bounds[key]) for key in ("x", "y", "w", "h"))
    with Image.open(path) as image:
        image.load()
        sx, sy = image.width / logical_size[0], image.height / logical_size[1]
        crop = image.convert("RGB").crop((max(0, round(x * sx)), max(0, round(y * sy)),
                 min(image.width, round((x + w) * sx)), min(image.height, round((y + h) * sy))))
        pixels = iter(crop.tobytes())
        return sum(b > 150 and b > r + 60 and b > g + 60 for r, g, b in zip(pixels, pixels, pixels))


def validate(zoom_before, zoom_after, blue_before, blue_after, scroll, before_ws, after_ws, returned_ws):
    if not all(math.isfinite(value) for value in (zoom_before, zoom_after, blue_before, blue_after, scroll)):
        raise ValueError("non-finite client measurement")
    if zoom_before <= 0 or zoom_after <= zoom_before * 1.1:
        raise ValueError("the actual client did not zoom")
    if blue_before < 100 or blue_after <= blue_before * 1.2:
        raise ValueError("the rendered client square did not grow")
    if scroll == 0:
        raise ValueError("the client did not receive finger scroll")
    if abs(after_ws - before_ws) != 1 or returned_ws != before_ws:
        raise ValueError("workspace swipes did not move out and back")


def atomic_bytes(path, data):
    temporary = None
    try:
        with tempfile.NamedTemporaryFile(dir=path.parent, prefix=f".bl543-{os.getpid()}-", delete=False) as stream:
            temporary = Path(stream.name)
            if path.exists():
                os.fchmod(stream.fileno(), path.stat().st_mode & 0o777)
            stream.write(data)
            stream.flush()
            os.fsync(stream.fileno())
        temporary.replace(path)
    finally:
        if temporary is not None:
            temporary.unlink(missing_ok=True)


def atomic_json(path, value):
    atomic_bytes(path, (json.dumps(value) + "\n").encode())


def cleanup(desktop, original, restore_workspace, restore_input, process):
    errors = []
    # Each cleanup runs even if another fails: always restore the config bytes.
    actions = [lambda: atomic_bytes(desktop, original), restore_input, restore_workspace]
    if process is not None:
        def close_probe():
            try:
                process.terminate()
                process.wait(timeout=3)
            except ProcessLookupError:
                pass
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
        actions.append(close_probe)
    for action in actions:
        try:
            action()
        except Exception as error:
            errors.append(str(error))
    return "; ".join(errors)


def pad(mode):
    # Deliberately seat0 only when the coordinator owns the desktop input lock.
    # Closing this file descriptor removes the virtual device on every exit.
    from evdev import AbsInfo, UInput
    from evdev import ecodes as e
    caps = {
        e.EV_KEY: [e.BTN_LEFT, e.BTN_TOUCH, e.BTN_TOOL_FINGER, e.BTN_TOOL_DOUBLETAP, e.BTN_TOOL_TRIPLETAP],
        e.EV_ABS: [(e.ABS_X, AbsInfo(0, 0, 4000, 0, 0, 40)),
                   (e.ABS_Y, AbsInfo(0, 0, 4000, 0, 0, 40)),
                   (e.ABS_MT_SLOT, AbsInfo(0, 0, 2, 0, 0, 0)),
                   (e.ABS_MT_TRACKING_ID, AbsInfo(0, 0, 65535, 0, 0, 0)),
                   (e.ABS_MT_POSITION_X, AbsInfo(0, 0, 4000, 0, 0, 40)),
                   (e.ABS_MT_POSITION_Y, AbsInfo(0, 0, 4000, 0, 0, 40))],
    }
    points = [(1700, 1400), (2100, 1600), (2500, 1800)] if mode.startswith("swipe") else [(1700, 1800), (2300, 1800)]
    tool = e.BTN_TOOL_TRIPLETAP if len(points) == 3 else e.BTN_TOOL_DOUBLETAP
    with UInput(caps, name=f"sk-bl543-{os.getpid()}", input_props=[e.INPUT_PROP_POINTER]) as ui:
        time.sleep(3)  # Discovery only; verdicts wait for observed effects.
        for slot in range(len(points)):
            ui.write(e.EV_ABS, e.ABS_MT_SLOT, slot)
            ui.write(e.EV_ABS, e.ABS_MT_TRACKING_ID, slot + 1)

        def contacts(moved):
            for slot, (x, y) in enumerate(moved):
                ui.write(e.EV_ABS, e.ABS_MT_SLOT, slot)
                ui.write(e.EV_ABS, e.ABS_MT_POSITION_X, x)
                ui.write(e.EV_ABS, e.ABS_MT_POSITION_Y, y)
            ui.write(e.EV_ABS, e.ABS_X, moved[0][0])
            ui.write(e.EV_ABS, e.ABS_Y, moved[0][1])
            ui.syn()

        ui.write(e.EV_KEY, e.BTN_TOUCH, 1)
        ui.write(e.EV_KEY, tool, 1)
        contacts(points)
        time.sleep(0.1)
        for step in range(1, 31):
            if mode == "pinch":
                moved = [(points[0][0] - step * 15, 1800), (points[1][0] + step * 15, 1800)]
            elif mode == "scroll":
                moved = [(x, y + step * 35) for x, y in points]
            else:
                direction = -1 if mode == "swipe-left" else 1
                moved = [(x + direction * step * 35, y) for x, y in points]
            contacts(moved)
            time.sleep(0.02)
        for slot in range(len(points)):
            ui.write(e.EV_ABS, e.ABS_MT_SLOT, slot)
            ui.write(e.EV_ABS, e.ABS_MT_TRACKING_ID, -1)
        ui.write(e.EV_KEY, e.BTN_TOUCH, 0)
        ui.write(e.EV_KEY, tool, 0)
        ui.syn()
        time.sleep(0.1)


def run():
    runtime = Path(os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}"))
    inspect_path, launch = runtime / "sankasi/compositor.sock", runtime / "sankasi/launch.sock"
    home = Path.home()
    evidence = home / ".local/state/sankasi/evidence" / f"bl543-{time.time_ns()}"
    evidence.mkdir(parents=True)
    desktop = home / ".config/sankasi/desktop.json"
    if desktop.is_symlink():
        raise RuntimeError("desktop.json is a symlink; refusing to replace its target")
    original = desktop.read_bytes()
    settings = json.loads(original)
    initial = report(inspect_path)
    original_input = initial["input"]
    if not isinstance(settings, dict) or not isinstance(original_input, dict):
        raise RuntimeError("desktop preferences or compositor input settings are not ready")
    count, original_ws = workspace(launch)
    if count < 2:
        raise RuntimeError("workspace precondition: at least two existing workspaces are required")
    process = None
    failure = None
    snapshots = home / "Pictures/Screenshots"

    def switch(index):
        if command(launch, f"switch-workspace {index}") != "ok":
            raise RuntimeError("workspace selection refused")
        wait_for(lambda: workspace(launch)[1] == index)

    def screenshot(label):
        previous = set(snapshots.glob("*.png"))
        subprocess.run(["/usr/local/bin/sk-press", "Print"], check=True, timeout=10, capture_output=True)

        def fresh():
            for path in sorted(set(snapshots.glob("*.png")) - previous):
                try:
                    from PIL import Image
                    with Image.open(path) as image:
                        image.load()
                    return path
                except OSError:
                    pass
            return None
        path = wait_for(fresh, 5)
        destination = evidence / f"{label}.png"
        shutil.copy2(path, destination)
        return destination

    def emit(mode):
        subprocess.run(["sudo", "-n", "/usr/bin/python3", "-I", str(Path(__file__).resolve()), "--pad", mode],
                       check=True, timeout=15, capture_output=True)

    try:
        # Keep every unrelated preference, including screencopy consent.
        settings.update(two_finger_scroll=True, disable_while_typing=False, tap_to_click=False,
                        natural_scroll=not original_input["natural_scroll"])
        atomic_json(desktop, settings)
        wait_for(lambda: report(inspect_path)["input"]["tap_to_click"] is False
                 and report(inspect_path)["input"]["natural_scroll"] == settings["natural_scroll"])
        settings["natural_scroll"] = False
        atomic_json(desktop, settings)
        wait_for(lambda: report(inspect_path)["input"]["natural_scroll"] is False)
        switch(0)
        zoom, scroll = evidence / "zoom", evidence / "scroll"
        probe = os.environ.get("BL543_GESTURE_PROBE")
        if probe:
            if not os.access(probe, os.X_OK):
                raise RuntimeError("BL543_GESTURE_PROBE is not executable")
        else:
            flags = subprocess.check_output(["pkg-config", "--cflags", "--libs", "gtk+-3.0"], text=True).split()
            probe = str(evidence / "gesture-probe")
            subprocess.run(["cc", str(HERE / "bl543-gesture-probe.c"), "-o", probe, *flags],
                           check=True, timeout=30, capture_output=True)
        title = f"BL543 coordinator probe {os.getpid()}"
        with (evidence / "probe.log").open("wb") as log:
            process = subprocess.Popen([probe], env={**os.environ, "GDK_BACKEND": "wayland", "GDK_GL": "disable",
                "NO_AT_BRIDGE": "1", "GSETTINGS_BACKEND": "memory", "BL543_TITLE": title,
                "BL543_ZOOM_OUTPUT": str(zoom), "BL543_SCROLL_OUTPUT": str(scroll)}, stderr=log, stdout=log)

        def window():
            if process.poll() is not None:
                raise RuntimeError(f"GTK probe exited; see {evidence / 'probe.log'}")
            return next((window for window in report(inspect_path)["windows"]
                         if window.get("title") == title and not window.get("minimized")), None)
        wait_for(window, 10)
        baseline = wait_for(lambda: float(zoom.read_text()))
        # Wait for the initial configure/maximize to settle before targeting it.
        previous_bounds = None
        def settled_window():
            nonlocal previous_bounds
            current = window()
            if current is None:
                return None
            bounds = current["bounds"]
            stable = bounds == previous_bounds and bounds["w"] >= 100 and bounds["h"] >= 100
            previous_bounds = bounds.copy()
            return current if stable else None
        target = wait_for(settled_window, 10)
        bounds = target["bounds"]
        x, y = bounds["x"] + bounds["w"] // 2, bounds["y"] + bounds["h"] // 2
        work_y, work_h = int(os.environ["WORK_Y"]), int(os.environ["WORK_H"])
        if not 0 <= x < int(os.environ["OUT_W"]) or not work_y <= y < work_y + work_h:
            raise RuntimeError("probe is outside the reported primary work area")
        # sk-click's absolute input frame is documented as 1920x1080.
        # Normalize the observed logical target rather than assuming its DPI.
        input_x = round(x * 1920 / int(os.environ["OUT_W"]))
        input_y = round(y * 1080 / (work_y + work_h))
        subprocess.run(["sudo", "-n", "/usr/bin/python3", "-I", str(HERE / "sk-click.py"), "click", str(input_x), str(input_y)],
                       check=True, timeout=15, capture_output=True)
        wait_for(lambda: window() and window().get("focused"))
        before = screenshot("before-pinch")
        emit("pinch")
        enlarged = wait_for(lambda: float(zoom.read_text()) > baseline * 1.1 and float(zoom.read_text()))
        after = screenshot("after-pinch")
        emit("scroll")
        delta = wait_for(lambda: float(scroll.read_text()))
        count, before_ws = workspace(launch)
        direction = 1 if before_ws + 1 < count else -1
        first, second = ("swipe-left", "swipe-right") if direction == 1 else ("swipe-right", "swipe-left")
        emit(first)
        wait_for(lambda: workspace(launch)[1] == before_ws + direction)
        moved = workspace(launch)[1]
        emit(second)
        wait_for(lambda: workspace(launch)[1] == before_ws)
        returned = workspace(launch)[1]
        logical_size = (int(os.environ["OUT_W"]), work_y + work_h)
        blue_before = blue_pixels(before, bounds, logical_size)
        blue_after = blue_pixels(after, bounds, logical_size)
        validate(baseline, enlarged, blue_before, blue_after, delta, before_ws, moved, returned)
        atomic_json(evidence / "measurements.json", dict(zoom_before=baseline, zoom_after=enlarged,
                    blue_before=blue_before, blue_after=blue_after, scroll=delta,
                    workspace_before=before_ws, workspace_after=moved, workspace_returned=returned))
    except Exception as error:
        failure = str(error)
    finally:
        cleanup_error = cleanup(desktop, original, lambda: switch(original_ws),
            lambda: wait_for(lambda: report(inspect_path)["input"] == original_input), process)
        if cleanup_error:
            failure = f"{failure or ''} cleanup: {cleanup_error}".strip()
    if failure:
        raise RuntimeError(f"{failure}; evidence {evidence}")
    return evidence


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--pad":
        if sys.argv[2] not in ("pinch", "scroll", "swipe-left", "swipe-right"):
            raise SystemExit("invalid gesture")
        pad(sys.argv[2])
    else:
        # The shell EXIT trap forwards termination; raising here runs finally.
        def interrupted(number, frame):
            raise InterruptedError(f"check interrupted by signal {number}")
        signal.signal(signal.SIGTERM, interrupted)
        signal.signal(signal.SIGINT, interrupted)
        signal.signal(signal.SIGHUP, interrupted)
        try:
            print(f"PASS {ROW} {run()}")
        except Exception as error:
            print(f"FAIL {ROW} {error}")
            raise SystemExit(1)
