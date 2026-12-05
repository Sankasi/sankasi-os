#!/usr/bin/env python3
"""BL867: drag and drop between real apps on PC3.

  1. Files opens a folder with `adir/` (holding `inner.txt`) and `drag me.txt` (a space in the name on purpose).
  2. Spring-loaded folder: the file row is dragged slowly onto the `adir` row (the pointer rests on it for over a second): Files'
     debug log says `spring: opened .../adir` and its state shows that path.
  3. Back in the folder, Terminal is started; Files is snapped left and Terminal right (Super+Left / Super+Right), so both show.
     In Terminal `echo ` is typed, the file row is dragged from Files onto the Terminal, ` > /tmp/dnd-check.txt` is typed and
     Return pressed: the file written holds the path of the dragged file, decoded (space and all).
"""
import json
import os
import re
import shutil
import socket
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import files_fx_lib as F

ROW = "dnd-files-terminal"
OUT = "/tmp/dnd-check.txt"
SYMBOLS = {" ": "space", "/": "slash", "-": "minus", ".": "dot", "_": None}


def keys_for(text):
    args = []
    for ch in text:
        if ch.isalpha() and ch.isascii():
            args += (["--shift", ch.lower()] if ch.isupper() else [ch])
        elif ch.isdigit():
            args.append(ch)
        elif ch == " ":
            args.append("space")
        elif ch == "/":
            args.append("slash")
        elif ch == "-":
            args.append("minus")
        elif ch == ".":
            args.append("dot")
        elif ch == ">":
            args += ["--shift", "dot"]
        else:
            raise ValueError(ch)
    return args


def inspect_windows():
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(5)
    s.connect(F.SOCK)
    d = b""
    while True:
        c = s.recv(65536)
        if not c:
            break
        d += c
    return json.loads(d).get("windows", [])


def window(app_prefix):
    try:
        for w in inspect_windows():
            if w.get("kind") != "popup" and (w.get("app_id") or "").startswith(app_prefix) and not w.get("minimized"):
                return w
    except Exception:
        pass
    return None


def drag(x1, y1, x2, y2, ms):
    subprocess.run([*F.Files._priv(), "python3", F.SK_CLICK, "drag", str(int(x1)), str(int(y1)), str(int(x2)), str(int(y2)), str(ms)],
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=60)


def press(*a):
    subprocess.run(["sudo", "-n", F.SK_PRESS, "--settle", "0.8", "--hold", "0.1", *a], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=30)


def done(msg):
    print(msg)
    cleanup()
    sys.exit(0)


files = None
term = None


def cleanup():
    if term and term.poll() is None:
        term.terminate()
    subprocess.run(["pkill", "-x", "sankasi-terminal"], capture_output=True)
    if files:
        files.stop()
    try:
        os.remove(OUT)
    except OSError:
        pass


def rows(f, since=0):
    last = None
    for line in f.tail_from(since).splitlines():
        m = re.search(r" rows (.*)$", line)
        if m:
            last = dict(p.split("=", 1) for p in m.group(1).split(" ") if "=" in p)
    return last


def row_xy(f, r, name):
    names = r["names"].split(",")
    i = names.index(name)
    return f.ox + int(r["x0"]) + 140, f.oy + int(r["y0"]) + int(r["pitch"]) * i + int(r["pitch"]) // 2


