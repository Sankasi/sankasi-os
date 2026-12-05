#!/usr/bin/env python3
"""BL611: verify capsule/circle geometry in actual Settings pixels."""
import importlib.util
import json
import math
import os
from pathlib import Path
import shutil
import signal
import subprocess
import tempfile
import time


def verify_switch(image, bounds, scale, on=None):
    """Fit three solid regions, excluding the one-pixel antialiasing boundary.

    Coordinates are logical; colours come from the image, so theme, accent and
    the disabled veil cannot turn a rectangular block into a passing switch.
    """
    image = image.convert("RGB")
    x, y, width, height = bounds
    if width != 40 or height != 22 or not math.isfinite(scale) or scale <= 0:
        raise ValueError("switch must be 40x22 logical pixels at a valid scale")
    left, top = math.floor(x * scale), math.floor(y * scale)
    right, bottom = math.ceil((x + 40) * scale), math.ceil((y + 22) * scale)
    if left < 0 or top < 0 or right > image.width or bottom > image.height:
        raise ValueError("switch is clipped or outside the screenshot")
    pixel = image.load()
    def sample(lx, ly):
        return pixel[min(right - 1, max(left, round((x + lx) * scale))),
                     min(bottom - 1, max(top, round((y + ly) * scale)))]
    distance = lambda a, b: max(abs(c - d) for c, d in zip(a, b))
    background = pixel[left, top]
    passing = []
    for state in [False, True] if on is None else [on]:
        center = 29 if state else 11
        knob, track = sample(center, 11), sample(8 if state else 32, 11)
        if distance(knob, track) < 20 or distance(track, background) < 6:
            continue
        counts = [0, 0, 0]
        errors = 0
        for py in range(top, bottom):
            for px in range(left, right):
                lx, ly = (px + .5) / scale - x, (py + .5) / scale - y
                td = math.hypot(max(11 - lx, 0, lx - 29), ly - 11) - 11
                kd = math.hypot(lx - center, ly - 11) - 9
                margin = .75 / scale
                if kd < -margin:
                    kind, expected = 0, knob
                elif td < -margin and kd > margin:
                    kind, expected = 1, track
                elif td > margin:
                    kind, expected = 2, background
                else:
                    continue
                counts[kind] += 1
                errors += distance(pixel[px, py], expected) > 8
        total = sum(counts)
        if min(counts) > 4 and errors <= max(1, total * .005):
            passing.append({"on": state, "bounds": list(bounds), "scale": scale,
                            "knob": list(knob), "track": list(track),
                            "sample_counts": counts, "mismatched_pixels": errors})
    if len(passing) != 1:
        raise ValueError("pixels do not show one unambiguous 40x22 capsule with an 18px circular knob")
    return passing[0]


def locate_in_row(image, row, scale, on=None):
    # Shared row contract: 12px right padding, a 40px switch. Determine y from
    # the actual pixels within the reported action bounds, not a screen guess.
    x, y, w, h = (row[k] for k in ("x", "y", "w", "h"))
    found = []
    for sy in range(math.ceil(y), math.floor(y + h - 22) + 1):
        try:
            result = verify_switch(image, (x + w - 52, sy, 40, 22), scale, on)
        except ValueError:
            continue
        found.append(result)
    if len(found) != 1:
        raise ValueError("no unique switch geometry inside its actual action row")
    return found[0]


def load_display_helpers():
    spec = importlib.util.spec_from_file_location("display_check", Path(__file__).with_name("bl665-display-check.py"))
    display = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(display)
    return display


