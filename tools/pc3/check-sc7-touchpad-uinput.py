#!/usr/bin/env python3
"""SC7 touchpad through a uinput touchpad (see check-sc7-touchpad-uinput.sh). One line: PASS/FAIL sc7-touchpad-uinput ...

`--pad tap|scroll` is the helper mode run as root (creates the virtual touchpad, replays the gesture, exits)."""
import json
import os
import re
import socket
import subprocess
import sys
import time

ROW = "sc7-touchpad-uinput"
HERE = os.path.dirname(os.path.abspath(__file__))


def pad(mode):
    from evdev import AbsInfo, UInput
    from evdev import ecodes as e
    caps = {
        e.EV_KEY: [e.BTN_LEFT, e.BTN_TOUCH, e.BTN_TOOL_FINGER, e.BTN_TOOL_DOUBLETAP],
        e.EV_ABS: [
            (e.ABS_X, AbsInfo(0, 0, 4000, 0, 0, 40)), (e.ABS_Y, AbsInfo(0, 0, 4000, 0, 0, 40)),
            (e.ABS_MT_SLOT, AbsInfo(0, 0, 1, 0, 0, 0)), (e.ABS_MT_TRACKING_ID, AbsInfo(0, 0, 65535, 0, 0, 0)),
            (e.ABS_MT_POSITION_X, AbsInfo(0, 0, 4000, 0, 0, 40)), (e.ABS_MT_POSITION_Y, AbsInfo(0, 0, 4000, 0, 0, 40)),
        ],
    }
    ui = UInput(caps, name="sk-test-touchpad", input_props=[e.INPUT_PROP_POINTER])
    time.sleep(3.0)  # the compositor and libinput learn the device (and apply desktop.json's tap setting)

    def w(t, c, v):
        ui.write(t, c, v)

    def down(slot, tid, x, y):
        w(e.EV_ABS, e.ABS_MT_SLOT, slot)
        w(e.EV_ABS, e.ABS_MT_TRACKING_ID, tid)
        w(e.EV_ABS, e.ABS_MT_POSITION_X, x)
        w(e.EV_ABS, e.ABS_MT_POSITION_Y, y)

    def up(slot):
        w(e.EV_ABS, e.ABS_MT_SLOT, slot)
        w(e.EV_ABS, e.ABS_MT_TRACKING_ID, -1)

    if mode == "tap":
        down(0, 1, 2000, 2000)
        w(e.EV_ABS, e.ABS_X, 2000); w(e.EV_ABS, e.ABS_Y, 2000)
        w(e.EV_KEY, e.BTN_TOUCH, 1); w(e.EV_KEY, e.BTN_TOOL_FINGER, 1); ui.syn()
        time.sleep(0.06)
        up(0)
        w(e.EV_KEY, e.BTN_TOUCH, 0); w(e.EV_KEY, e.BTN_TOOL_FINGER, 0); ui.syn()
        time.sleep(0.6)
    else:
        y_start = 2000 if mode == "scrollup" else 1000
        down(0, 1, 1800, y_start)
        down(1, 2, 2300, y_start)
        w(e.EV_ABS, e.ABS_X, 1800); w(e.EV_ABS, e.ABS_Y, y_start)
        w(e.EV_KEY, e.BTN_TOUCH, 1); w(e.EV_KEY, e.BTN_TOOL_DOUBLETAP, 1); ui.syn()
        time.sleep(0.1)
        sign = -1 if mode == "scrollup" else 1
        for i in range(1, 25):
            y = 2000 + sign * i * 60 if sign < 0 else 1000 + i * 60
            w(e.EV_ABS, e.ABS_MT_SLOT, 0); w(e.EV_ABS, e.ABS_MT_POSITION_Y, y)
            w(e.EV_ABS, e.ABS_MT_SLOT, 1); w(e.EV_ABS, e.ABS_MT_POSITION_Y, y)
            w(e.EV_ABS, e.ABS_Y, y)
            ui.syn()
            time.sleep(0.02)
        up(0); up(1)
        w(e.EV_KEY, e.BTN_TOUCH, 0); w(e.EV_KEY, e.BTN_TOOL_DOUBLETAP, 0); ui.syn()
        time.sleep(1.0)
    ui.close()


if len(sys.argv) >= 3 and sys.argv[1] == "--pad":
    pad(sys.argv[2])
    sys.exit(0)

RT = os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
SOCK = f"{RT}/sankasi/compositor.sock"
HOME = os.path.expanduser("~")
LOG = f"{HOME}/.local/state/sankasi/settings-debug.log"
FLAG = f"{HOME}/.config/sankasi/settings-debug"
DESKTOP = f"{HOME}/.config/sankasi/desktop.json"
EVID = f"{HOME}/.local/state/sankasi/evidence/sc7-touchpad"
BIN = "/usr/bin/sankasi-settings"
SK_CLICK = os.path.join(HERE, "sk-click.py")
failures = {}
passed = []
proc = None


def inspect():
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(5)
    s.connect(SOCK)
    d = b""
    while True:
        c = s.recv(65536)
        if not c:
            break
        d += c
    return json.loads(d)


