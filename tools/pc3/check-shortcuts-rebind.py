#!/usr/bin/env python3
"""Rebind Terminal with real keys on PC3 (see check-shortcuts-rebind.sh). Prints one line: PASS/FAIL shortcuts-rebind ...

  1. desktop.json's `shortcuts` is removed (defaults), Settings starts on its Keyboard pane with its debug log on;
  2. baseline: Ctrl+Alt+T opens a Terminal window (inspect report, polled up to 25 s);
  3. the Terminal row is clicked (the app logs its position as `RecordShortcut_terminal=x,y` in its `controls` line; the window
     origin is calibrated from the app's own `click at` line), Ctrl+Alt+Y is pressed (sk-press): desktop.json must then hold
     terminal = Ctrl+Alt+Y (evdev 21, ctrl, alt);
  4. Ctrl+Alt+Y opens a Terminal window (the compositor re-read the file on its own) and Ctrl+Alt+T opens none (8 s);
  5. the row's Reset is clicked: desktop.json is back to Ctrl+Alt+T and the chord opens a Terminal again.
Terminals the check opened are closed at the end and the original `shortcuts` entry is restored.
Builders never run this on PC3; the coordinator does.
"""
import json
import os
import re
import socket
import subprocess
import sys
import time

ROW = "shortcuts-rebind"
RT = os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
SOCK = f"{RT}/sankasi/compositor.sock"
HOME = os.path.expanduser("~")
LOG = f"{HOME}/.local/state/sankasi/settings-debug.log"
FLAG = f"{HOME}/.config/sankasi/settings-debug"
DESKTOP = f"{HOME}/.config/sankasi/desktop.json"
BIN = "/usr/bin/sankasi-settings"
SK_PRESS = "/usr/local/bin/sk-press"
SK_CLICK = os.path.join(os.path.dirname(os.path.abspath(__file__)), "pc3-click.py")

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


def windows():
    out = []
    try:
        for w in inspect().get("windows", []):
            if w.get("kind") == "popup":
                continue
            b = w.get("bounds") or {}
            out.append({"id": w["id"], "app": (w.get("app_id") or "").lower(), "x": b.get("x", 0), "y": b.get("y", 0),
                        "w": b.get("w", 0), "h": b.get("h", 0), "min": bool(w.get("minimized"))})
    except Exception:
        pass
    return out


def terminals():
    return [w for w in windows() if "terminal" in w["app"]]


def wait_for(fn, timeout, step=0.3):
    end = time.time() + timeout
    while time.time() < end:
        v = fn()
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


def controls(since):
    hit = None
    for line in tail_from(since).splitlines():
        m = re.search(r"controls pane=Keyboard (.*)$", line)
        if m:
            hit = m.group(1)
    if hit is None:
        return None
    out = {}
    for tok in hit.split(" "):
        if "=" in tok and not tok.startswith(("sidebar_top", "row_h", "order")):
            k, v = tok.split("=", 1)
            try:
                x, y = v.split(",")
                out[k] = (int(x), int(y))
            except ValueError:
                pass
    return out


def press(*args, settle="1.0"):
    subprocess.run(["sudo", "-n", SK_PRESS, "--settle", settle, "--hold", "0.15", *args],
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=60)
    time.sleep(0.8)


def click(x, y):
    # as the check's own user (the input-lock variable the wrapper set does not survive sudo)
    r = subprocess.run(["python3", SK_CLICK, "click", str(int(x)), str(int(y))], capture_output=True, text=True, timeout=60)
    if r.returncode != 0:
        print(f"sk-click.py failed: {(r.stderr or r.stdout).strip()[:200]}", file=sys.stderr)
    time.sleep(1.0)


def terminal_binding():
    try:
        d = json.load(open(DESKTOP))
    except Exception:
        return None
    for s in d.get("shortcuts") or []:
        if s.get("action") == "terminal":
            return s
    return None


def is_chord(s, key, ctrl, alt):
    return bool(s) and s.get("key") == key and bool(s.get("ctrl")) == ctrl and bool(s.get("alt")) == alt and not s.get("shift") and not s.get("super_key")


