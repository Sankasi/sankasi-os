#!/usr/bin/env python3
"""Files quality on PC3 (see check-files-controls.sh). Prints one line: PASS files-controls ... or FAIL files-controls ...

Files is started on a fresh test folder (~/files-controls-test with a/ b.txt c.txt, sizes differ) with its debug log on
(SANKASI_FILES_DEBUG=1). The app logs, when it changes, `state path=.. entries=N selected=.. sort=.. view=.. dialog=..
tabs=N search=.. back=.. forward=..` and `controls Name=x,y ...` (the centre of every control it drew, window
coordinates), and `click at (x, y)` for every click it receives. The window origin is calibrated from a click on an
empty bit of the sidebar (the same calibration check-as6-installed-tab.sh does for the Store); then each step clicks the
control the app reported and reads the effect from the next `state` line or from the disk.

Steps: Up, Back, Forward (history), the Sort button and the Size/Name column headers, the list/grid switch, the search
field, New folder (a directory appears on disk), Ctrl+2 / Ctrl+1 (grid/list), Ctrl+T then Ctrl+W (tab count), Alt+Enter
(Properties dialog) and Escape, Shift+Delete (delete dialog) and its Cancel button, and a breadcrumb segment.
Builders never run this on PC3; the coordinator does.
"""
import json
import os
import re
import shutil
import socket
import subprocess
import sys
import time

ROW = "files-controls"
RT = os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
SOCK = f"{RT}/sankasi/compositor.sock"
HOME = os.path.expanduser("~")
LOG = f"{HOME}/.local/state/sankasi/files-debug.log"
FLAG = f"{HOME}/.config/sankasi/files-debug"
TEST = f"{HOME}/files-controls-test"
BIN = "/usr/bin/sankasi-files"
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


def files_window():
    try:
        for w in inspect().get("windows", []):
            if w.get("kind") != "popup" and (w.get("app_id") or "") == "sankasi-files" and not w.get("minimized"):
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


def last_state(since):
    hit = None
    for line in tail_from(since).splitlines():
        m = re.search(r" state (.*)$", line)
        if m:
            hit = dict(p.split("=", 1) for p in m.group(1).split(" ") if "=" in p)
    return hit


def last_controls(since):
    hit = None
    for line in tail_from(since).splitlines():
        m = re.search(r" controls (.*)$", line)
        if m:
            hit = m.group(1)
    if hit is None:
        return None
    out = {}
    for tok in hit.split(" "):
        if "=" in tok:
            k, v = tok.split("=", 1)
            x, y = v.split(",")
            out.setdefault(k, (int(x), int(y)))
    return out


def click_abs(x, y):
    # not through sudo: the other checks run sk-click.py as the check's own user (the input lock the wrapper took is
    # honoured through the environment, which sudo drops, so the sudo run could never click: no `click at` line)
    r = subprocess.run(["python3", SK_CLICK, "click", str(int(x)), str(int(y))], capture_output=True, text=True, timeout=60)
    if r.returncode != 0:
        print(f"sk-click.py click {int(x)} {int(y)} failed: {(r.stderr or r.stdout).strip()[:200]}", file=sys.stderr)
    time.sleep(0.9)


def press(*args):
    subprocess.run(["sudo", "-n", SK_PRESS, "--settle", "0.8", "--hold", "0.1", *args],
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=30)
    time.sleep(0.6)


def fail(step, why):
    failures[step] = why


