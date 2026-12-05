#!/usr/bin/env python3
"""Dim-after-idle on PC3 (see check-power-dpms.sh). Prints one line: PASS/FAIL power-dpms ...

  1. desktop.json gets dim_timeout_secs = 0, dpms_timeout_secs = 8, suspend_timeout_secs = 0 (originals restored at the end);
  2. input, then power.stage "active" and power.outputs_off 0;
  3. no input: within 25 s power.stage "screen_off" and power.outputs_off >= 1 (the DRM DPMS property was set on the outputs);
  4. one pointer move: stage "active" and outputs_off 0 within 4 s.
Builders never run this on PC3; the coordinator does.
"""
import json
import os
import socket
import subprocess
import time

ROW = "power-dpms"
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
    d.update({"dim_timeout_secs": 0, "dpms_timeout_secs": 8, "suspend_timeout_secs": 0})
    json.dump(d, open(DESKTOP, "w"), indent=2)
    subprocess.run(["pkill", "-USR1", "-x", "sankasi-compositor"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        p = power()
        if p is None or "outputs_off" not in p:
            failures["report"] = f"the inspect report has no power.outputs_off (an older compositor): {p}"
            return
        time.sleep(2)
        move_pointer(900, 500)
        move_pointer(960, 540)
        if not wait_for(lambda: (lambda q: q if q and q.get("stage") == "active" and q.get("outputs_off") == 0 else None)(power()), 5):
            failures["active"] = f"after input the stage is {power()}"
            return
        passed.append("screens on after input")
        t0 = time.time()
        off = wait_for(lambda: (lambda q: q if q and q.get("stage") == "screen_off" and q.get("outputs_off", 0) >= 1 else None)(power()), 25)
        if not off:
            failures["off"] = f"no screen-off within 25 s of idle with an 8 s timeout (report: {power()})"
            return
        passed.append(f"{off['outputs_off']} output(s) off after {time.time() - t0:.0f} s")
        move_pointer(700, 400)
        back = wait_for(lambda: (lambda q: q if q and q.get("stage") == "active" and q.get("outputs_off") == 0 else None)(power()), 4)
        if not back:
            failures["wake"] = f"input did not turn the screens back on within 4 s (report: {power()})"
        else:
            passed.append("input turned the screens back on")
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