def main():
    evidence = Path.home() / ".local/state/sankasi/evidence" / f"BL611-{time.time_ns()}"
    evidence.mkdir(parents=True)
    process = None
    private_config = None
    try:
        from PIL import Image
        display = load_display_helpers()
        binary = shutil.which("sankasi-settings")
        if not binary:
            raise RuntimeError("sankasi-settings is not installed")
        before = display.inspect_report()
        old_ids = {w["id"] for w in before.get("windows", [])}
        active = [o for o in before.get("outputs", []) if o.get("active", True)]
        if len(active) != 1:
            raise RuntimeError("live geometry check requires one active output")
        # Private app configuration: the user's desktop and saved pane are never
        # overwritten. Toggling this Night Light UI cannot change the real config.
        private_config = tempfile.TemporaryDirectory(prefix="BL611-config-")
        private = private_config.name
        config = Path(private) / "sankasi"
        config.mkdir()
        original = Path(os.environ.get("XDG_CONFIG_HOME", Path.home() / ".config")) / "sankasi"
        desktop = json.loads((original / "desktop.json").read_text()) if (original / "desktop.json").exists() else {}
        desktop.update(night_light=False, night_light_schedule="", reduce_motion=True)
        path = config / "desktop.json"
        path.write_text(json.dumps(desktop))
        if (original / "look").exists():
            shutil.copyfile(original / "look", config / "look")
        env = dict(os.environ, XDG_CONFIG_HOME=private, SANKASI_SETTINGS_PANEL="Display")
        process = subprocess.Popen([binary], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        deadline = time.monotonic() + 10
        window_id = None
        while time.monotonic() < deadline:
            report = display.inspect_report()
            window = next((w for w in report.get("windows", []) if w.get("app_id") == "sankasi-settings"
                           and w["id"] not in old_ids and w.get("focused")), None)
            if window and window.get("a11y", {}).get("tree", {}).get("children"):
                window_id = window["id"]
                break
            if process.poll() is not None:
                raise RuntimeError("new Settings process exited before mapping")
            time.sleep(.1)
        if window_id is None:
            raise RuntimeError("new focused Settings/a11y window not observed within 10s")
        observations = []
        def capture(on, page):
            report = display.inspect_report()
            window = next(w for w in report["windows"] if w["id"] == window_id)
            if not window.get("focused"):
                raise RuntimeError("the check's Settings window lost focus")
            shot, image = display.screenshot()  # polls NEW complete PNG
            output = active[0]
            if image.size != (output["physical_w"], output["physical_h"]):
                raise RuntimeError("screenshot does not match the inspected output")
            scale = output["scale"]
            bounds = window["bounds"]
            rows = {}
            for node in window.get("a11y", {}).get("tree", {}).get("children", []):
                key = node.get("key", "")
                if key == "NightLight" or key.startswith("VrrOutput(") or key == "Vrr":
                    row = {k: node[k] for k in ("x", "y", "w", "h")}
                    row["x"] += bounds["x"]
                    row["y"] += bounds["y"]
                    minimum_height = 40 if key == "NightLight" else 56
                    if row["h"] >= minimum_height and row["y"] >= bounds["y"] + 28 and row["y"] + row["h"] <= bounds["y"] + bounds["h"]:
                        rows[key] = row
            result = {}
            for key, row in rows.items():
                local_row = dict(row, x=row["x"]-output.get("position_x", 0), y=row["y"]-output.get("position_y", 0))
                result[key] = locate_in_row(image, local_row, scale, on if key == "NightLight" else None)
                result[key]["bounds"][0] += output.get("position_x", 0)
                result[key]["bounds"][1] += output.get("position_y", 0)
            shutil.copyfile(shot, evidence / f"{page}.png")
            (evidence / f"{page}.json").write_text(json.dumps({"window": window, "output": output, "observed": result}, indent=2))
            return result
        for page in range(7):
            found = capture(False, f"off-{page}")
            observations.extend({"key": k, **v} for k, v in found.items())
            if "NightLight" in found:
                night = found["NightLight"]
                x, y, w, h = night["bounds"]
                subprocess.run(["/usr/local/bin/sk-click", "click", str(round(x+w/2)), str(round(y+h/2))], check=True, timeout=15)
                deadline = time.monotonic() + 3
                while time.monotonic() < deadline and not json.loads(path.read_text()).get("night_light"):
                    time.sleep(.05)
                if not json.loads(path.read_text()).get("night_light"):
                    raise RuntimeError("click did not change the actual app preference")
                changed = None
                deadline = time.monotonic() + 3
                while time.monotonic() < deadline:
                    try:
                        changed = capture(True, f"on-{page}")
                        break
                    except ValueError:
                        time.sleep(.05)
                if changed is None:
                    raise RuntimeError("changed Night Light never settled into the on-state pill")
                if "NightLight" not in changed or not changed["NightLight"]["on"] or night["on"]:
                    raise RuntimeError("Night Light did not repaint its changed state")
                observations.extend({"key": k, **v} for k, v in changed.items())
                break
            subprocess.run(["/usr/local/bin/sk-press", "KEY_PAGEDOWN"], check=True, timeout=15)
        else:
            raise RuntimeError("Night Light switch was never fully visible")
        # Observe VRR separately if it falls below the Night Light block.
        for page in range(7):
            if any(o["key"].startswith("Vrr") for o in observations):
                break
            subprocess.run(["/usr/local/bin/sk-press", "KEY_PAGEDOWN"], check=True, timeout=15)
            found = capture(True, f"vrr-{page}")
            observations.extend({"key": k, **v} for k, v in found.items())
        if not any(o["key"].startswith("Vrr") for o in observations):
            raise RuntimeError("no actionable VRR row was observable; live VRR capability is a harness prerequisite (disabled rendering is covered on WS1)")
        (evidence / "result.json").write_text(json.dumps(observations, indent=2))
        print(f"PASS BL611 {evidence}")
        return 0
    except Exception as error:
        (evidence / "failure.txt").write_text(str(error))
        print(f"FAIL BL611 {error}; evidence={evidence}")
        return 1
    finally:
        if process is not None and process.poll() is None:
            process.terminate()
            try:
                process.wait(timeout=3)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=3)
        if private_config is not None:
            private_config.cleanup()


if __name__ == "__main__":
    def interrupted(number, frame):
        raise InterruptedError(f"BL611 check interrupted by signal {number}")
    for number in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
        signal.signal(number, interrupted)
    raise SystemExit(main())
