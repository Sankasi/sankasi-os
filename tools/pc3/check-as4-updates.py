#!/usr/bin/env python3
"""AS4: the Updates tab lists what `apt list --upgradable` lists, with an Update All button.

Run through check-as4-updates.sh. Opens the Store, clicks "Updates" in the sidebar with a real click and reads the
Store's own log line "updates listed: N pkg=ver ..." (apps/store/src/main.rs), then compares the count and the
package set with `apt list --upgradable`. Set CHECK_AS4_APPLY=1 to also click Update All and wait for
"tx done UpdateAll -> Ok" (this really upgrades the machine; off by default).
Prints exactly one line: PASS as4-updates <evidence> (...) or FAIL as4-updates <reason>.
"""
import glob
import json
import os
import re
import socket
import subprocess
import sys
import time

ROW = "as4-updates"
RT = os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
SOCK = f"{RT}/sankasi/compositor.sock"
LOG = os.path.expanduser("~/.local/state/sankasi/store.log")
STORE = "/usr/bin/sankasi-store"
CLICK = os.path.join(os.path.dirname(os.path.abspath(__file__)), "pc3-click.py")
SK_PRESS = "/usr/local/bin/sk-press"
SHOTS = os.path.expanduser("~/Pictures/Screenshots")
proc = None


def log_text():
    try:
        return open(LOG).read()
    except OSError:
        return ""


def die(reason):
    tail = " | ".join(log_text().splitlines()[-20:])
    print(f"FAIL {ROW} {reason}; store.log tail: {tail}")
    if proc:
        proc.kill()
    sys.exit(0)


def wait_log(pattern, timeout):
    end = time.time() + timeout
    while time.time() < end:
        m = re.findall(pattern, log_text())
        if m:
            return m[-1]
        time.sleep(0.5)
    return None


def bounds():
    try:
        s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        s.settimeout(5)
        s.connect(SOCK)
        d = b""
        while True:
            c = s.recv(65536)
            if not c:
                break
            d += c
        for w in json.loads(d).get("windows", []):
            if "sankasi-store" in (w.get("app_id") or ""):
                b = w.get("bounds") or {}
                return b.get("x", 0), b.get("y", 0), b.get("w", 0), b.get("h", 0)
    except Exception:
        pass
    return None


def click(x, y):
    r = subprocess.run(["python3", CLICK, "click", str(int(x)), str(int(y))], capture_output=True, text=True, timeout=60)
    if r.returncode != 0:
        die(f"sk-click.py failed (rc {r.returncode}): {r.stderr.strip() or r.stdout.strip()}")


def apt_upgradable():
    r = subprocess.run(["apt", "list", "--upgradable"], capture_output=True, text=True, env=dict(os.environ, LC_ALL="C"))
    names = []
    for line in r.stdout.splitlines():
        if "/" in line and "upgradable from" in line:
            names.append(line.split("/")[0])
    return names


def screenshot():
    before = set(glob.glob(f"{SHOTS}/Screenshot*.png"))
    subprocess.run(["sudo", "-n", SK_PRESS, "--settle", "1.5", "--hold", "0.1", "Print"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=30)
    end = time.time() + 5
    while time.time() < end:
        new = set(glob.glob(f"{SHOTS}/Screenshot*.png")) - before
        if new:
            return sorted(new)[-1]
        time.sleep(0.2)
    return ""


def main():
    global proc
    os.makedirs(os.path.dirname(LOG), exist_ok=True)
    expected = apt_upgradable()
    proc = subprocess.Popen([STORE], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    if not wait_log(r"window created", 30):
        die("the Store did not create its window")
    b = None
    for _ in range(20):
        b = bounds()
        if b and b[2] > 600:
            break
        time.sleep(0.5)
    if not b:
        die("Store window not on the inspect socket")
    WX, WY, WW, WH = b
    cx, cy = WX + WW - 40, WY + WH - 80
    click(cx, cy)
    m = wait_log(r"click at \((-?\d+), (-?\d+)\) window_w=(\d+)", 10)
    if not m:
        die("the Store never received the calibration click")
    px, py, ww = int(m[0]), int(m[1]), int(m[2])
    ox, oy = cx - px, cy - py
    # "Updates" is the 3rd sidebar item: surface y = 52 + 56 + 14
    click(ox + 100, oy + 52 + 56 + 14)
    line = wait_log(r"updates listed: (\d+)(.*)", 15)
    if line is None:
        die("clicking Updates did not show the Updates tab (no 'updates listed' log line)")
    n, rest = int(line[0]), line[1].split()
    listed = sorted(x.split("=")[0] for x in rest)
    if n != len(expected):
        die(f"the Updates tab lists {n} updates but `apt list --upgradable` lists {len(expected)}")
    if sorted(expected) != listed:
        missing = sorted(set(expected) - set(listed))[:10]
        extra = sorted(set(listed) - set(expected))[:10]
        die(f"the Updates tab and apt list different packages (apt only: {missing}; Store only: {extra})")
    shot = screenshot()
    applied = ""
    if os.environ.get("CHECK_AS4_APPLY") == "1" and n > 0:
        mw = ww - 260
        click(ox + 230 + mw - 110 + 55, oy + 32)
        if not wait_log(r"tx start UpdateAll", 10):
            die("clicking Update All did not start a transaction")
        done = wait_log(r"tx done UpdateAll  -> (.*)", 1800)
        if done is None:
            die("Update All never finished")
        if not done.startswith("Ok"):
            die(f"Update All failed: {done}")
        left = len(apt_upgradable())
        if left:
            die(f"Update All reported Ok but apt still lists {left} upgradable packages")
        applied = "; Update All applied and apt lists none"
    proc.kill()
    print(f"PASS {ROW} {shot or LOG} (Updates tab lists the same {n} upgradable packages as apt{applied})")


if __name__ == "__main__":
    main()