def main():
    global files, term
    test_dir = os.path.expanduser("~/dnd-check-dir")
    shutil.rmtree(test_dir, ignore_errors=True)
    os.makedirs(os.path.join(test_dir, "adir"))
    open(os.path.join(test_dir, "adir", "inner.txt"), "w").write("x")
    target = os.path.join(test_dir, "drag me.txt")
    open(target, "w").write("hello")
    try:
        os.remove(OUT)
    except OSError:
        pass
    files = F.Files(ROW, test_dir)
    err = files.start()
    if err:
        done(f"FAIL {ROW} {err}")
    since = 0
    r = wait = None
    end = time.time() + 10
    while time.time() < end and not r:
        r = rows(files)
        time.sleep(0.4)
    if not r or "adir" not in r.get("names", "") or "drag_me.txt" not in r.get("names", ""):
        done(f"FAIL {ROW} Files did not report its rows (is this build old?): {r}")

    # select the file (a click), then drag it slowly onto the folder row
    fx, fy = row_xy(files, r, "drag_me.txt")
    dx, dy = row_xy(files, r, "adir")
    files.click_abs(fx, fy)
    before = files.log_size()
    drag(fx, fy, dx, dy, 3600)
    ok = F.wait_for(lambda: "spring: opened" in files.tail_from(before), 8)
    if not ok:
        done(f"FAIL {ROW} resting on the adir row did not open it (log: {files.tail_from(before)[-300:]!r})")
    st = F.wait_for(lambda: (files.last_state(before) or {}).get("path", "").endswith("adir"), 6)
    if not st:
        done(f"FAIL {ROW} Files did not show adir after the spring: {files.last_state(before)}")
    # back to the folder
    back = files.controls().get("Back")
    if back:
        files.click_abs(files.ox + back[0], files.oy + back[1])
    else:
        press("Alt_L+Left")
    if not F.wait_for(lambda: (files.last_state(before) or {}).get("path", "").endswith("dnd-check-dir"), 6):
        done(f"FAIL {ROW} could not go back to the folder: {files.last_state(before)}")

    # Terminal on the right, Files on the left
    term = subprocess.Popen(["/usr/bin/sankasi-terminal"], env=dict(os.environ, SANKASI_TERMINAL_DEBUG="1"), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    tw = F.wait_for(lambda: window("sankasi-terminal"), 12)
    if not tw:
        done(f"FAIL {ROW} the Terminal window did not appear")
    time.sleep(1.5)
    press("Super_L+Right")
    time.sleep(1.2)
    fw = files._window()
    files.click_abs(int(fw["x"]) + 120, int(fw["y"]) + 300)
    press("Super_L+Left")
    time.sleep(1.5)
    tw, fw = window("sankasi-terminal"), window("sankasi-files")
    if not tw or not fw:
        done(f"FAIL {ROW} lost a window while tiling")
    tb, fb = tw["bounds"], fw["bounds"]
    if tb["x"] < fb["x"] + fb["w"] - 40:
        done(f"FAIL {ROW} the windows are not side by side (files {fb}, terminal {tb})")
    files.ox, files.oy = int(fb["x"]), int(fb["y"])
    # the list may have been redrawn (tiling changes its width): take the newest rows line that shows the folder's files
    def root_rows():
        last = None
        for line in files.tail_from(0).splitlines():
            m = re.search(r" rows (.*)$", line)
            if m:
                d = dict(p.split("=", 1) for p in m.group(1).split(" ") if "=" in p)
                if "drag_me.txt" in d.get("names", ""):
                    last = d
        return last
    r = F.wait_for(root_rows, 8)
    if not r:
        done(f"FAIL {ROW} Files did not list drag me.txt after tiling (last rows line: {rows(files, 0)}, state: {files.last_state(0)})")
    # type the start of the command in the Terminal
    tcx, tcy = int(tb["x"] + tb["w"] / 2), int(tb["y"] + tb["h"] / 2)
    files.click_abs(tcx, tcy)
    press(*keys_for("echo "))
    time.sleep(0.5)
    fx, fy = row_xy(files, r, "drag_me.txt")
    files.click_abs(fx, fy)
    drag(fx, fy, tcx, tcy, 1500)
    time.sleep(1.5)
    files.click_abs(tcx, tcy)
    press(*keys_for(" > " + OUT))
    press("Return")
    if not F.wait_for(lambda: os.path.exists(OUT) and open(OUT).read().strip(), 8):
        td = ""
        try:
            td = open(os.path.expanduser("~/.local/state/sankasi/terminal-debug.log"), errors="replace").read()[-600:].replace("\n", " | ")
        except OSError:
            pass
        done(f"FAIL {ROW} the Terminal wrote no file: the dropped path never reached the command line (Files log: {files.tail_from(0)[-500:]!r}; terminal log: {td!r})")
    got = open(OUT).read().strip()
    if got != target:
        done(f"FAIL {ROW} the Terminal received {got!r}, wanted {target!r}")
    done(f"PASS {ROW} {files.last_state(0)} (a slow drag onto adir opened it; dragging 'drag me.txt' from Files onto Terminal pasted its path, decoded: {got})")


if __name__ == "__main__":
    main()
