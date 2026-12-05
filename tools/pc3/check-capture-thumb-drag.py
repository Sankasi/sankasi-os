#!/usr/bin/env python3
"""BL865: drag the screenshot thumbnail onto Terminal.

Terminal is started and `echo ` typed; Super+Shift+S, Enter (Capture) takes a screenshot and the floating thumbnail appears
(capture.thumb in the inspect report, with the picture's rectangle). The picture is dragged onto the Terminal window; the drag
image is on the screen while it moves (capture.drag is not in the report, so the check reads the thumbnail fading instead);
then ` > /tmp/capture-drag.txt` and Return are typed: the file holds the path of the screenshot, which Terminal pasted from the
`text/uri-list` the compositor offered. The thumbnail goes once an app has taken the drag.
"""
import json
import os
import socket
import subprocess
import sys
import time

ROW = "capture-thumb-drag"
RT = os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
SOCK = f"{RT}/sankasi/compositor.sock"
HERE = os.path.dirname(os.path.abspath(__file__))
SK_PRESS = "/usr/local/bin/sk-press"
OUT = "/tmp/capture-drag.txt"
EVID = os.path.expanduser("~/.local/state/sankasi/evidence")
term = None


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


def cap():
    try:
        return inspect().get("capture") or {}
    except Exception:
        return {}


def wait_for(pred, timeout, step=0.3):
    end = time.time() + timeout
    while time.time() < end:
        try:
            v = pred()
            if v:
                return v
        except Exception:
            pass
        time.sleep(step)
    return None


def press(*keys):
    subprocess.run(["sudo", "-n", SK_PRESS, "--settle", "0.8", "--hold", "0.1", *keys], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=60)


def keys_for(text):
    out = []
    for ch in text:
        if ch.isalpha() and ch.isascii() or ch.isdigit():
            out.append(ch)
        elif ch == " ":
            out.append("space")
        elif ch == "/":
            out.append("slash")
        elif ch == "-":
            out.append("minus")
        elif ch == ".":
            out.append("dot")
        elif ch == ">":
            out += ["--shift", "dot"]
        else:
            raise ValueError(ch)
    return out


def scale():
    o = inspect().get("output", {})
    pw, lw = o.get("physical_w") or 1920, o.get("logical_w") or 0
    return pw / lw if lw else 1.0


def window(prefix):
    for w in inspect().get("windows", []):
        if w.get("kind") != "popup" and (w.get("app_id") or "").startswith(prefix) and not w.get("minimized"):
            return w
    return None


def done(msg):
    print(msg)
    if term and term.poll() is None:
        term.terminate()
    subprocess.run(["pkill", "-x", "sankasi-terminal"], capture_output=True)
    try:
        os.remove(OUT)
    except OSError:
        pass
    sys.exit(0)


def main():
    global term
    os.makedirs(EVID, exist_ok=True)
    if cap().get("stage") is None:
        done(f"FAIL {ROW} the inspect report has no capture object (compositor build too old)")
    try:
        os.remove(OUT)
    except OSError:
        pass
    term = subprocess.Popen(["/usr/bin/sankasi-terminal"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    tw = wait_for(lambda: window("sankasi-terminal"), 12)
    if not tw:
        done(f"FAIL {ROW} the Terminal window did not appear")
    time.sleep(1.5)
    b = tw["bounds"]
    k = scale()
    cx, cy = int(b["x"] + b["w"] / 2), int(b["y"] + b["h"] / 3)
    subprocess.run(["python3", "-I", f"{HERE}/sk-click.py", "click", str(cx), str(cy)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=60)
    press(*keys_for("echo "))
    press("Super_L+Shift_L+s")
    if not wait_for(lambda: cap().get("stage") == "toolbar", 6):
        done(f"FAIL {ROW} the toolbar did not open: {cap()}")
    time.sleep(0.9)
    press("Return")
    thumb = wait_for(lambda: cap().get("thumb"), 12)
    if not thumb:
        done(f"FAIL {ROW} no floating thumbnail after Capture: {cap()}")
    path = thumb["path"]
    img = thumb["buttons"]["image"]
    ix, iy = int((img["x"] + img["w"] / 2) / k), int((img["y"] + img["h"] / 2) / k)
    json.dump(cap(), open(f"{EVID}/{ROW}-thumb.json", "w"))
    subprocess.run(["python3", "-I", f"{HERE}/sk-click.py", "drag", str(ix), str(iy), str(cx), str(cy), "1200"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=60)
    time.sleep(1.5)
    subprocess.run(["python3", "-I", f"{HERE}/sk-click.py", "click", str(cx), str(cy)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=60)
    press(*keys_for(" > " + OUT))
    press("Return")
    if not wait_for(lambda: os.path.exists(OUT) and open(OUT).read().strip(), 8):
        done(f"FAIL {ROW} the Terminal wrote no file: the dragged screenshot's path never reached its command line")
    got = open(OUT).read().strip()
    if got != path:
        done(f"FAIL {ROW} the Terminal received {got!r}, wanted {path!r}")
    if not wait_for(lambda: cap().get("thumb") is None or cap()["thumb"].get("path") != path, 6):
        done(f"FAIL {ROW} the thumbnail did not go after an app took the drag")
    done(f"PASS {ROW} {EVID}/{ROW}-thumb.json (the screenshot thumbnail was dragged onto Terminal, which received its path: {got})")


if __name__ == "__main__":
    main()