def start():
    global proc
    env = dict(os.environ, SANKASI_FILES_DEBUG="1")
    since = log_size()
    proc = subprocess.Popen([BIN, TEST], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    b = wait_for(files_window, 10)
    return b, since


def main():
    try:
        subprocess.run(["sudo", "-n", "true"], check=True, timeout=5)
    except Exception:
        print(f"FAIL {ROW} sudo -n unavailable (sk-press needs it)")
        return
    if not os.access(BIN, os.X_OK):
        print(f"FAIL {ROW} {BIN} not installed")
        return
    shutil.rmtree(TEST, ignore_errors=True)
    os.makedirs(f"{TEST}/a/deep")
    open(f"{TEST}/b.txt", "w").write("b" * 3000)
    open(f"{TEST}/c.txt", "w").write("c" * 10)
    os.makedirs(os.path.dirname(FLAG), exist_ok=True)
    open(FLAG, "w").close()
    try:
        subprocess.run(["pkill", "-x", "sankasi-files"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        time.sleep(0.5)
        b, since = start()
        if not b:
            print(f"FAIL {ROW} the Files window did not appear")
            return
        st = wait_for(lambda: last_state(since), 10)
        ctl = wait_for(lambda: last_controls(since), 5)
        if not st or not ctl:
            print(f"FAIL {ROW} Files wrote no state/controls lines to {LOG} (is the debug log on?)")
            return
        # origin: click an empty bit of the sidebar (below its last row) and read the app's own coordinates
        cx, cy = b["x"] + 20, b["y"] + b["h"] - 40
        before = log_size()
        click_abs(cx, cy)
        got = wait_for(lambda: re.findall(r"click at \((-?\d+), (-?\d+)\)", tail_from(before)), 5)
        if not got:
            print(f"FAIL {ROW} could not calibrate the window origin (no `click at` line)")
            return
        ox, oy = cx - int(got[-1][0]), cy - int(got[-1][1])

        def latest_controls():
            latest = None
            for line in tail_from(0).splitlines():
                m = re.search(r" controls (.*)$", line)
                if m:
                    latest = m.group(1)
            cmap = {}
            for tok in (latest or "").split(" "):
                if "=" in tok:
                    k, v = tok.split("=", 1)
                    x, y = v.split(",")
                    cmap.setdefault(k, (int(x), int(y)))
            return cmap

        def act(step, name, expect, timeout=5):
            """Click control `name` (as the app reported it), then wait for a state line where expect(state) holds."""
            since = log_size()
            cmap = latest_controls()
            if name not in cmap:
                return fail(step, f"the app did not report a `{name}` control (reported {sorted(cmap)[:14]})")
            click_abs(ox + cmap[name][0], oy + cmap[name][1])
            s2 = wait_for(lambda: (lambda s: s if s and expect(s) else None)(last_state(since)), timeout)
            if s2:
                passed.append(step)
            else:
                fail(step, f"after clicking {name} the state was {last_state(since)}")
            return s2

        def keys(step, chord_args, expect, timeout=5):
            since = log_size()
            press(*chord_args)
            s2 = wait_for(lambda: (lambda s: s if s and expect(s) else None)(last_state(since)), timeout)
            if s2:
                passed.append(step)
            else:
                fail(step, f"after pressing {' '.join(chord_args)} the state was {last_state(since)}")
            return s2

        base = TEST
        parent = os.path.dirname(base)
        act("Up", "Up", lambda s: s["path"] == parent)
        act("Back", "Back", lambda s: s["path"] == base)
        act("Forward", "Forward", lambda s: s["path"] == parent)
        act("Back again", "Back", lambda s: s["path"] == base)
        act("Sort button", "SortCycle", lambda s: s["sort"] == "Date")
        act("Header Size", "Sort_Size", lambda s: s["sort"] == "Size")
        act("Header Name", "Sort_Name", lambda s: s["sort"] == "Name")
        act("View switch", "ViewToggle", lambda s: s["view"] == "grid")
        act("View switch back", "ViewToggle", lambda s: s["view"] == "list")
        act("Search field", "Search", lambda s: s["search"] == "true")
        press("Escape")
        act("New folder", "NewFolder", lambda s: True)
        if not os.path.isdir(f"{TEST}/New Folder"):
            fail("New folder", "no `New Folder` directory appeared on disk")
        else:
            passed.append("New folder on disk")
        keys("Ctrl+2 grid", ["--ctrl", "2"], lambda s: s["view"] == "grid")
        keys("Ctrl+1 list", ["--ctrl", "1"], lambda s: s["view"] == "list")
        keys("Ctrl+T tab", ["--ctrl", "t"], lambda s: int(s["tabs"]) == 2)
        keys("Ctrl+W closes the tab", ["--ctrl", "w"], lambda s: int(s["tabs"]) == 1)
        press("Down")
        keys("Alt+Enter Properties", ["--alt", "Return"], lambda s: s["dialog"] == "true")
        keys("Escape closes it", ["Escape"], lambda s: s["dialog"] == "false")
        keys("Shift+Delete asks", ["--shift", "Delete"], lambda s: s["dialog"] == "true")
        act("Delete dialog Cancel", "DeleteCancel", lambda s: s["dialog"] == "false")
        # a breadcrumb segment: the last-but-one segment of the path is the parent folder
        cmap = latest_controls()
        crumbs = [k for k in cmap if k.startswith("Crumb_")]
        if len(crumbs) >= 2:
            since = log_size()
            click_abs(ox + cmap[crumbs[-2]][0], oy + cmap[crumbs[-2]][1])
            s2 = wait_for(lambda: (lambda s: s if s and s["path"] != base else None)(last_state(since)), 5)
            passed.append("Breadcrumb segment") if s2 else fail("Breadcrumb segment", f"clicking {crumbs[-2]} did not leave {base}")
        else:
            fail("Breadcrumb segment", f"the app reported fewer than two Crumb controls: {crumbs}")
    finally:
        global proc
        if proc:
            try:
                proc.terminate()
                proc.wait(timeout=5)
            except Exception:
                pass
        subprocess.run(["pkill", "-x", "sankasi-files"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        shutil.rmtree(TEST, ignore_errors=True)
        try:
            os.remove(FLAG)
        except OSError:
            pass

    if failures:
        print(f"FAIL {ROW} " + "; ".join(f"{k}: {v}" for k, v in failures.items()))
    else:
        print(f"PASS {ROW} {LOG} ({len(passed)} steps: {', '.join(passed)})")


main()