def close_new_terminals(before_ids):
    """Terminals opened by the test are maximized over Settings: close them so the next click lands on Settings."""
    if [w for w in terminals() if w["id"] not in before_ids]:
        subprocess.run(["pkill", "-f", "^/usr/bin/sankasi-terminal"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    wait_for(lambda: not [w for w in terminals() if w["id"] not in before_ids], 8)
    time.sleep(1.0)


def main():
    global proc
    try:
        subprocess.run(["sudo", "-n", "true"], check=True, timeout=5)
    except Exception:
        print(f"FAIL {ROW} sudo -n unavailable (sk-press needs it)")
        return
    for b in (BIN, SK_PRESS):
        if not os.access(b, os.X_OK):
            print(f"FAIL {ROW} {b} not installed")
            return
    original = None
    try:
        d = json.load(open(DESKTOP))
    except Exception:
        d = {}
    original = d.get("shortcuts", None)
    d.pop("shortcuts", None)
    json.dump(d, open(DESKTOP, "w"), indent=2)
    subprocess.run(["pkill", "-USR1", "-x", "sankasi-compositor"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    os.makedirs(os.path.dirname(FLAG), exist_ok=True)
    open(FLAG, "w").close()
    before_ids = {w["id"] for w in terminals()}
    try:
        time.sleep(2)
        # 2. baseline: the default chord
        press("--ctrl", "--alt", "t")
        if not wait_for(lambda: [w for w in terminals() if w["id"] not in before_ids], 25):
            failures["baseline"] = "Ctrl+Alt+T opened no Terminal window with the default binding"
            return
        passed.append("default Ctrl+Alt+T")
        known = {w["id"] for w in terminals()}

        # 3. Settings on the Keyboard pane, record mode
        since = log_size()
        env = dict(os.environ, SANKASI_SETTINGS_DEBUG="1", SANKASI_SETTINGS_PANEL="Keyboard")
        proc = subprocess.Popen([BIN], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        win = wait_for(lambda: next((w for w in windows() if "settings" in w["app"] and not w["min"]), None), 15)
        if not win:
            failures["settings"] = "the Settings window did not appear"
            return
        ctl = wait_for(lambda: controls(since), 10)
        if not ctl or "RecordShortcut_terminal" not in ctl:
            failures["settings"] = f"Settings did not report a Terminal shortcut row (controls: {sorted(ctl or {})[:10]})"
            return
        # window origin from the app's own click log
        cx, cy = win["x"] + win["w"] - 40, win["y"] + 22
        before = log_size()
        click(cx, cy)
        got = wait_for(lambda: re.findall(r"click at \((-?\d+), (-?\d+)\)", tail_from(before)), 5)
        if not got:
            failures["calibration"] = "no `click at` line in the Settings log"
            return
        ox, oy = cx - int(got[-1][0]), cy - int(got[-1][1])
        x, y = ctl["RecordShortcut_terminal"]
        click(ox + x, oy + y)
        press("--ctrl", "--alt", "y")
        if not wait_for(lambda: is_chord(terminal_binding(), 21, True, True), 8):
            failures["record"] = f"desktop.json does not hold terminal = Ctrl+Alt+Y after recording it (entry: {terminal_binding()})"
            return
        passed.append("recorded Ctrl+Alt+Y")

        # 4. the new chord is live, the old one is free
        press("--ctrl", "--alt", "y")
        if not wait_for(lambda: [w for w in terminals() if w["id"] not in known], 25):
            failures["new chord"] = "Ctrl+Alt+Y opened no Terminal window (the compositor did not take the new binding)"
        else:
            passed.append("Ctrl+Alt+Y launches the terminal")
        known = {w["id"] for w in terminals()}
        press("--ctrl", "--alt", "t")
        if wait_for(lambda: [w for w in terminals() if w["id"] not in known], 8):
            failures["old chord"] = "Ctrl+Alt+T still opens a Terminal after Terminal was rebound"
        else:
            passed.append("Ctrl+Alt+T is free")

        # 5. Reset puts it back (the Terminals the steps above opened sit over Settings: close them first)
        close_new_terminals(before_ids)
        since = log_size()
        ctl = wait_for(lambda: controls(since) or controls(0), 5) or {}
        if "ResetShortcut_terminal" not in ctl:
            failures["reset"] = f"the modified Terminal row offers no Reset (controls: {sorted(ctl)[:10]})"
        else:
            x, y = ctl["ResetShortcut_terminal"]
            click(ox + x, oy + y)
            # Settings writes desktop.json on the click; give it a moment instead of reading at once
            wait_for(lambda: (lambda bb: bb is not None and is_chord(bb, 20, True, True))(terminal_binding()), 6)
            b = terminal_binding()
            if b is not None and not is_chord(b, 20, True, True):
                failures["reset"] = f"after Reset desktop.json still has {b}"
            else:
                known = {w["id"] for w in terminals()}
                time.sleep(2)
                press("--ctrl", "--alt", "t")
                if wait_for(lambda: [w for w in terminals() if w["id"] not in known], 25):
                    passed.append("Reset: Ctrl+Alt+T launches again")
                else:
                    failures["reset"] = "after Reset, Ctrl+Alt+T opened no Terminal"
    finally:
        if proc:
            try:
                proc.terminate()
                proc.wait(timeout=5)
            except Exception:
                pass
        subprocess.run(["pkill", "-x", "sankasi-settings"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        # put the user's own `shortcuts` back
        try:
            d = json.load(open(DESKTOP))
        except Exception:
            d = {}
        if original is None:
            d.pop("shortcuts", None)
        else:
            d["shortcuts"] = original
        json.dump(d, open(DESKTOP, "w"), indent=2)
        subprocess.run(["pkill", "-USR1", "-x", "sankasi-compositor"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            os.remove(FLAG)
        except OSError:
            pass
        # the Terminal windows the check opened
        for w in terminals():
            if w["id"] not in before_ids:
                subprocess.run(["pkill", "-n", "-x", "sankasi-terminal"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


try:
    main()
finally:
    if failures:
        print(f"FAIL {ROW} " + "; ".join(f"{k}: {v}" for k, v in failures.items()))
    else:
        print(f"PASS {ROW} {DESKTOP} ({'; '.join(passed)})")
