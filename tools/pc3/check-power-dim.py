#!/usr/bin/env python3
"""Dim-after-idle on PC3 (see check-power-dim.sh). Prints one line: PASS/FAIL power-dim ...

  1. desktop.json gets dim_timeout_secs = 8, dpms_timeout_secs = 600 and suspend_timeout_secs = 0 (the originals are put back
     at the end); the compositor re-reads the file within a second (and gets a SIGUSR1 nudge);
  2. input resets the idle time (a pointer move through sk-click.py), the inspect report must say power.stage == "active";
  3. then no input: within 8 s + the fade (polled up to 25 s) power.stage must be "dimmed" and power.dim_level < 0.5;
  4. one pointer move: power.stage "active" and dim_level back above 0.95 within 3 s (the dim is cancelled by input);
  5. the Settings > Power pane's Dim row is the writer of that key: check-settings-panes clicks it; here the file is written
     directly so this check depends on the compositor alone.
Builders never run this on PC3; the coordinator does.
"""
import json
import os
import socket
import subprocess
import time

ROW = "power-dim"
RT = os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
SOCK = f"{RT}/sankasi/compositor.sock"
HOME = os.path.expanduser("~")
DESKTOP = f"{HOME}/.config/sankasi/desktop.json"
SK_CLICK = os.path.join(os.path.dirname(os.path.abspath(__file__)), "sk-click.py")
KEYS = ("dim_timeout_secs", "dpms_timeout_secs", "suspend_timeout_secs")

failures = {}
passed = []


def power():
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(5)
    s.connect(SOCK)
    d = b""
    while True:
        c = s.recv(65536)
        if not c:
            break
        d += c
    return json.loads(d).get("power")


def wait_for(fn, timeout, step=0.4):
    end = time.time() + timeout
    while time.time() < end:
        try:
            v = fn()
        except Exception:
            v = None
        if v:
            return v
        time.sleep(step)
    return None


def move_pointer(x, y):
    subprocess.run(["python3", SK_CLICK, "move", str(x), str(y)], capture_output=True, text=True, timeout=60)


def main():
    try:
        d = json.load(open(DESKTOP))
    except Exception:
        d = {}
    original = {k: d.get(k, None) for k in KEYS}
    d.update({"dim_timeout_secs": 8, "dpms_timeout_secs": 600, "suspend_timeout_secs": 0})
    json.dump(d, open(DESKTOP, "w"), indent=2)
    subprocess.run(["pkill", "-USR1", "-x", "sankasi-compositor"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        p = power()
        if p is None:
            failures["report"] = "the inspect report has no `power` section (an older compositor)"
            return
        time.sleep(2)
        move_pointer(900, 500)
        move_pointer(960, 540)
        if not wait_for(lambda: (power() or {}).get("stage") == "active", 5):
            failures["active"] = f"after input the stage is {power()}"
            return
        passed.append("active after input")
        t0 = time.time()
        dimmed = wait_for(lambda: (lambda q: q if q and q.get("stage") == "dimmed" and q.get("dim_level", 1) < 0.5 else None)(power()), 25)
        if not dimmed:
            failures["dim"] = f"no dim within 25 s of idle with an 8 s timeout (report: {power()})"
            return
        passed.append(f"dimmed after {time.time() - t0:.0f} s (level {dimmed['dim_level']:.2f})")
        move_pointer(700, 400)
        back = wait_for(lambda: (lambda q: q if q and q.get("stage") == "active" and q.get("dim_level", 0) > 0.95 else None)(power()), 3)
        if not back:
            failures["undim"] = f"input did not bring the screen back within 3 s (report: {power()})"
        else:
            passed.append("input cancelled the dim")
    finally:
        try:
            d = json.load(open(DESKTOP))
        except Exception:
            d = {}
        for k, v in original.items():
            if v is None:
                d.pop(k, None)
            else:
                d[k] = v
        json.dump(d, open(DESKTOP, "w"), indent=2)
        subprocess.run(["pkill", "-USR1", "-x", "sankasi-compositor"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


try:
    main()
finally:
    if failures:
        print(f"FAIL {ROW} " + "; ".join(f"{k}: {v}" for k, v in failures.items()))
    else:
        print(f"PASS {ROW} {SOCK} ({'; '.join(passed)})")
