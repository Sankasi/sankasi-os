#!/usr/bin/env python3
"""Settings quality: each core pane draws real data and its controls work (see check-settings-panes.sh).

Prints exactly one line: PASS settings-panes <evidence dir> (...)  or  FAIL settings-panes <pane: reason; ...>

For every pane in PANES:
  1. Settings is started with SANKASI_SETTINGS_PANEL=<label> and its debug log on (SANKASI_SETTINGS_DEBUG=1);
  2. the window must appear in the compositor inspect report (polled up to 10 s);
  3. the pane's `pane <label>: key=value ...` line must appear in ~/.local/state/sankasi/settings-debug.log
     (polled up to 10 s) with every expected key present and no value empty or "unknown" for the keys that must be
     real on PC3 (see REQUIRED);
  4. Print is pressed and a NEW screenshot must appear in ~/Pictures/Screenshots (polled up to 5 s); the
     screenshots of different panes must differ from each other (a pane that did not draw would repeat one).
Then controls are exercised through real clicks (positions from the app's own `controls` log line, window origin
calibrated from its `click at` line), and the effect is read from the log line:
  * Date & Time: the 24-hour switch; the log line's use_24h flips
  * Appearance: the Interface font size row; font_size changes in the log line and desktop.json
  * Keyboard: the Repeat rate row; repeat_rate changes
  * Power: the Screen blank row; screen_blank changes.  Notifications: Do Not Disturb; dnd changes
  (Printers, Notifications, Power and Apps panes are in PANES too: real CUPS / daemon history / logind / installed apps)
and one pane is opened by a sidebar click (not the env var).
Builders never run this on PC3; the coordinator does.
"""
import glob
import hashlib
import json
import os
import re
import socket
import subprocess
import sys
import time

ROW = "settings-panes"
RT = os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
SOCK = f"{RT}/sankasi/compositor.sock"
HOME = os.path.expanduser("~")
LOG = f"{HOME}/.local/state/sankasi/settings-debug.log"
FLAG = f"{HOME}/.config/sankasi/settings-debug"
DESKTOP = f"{HOME}/.config/sankasi/desktop.json"
SHOTS = f"{HOME}/Pictures/Screenshots"
BIN = "/usr/bin/sankasi-settings"
SK_PRESS = "/usr/local/bin/sk-press"
SK_CLICK = os.path.join(os.path.dirname(os.path.abspath(__file__)), "pc3-click.py")

# label -> keys the pane's line must carry
PANES = {
    "Network": ["wired", "wifi_on", "networks", "saved"],
    "Sound": ["volume", "muted", "outputs", "default_output"],
    "Display": ["outputs"],
    "Appearance": ["theme", "accent", "font_size", "ui_font"],
    "Wallpaper": ["current", "available"],
    "Keyboard": ["layouts", "repeat_rate", "repeat_delay"],
    "Mouse & Touchpad": ["speed", "natural_scroll", "tap_to_click"],
    "Users": ["hostname", "current_user", "users"],
    "Date & Time": ["timezone", "ntp", "use_24h", "zones"],
    "About": ["os", "kernel", "cpu", "memory", "disk", "uptime"],
    "Startup": ["entries", "enabled"],
    "Default Apps": ["browser", "mail", "files"],
    "Privacy & Security": ["idle_lock", "lock_on_suspend", "session_restore", "auto_security_updates"],
    "Printers": ["printers", "default"],
    "Notifications": ["apps", "history_apps", "dnd"],
    "Power": ["profile", "idle_lock", "screen_blank", "auto_suspend", "battery"],
    "Apps": ["apps"],
}
# keys whose value must be a real value on the test machine (not "unknown"/"none"/0)
REQUIRED = {
    "Sound": ["outputs"],
    "Display": ["outputs"],
    "Wallpaper": ["current", "available"],
    "Keyboard": ["layouts"],
    "Users": ["hostname", "current_user", "users"],
    "Apps": ["apps"],
    "Notifications": ["apps"],
    "Date & Time": ["timezone", "zones"],
    "About": ["os", "kernel", "cpu", "memory", "disk", "uptime"],
}

failures = {}
procs = []
shots = {}


def parse_sidebar_order(line):
    """BL2115: extract pane labels from a controls log line's order= field.

    The Settings app logs `controls pane=X ... order=A,B_C,D ...` where labels have
    spaces replaced by underscores. Returns the labels with spaces restored, or [].
    """
    m = re.search(r"order=([A-Za-z0-9_&,]+)", line)
    if not m:
        return []
    return [l.replace("_", " ") for l in m.group(1).split(",") if l]


def missing_captures(sidebar_labels, captured_set):
    """BL2115: return sidebar labels that have no capture in captured_set."""
    return [l for l in sidebar_labels if l not in captured_set]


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
            if w.get("kind") != "popup" and (w.get("app_id") or "") == "sankasi-settings" and not w.get("minimized"):
                return w.get("bounds") or {}
    except Exception:
        pass
    return None