def settings_window():
    try:
        for w in inspect().get("windows", []):
            if "settings" in (w.get("app_id") or "").lower() and not w.get("minimized") and w.get("kind") != "popup":
                b = w.get("bounds") or {}
                return {"x": b.get("x", 0), "y": b.get("y", 0), "w": b.get("w", 0), "h": b.get("h", 0)}
    except Exception:
        pass
    return None


def wait_for(fn, timeout, step=0.3):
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


def log_size():
    try:
        return os.path.getsize(LOG)
    except OSError:
        return 0


def tail_from(since):
    try:
        with open(LOG, "rb") as f:
            f.seek(since)
            return f.read().decode("utf-8", "replace")
    except OSError:
        return ""


def clicks_since(since):
    return re.findall(r"click at \((-?\d+), (-?\d+)\)", tail_from(since))


def repeat_rate_y(since=0):
    hit = None
    for line in tail_from(since).splitlines():
        m = re.search(r"controls pane=Keyboard .*RepeatRate=(-?\d+),(-?\d+)", line)
        if m:
            hit = int(m.group(2))
    return hit


def sk_click(*a):
    subprocess.run(["python3", SK_CLICK, *a], capture_output=True, text=True, timeout=60)
    time.sleep(1.0)


def shot(name):
    os.makedirs(EVID, exist_ok=True)
    p = f"{EVID}/{name}.png"
    r = subprocess.run(["grim", p], capture_output=True, text=True, timeout=30)
    return p if r.returncode == 0 and os.path.exists(p) else None


def run_pad(mode):
    return subprocess.run(["sudo", "-n", "python3", "-I", os.path.abspath(__file__), "--pad", mode],
                          capture_output=True, text=True, timeout=90)


def main():
    global proc
    try:
        d = json.load(open(DESKTOP))
    except Exception:
        d = {}
    original = {k: d.get(k, None) for k in ("tap_to_click", "natural_scroll")}
    d.update({"tap_to_click": True, "natural_scroll": False})
    json.dump(d, open(DESKTOP, "w"), indent=2)
    subprocess.run(["pkill", "-USR1", "-x", "sankasi-compositor"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    os.makedirs(os.path.dirname(FLAG), exist_ok=True)
    open(FLAG, "w").close()
    try:
        since = log_size()
        env = dict(os.environ, SANKASI_SETTINGS_DEBUG="1", SANKASI_SETTINGS_PANEL="Keyboard")
        proc = subprocess.Popen(["/usr/bin/sankasi-settings"], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        win = wait_for(settings_window, 15)
        if not win:
            failures["settings"] = "the Settings window did not appear"
            return
        y0 = wait_for(lambda: repeat_rate_y(since), 10)
        if y0 is None:
            failures["settings"] = "Settings did not report its Keyboard controls"
            return
        # park the pointer inside the window on a plain spot (a click there is harmless) and calibrate against the app's log
        px, py = win["x"] + win["w"] // 2, win["y"] + 90
        before = log_size()
        sk_click("click", str(px), str(py))
        got = wait_for(lambda: clicks_since(before), 5)
        if not got:
            failures["calibration"] = "the mouse click on Settings was not logged by the app"
            return
        shot("01-before")

        # TAP
        before = log_size()
        r = run_pad("tap")
        if r.returncode != 0:
            failures["touchpad"] = f"could not create the virtual touchpad: {(r.stderr or r.stdout).strip()[-200:]}"
            return
        c = wait_for(lambda: clicks_since(before), 6)
        shot("02-after-tap")
        if not c:
            failures["tap"] = "a one-finger tap on the virtual touchpad produced no click in Settings (tap-to-click not applied to the new device?)"
        else:
            dx = abs(int(c[-1][0]) - int(got[-1][0])); dy = abs(int(c[-1][1]) - int(got[-1][1]))
            if dx > 3 or dy > 3:
                failures["tap"] = f"the tap clicked at {c[-1]} but the pointer was at {got[-1]} (a tap must not move the pointer)"
            else:
                passed.append(f"tap clicked at {c[-1]}")

        # SCROLL (the pane is long; two fingers moving down)
        before = log_size()
        # which way the pane moves depends on natural scroll and on where it starts: try a swipe down, then one up
        y1 = None
        for mode in ("scrolldown", "scrollup"):
            run_pad(mode)
            y1 = wait_for(lambda: (lambda v: v if v is not None and v != y0 else None)(repeat_rate_y(before)), 4)
            shot(f"03-after-{mode}")
            if y1 is not None:
                break
        if y1 is None:
            failures["scroll"] = f"a two-finger swipe did not scroll the Keyboard pane (RepeatRate stayed at y={y0})"
        else:
            passed.append(f"two-finger scroll moved the pane (RepeatRate y {y0} -> {y1})")
    finally:
        if proc:
            proc.terminate()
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
    note = "PC3 has no physical touchpad: a uinput touchpad stands in"
    if failures:
        print(f"FAIL {ROW} " + "; ".join(f"{k}: {v}" for k, v in failures.items()) + f" ({note}); evidence {EVID}")
    else:
        print(f"PASS {ROW} {EVID} ({'; '.join(passed)}; {note})")