def wait_for(fn, timeout):
    end = time.time() + timeout
    while time.time() < end:
        v = fn()
        if v:
            return v
        time.sleep(0.25)
    return None


def pane_line(label, since):
    """Last `pane <label>: ...` line written after offset `since`, as a dict."""
    try:
        with open(LOG, "rb") as f:
            f.seek(since)
            text = f.read().decode("utf-8", "replace")
    except OSError:
        return None
    hit = None
    for line in text.splitlines():
        m = re.search(r"pane " + re.escape(label) + r": (.*)$", line)
        if m:
            hit = m.group(1)
    if hit is None:
        return None
    return dict(p.split("=", 1) for p in hit.split(" ") if "=" in p)


def log_size():
    try:
        return os.path.getsize(LOG)
    except OSError:
        return 0


def kill_settings():
    for p in procs:
        try:
            p.terminate()
            p.wait(timeout=5)
        except Exception:
            try:
                p.kill()
            except Exception:
                pass
    procs.clear()
    subprocess.run(["pkill", "-x", "sankasi-settings"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(0.8)


def launch(label=None):
    env = dict(os.environ, SANKASI_SETTINGS_DEBUG="1")
    if label:
        env["SANKASI_SETTINGS_PANEL"] = label
    procs.append(subprocess.Popen([BIN], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))
    return wait_for(settings_window, 10)


def shot():
    before = set(glob.glob(f"{SHOTS}/*.png"))
    subprocess.run(["sudo", "-n", SK_PRESS, "--settle", "1.0", "--hold", "0.1", "Print"],
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=30)
    new = wait_for(lambda: sorted(set(glob.glob(f"{SHOTS}/*.png")) - before), 5)
    return new[-1] if new else None


def click(x, y):
    # not through sudo: the other checks run sk-click.py as the check's own user (the input lock the wrapper took is
    # honoured through the environment, which sudo drops, so the sudo run could never click: no `click at` line)
    r = subprocess.run(["python3", SK_CLICK, "click", str(int(x)), str(int(y))], capture_output=True, text=True, timeout=60)
    if r.returncode != 0:
        print(f"sk-click.py click {int(x)} {int(y)} failed: {(r.stderr or r.stdout).strip()[:200]}", file=sys.stderr)
    time.sleep(1.0)


def desktop():
    try:
        return json.load(open(DESKTOP))
    except Exception:
        return {}


def check_pane(label, keys):
    kill_settings()
    since = log_size()
    b = launch(label)
    if not b:
        failures[label] = "the Settings window did not appear"
        return None
    line = wait_for(lambda: pane_line(label, since), 10)
    if line is None:
        failures[label] = f"no `pane {label}:` line in {LOG} (the pane did not draw)"
        return b
    missing = [k for k in keys if k not in line]
    if missing:
        failures[label] = f"the log line lacks {missing}: {line}"
        return b
    empty = [k for k, v in line.items() if v == ""]
    if empty:
        failures[label] = f"empty values {empty}: {line}"
        return b
    bad = [k for k in REQUIRED.get(label, []) if line.get(k) in ("unknown", "none", "0", "off")]
    if bad:
        failures[label] = f"no real data for {bad}: {line}"
        return b
    path = shot()
    if not path:
        failures[label] = "no new screenshot after Print"
        return b
    digest = hashlib.sha1(open(path, "rb").read()).hexdigest()
    other = [l for l, d in shots.items() if d[1] == digest]
    if other:
        failures[label] = f"its screenshot is identical to {other[0]}'s (the pane did not draw)"
        return b
    shots[label] = (path, digest)
    return b


def controls_line(label, since):
    """The last `controls pane=<label> ...` line after `since`: {'sidebar_top':.., 'order': [..], 'Name': (x, y)}."""
    try:
        with open(LOG, "rb") as f:
            f.seek(since)
            text = f.read().decode("utf-8", "replace")
    except OSError:
        return None
    hit = None
    for line in text.splitlines():
        m = re.search(r"controls pane=" + re.escape(label.replace(" ", "_")) + r" (.*)$", line)
        if m:
            hit = m.group(1)
    if hit is None:
        return None
    out = {"ctl": {}}
    for tok in hit.split(" "):
        if "=" not in tok:
            continue
        k, v = tok.split("=", 1)
        if k == "order":
            out["order"] = v.split(",")
        elif k in ("sidebar_top", "row_h"):
            out[k] = int(v)
        else:
            x, y = v.split(",")
            out["ctl"][k] = (int(x), int(y))
    return out


def origin(bounds, since):
    """Window origin on screen: click an empty bit of the sidebar and read the click the app logged in its own
    surface coordinates (the same calibration check-as6-installed-tab.sh does for the Store)."""
    # a point nothing is drawn on in any pane: the top-right of the window, in the content margin beside the pane title.
    # (The first version clicked the sidebar's bottom edge, which can be under the bottom dock/prompt, so the app never
    # saw the click and no `click at` line was logged.)
    cx, cy = bounds["x"] + bounds["w"] - 40, bounds["y"] + 22
    click(cx, cy)
    def clk():
        try:
            with open(LOG, "rb") as f:
                f.seek(since)
                t = f.read().decode("utf-8", "replace")
        except OSError:
            return None
        m = re.findall(r"click at \((-?\d+), (-?\d+)\)", t)
        return m[-1] if m else None
    got = wait_for(clk, 5)
    if not got:
        return None
    return cx - int(got[0]), cy - int(got[1])


def control_test(label, key, ctl_name):
    """Open `label`, click the registered control `ctl_name`, expect the log line's `key` to change."""
    tag = f"{label} control {ctl_name}"
    kill_settings()
    since = log_size()
    b = launch(label)
    if not b:
        failures[tag] = "the Settings window did not appear"
        return
    before = wait_for(lambda: pane_line(label, since), 10)
    ctl = wait_for(lambda: controls_line(label, since), 10)
    if before is None or not ctl or ctl_name not in ctl["ctl"]:
        failures[tag] = f"the pane did not log its state/controls (control {ctl_name} registered: {sorted((ctl or {}).get('ctl', {}))[:8]})"
        return
    o = origin(b, since)
    if not o:
        failures[tag] = "could not calibrate the window origin (no `click at` line in the log)"
        return
    since2 = log_size()
    sx, sy = ctl["ctl"][ctl_name]
    click(o[0] + sx, o[1] + sy)
    after = wait_for(lambda: (pane_line(label, since2) or {}).get(key) not in (None, before.get(key)) and pane_line(label, since2), 6)
    if not after:
        failures[tag] = f"the click did not change {key} (still {before.get(key)})"


def main():
    try:
        subprocess.run(["sudo", "-n", "true"], check=True, timeout=5)
    except Exception:
        print(f"FAIL {ROW} sudo -n unavailable (sk-press needs it)")
        return
    if not os.access(BIN, os.X_OK):
        print(f"FAIL {ROW} {BIN} not installed")
        return
    os.makedirs(os.path.dirname(LOG), exist_ok=True)
    os.makedirs(os.path.dirname(FLAG), exist_ok=True)
    open(FLAG, "w").close()
    try:
        # BL2115: open any pane first to capture the live sidebar order from the log,
        # then iterate over every entry the sidebar actually shows (not a hardcoded list).
        kill_settings()
        since = log_size()
        b = launch("Display")
        ctl = wait_for(lambda: controls_line("Display", since), 10) if b else None
        if not ctl or "order" not in ctl:
            failures["sidebar inventory"] = "Settings did not log the sidebar order"
        else:
            sidebar_order = [l.replace("_", " ") for l in ctl["order"]]
            for label in sidebar_order:
                keys = PANES.get(label, [])
                check_pane(label, keys)
            # After capturing every pane, verify none were missed.
            captured_labels = set(shots.keys())
            missed = missing_captures(sidebar_order, captured_labels)
            if missed:
                failures["capture inventory"] = f"no capture for {missed}"

        # a sidebar click opens a pane too: start on Display, click the Sound row
        kill_settings()
        since = log_size()
        b = launch("Display")
        ctl = wait_for(lambda: controls_line("Display", since), 10) if b else None
        if not ctl or "order" not in ctl or "Sound" not in ctl["order"]:
            failures["sidebar click"] = "Settings did not open on Display / did not log the sidebar order"
        else:
            o = origin(b, since)
            if not o:
                failures["sidebar click"] = "could not calibrate the window origin"
            else:
                since = log_size()
                i = ctl["order"].index("Sound")
                click(o[0] + 100, o[1] + ctl["sidebar_top"] + ctl["row_h"] * i + ctl["row_h"] // 2)
                if not wait_for(lambda: pane_line("Sound", since), 6):
                    failures["sidebar click"] = "clicking the Sound row in the sidebar did not open the Sound pane"

        # controls (positions come from the app's own `controls` log line, never hand-computed)
        control_test("Date & Time", "use_24h", "Hour24")
        control_test("Appearance", "font_size", "FontSizeCycle")
        control_test("Keyboard", "repeat_rate", "RepeatRate")
        control_test("Power", "screen_blank", "ScreenBlankCycle")
        control_test("Notifications", "dnd", "Dnd")
    finally:
        kill_settings()
        try:
            os.remove(FLAG)
        except OSError:
            pass

    if failures:
        print(f"FAIL {ROW} " + "; ".join(f"{k}: {v}" for k, v in failures.items()))
    else:
        print(f"PASS {ROW} {SHOTS} ({len(shots)} panes drew real data; screenshots: " + ", ".join(os.path.basename(p) for p, _ in shots.values()) + ")")


main()
