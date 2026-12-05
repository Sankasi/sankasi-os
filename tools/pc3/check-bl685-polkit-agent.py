#!/usr/bin/env python3
"""BL685: the session's polkit authentication agent shows a themed password dialog and authenticates.

Run through check-bl685-polkit-agent.sh. Needs the environment variable PC3_PASS (the test user's password);
it is never written anywhere. Prints exactly one line: PASS bl685-polkit-agent <evidence> (...) or FAIL bl685-polkit-agent <reason>.

Why a Terminal window: polkit sends an authentication request to the agent registered for the *session of the
process asking*. A command started from ssh belongs to the ssh login session, which has no agent, so it
could never reach the graphical session's agent. The check therefore opens the Terminal with its real
shortcut (Super+T; it is started by the compositor, inside the graphical session), types `pkexec touch <file>`
and the password with sk-press, and reads the effects:
  * the agent process is running and its log says it registered with polkitd,
  * the agent's dialog (an Overlay layer surface, namespace sankasi-polkit-agent) appears in the inspect report's bands,
  * a wrong password gives the agent's "attempt ... Failure" log line and the dialog stays,
  * the right password gives "-> Authenticated", the dialog closes and the root-owned file exists.
"""
import glob
import json
import os
import re
import socket
import subprocess
import sys
import time

ROW = "bl685-polkit-agent"
RT = os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
SOCK = f"{RT}/sankasi/compositor.sock"
LOG = os.path.expanduser("~/.local/state/sankasi/polkit-agent.log")
SHOTS = os.path.expanduser("~/Pictures/Screenshots")
SK_PRESS = "/usr/local/bin/sk-press"
PASS = os.environ.get("PC3_PASS", "")

SYMBOLS = {" ": "space", "/": "slash", "-": "minus", ".": "dot", ",": "comma", "=": "equal", ";": "semicolon",
           "'": "apostrophe", "`": "grave", "\\": "backslash", "[": "leftbrace", "]": "rightbrace"}
SHIFTED = {"_": "minus", "+": "equal", ":": "semicolon", '"': "apostrophe", "~": "grave", "|": "backslash",
           "<": "comma", ">": "dot", "?": "slash", "{": "leftbrace", "}": "rightbrace",
           "!": "1", "@": "2", "#": "3", "$": "4", "%": "5", "^": "6", "&": "7", "*": "8", "(": "9", ")": "0"}


def key_args(text):
    """sk-press arguments typing `text` (modifier flags apply to the next key)."""
    args = []
    for ch in text:
        if ch.isalpha() and ch.isascii():
            args += (["--shift", ch.lower()] if ch.isupper() else [ch])
        elif ch.isdigit():
            args.append(ch)
        elif ch in SYMBOLS:
            args.append(SYMBOLS[ch])
        elif ch in SHIFTED:
            args += ["--shift", SHIFTED[ch]]
        else:
            return None
    return args


def press(*args, settle="1.5"):
    subprocess.run(["sudo", "-n", SK_PRESS, "--settle", settle, "--hold", "0.2"] + list(args),
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=120)


def type_text(text, enter=True):
    a = key_args(text)
    if a is None:
        print(f"FAIL {ROW} the password contains a character this check cannot type")
        sys.exit(0)
    press(*(a + (["Return"] if enter else [])))


def windows():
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
        return json.loads(d).get("windows", [])
    except Exception:
        return []


def inspect():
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
        return json.loads(d)
    except Exception:
        return {}


def has_window(app):
    """A toplevel window whose app_id contains `app`, or (the polkit dialog) an overlay band with that namespace."""
    r = inspect()
    return any(app in (w.get("app_id") or "") for w in r.get("windows", [])) or \
        any(app in (b.get("namespace") or "") for b in r.get("bands", []))


def wait_for(pred, timeout):
    end = time.time() + timeout
    while time.time() < end:
        if pred():
            return True
        time.sleep(0.4)
    return False


def log_text():
    try:
        return open(LOG).read()
    except OSError:
        return ""


def screenshot():
    before = set(glob.glob(f"{SHOTS}/Screenshot*.png"))
    press("Print", settle="1.0")
    end = time.time() + 5
    while time.time() < end:
        new = set(glob.glob(f"{SHOTS}/Screenshot*.png")) - before
        if new:
            return sorted(new)[-1]
        time.sleep(0.2)
    return ""


def die(reason):
    tail = " | ".join(log_text().splitlines()[-12:])
    print(f"FAIL {ROW} {reason}; polkit-agent.log tail: {tail}")
    sys.exit(0)


def main():
    if not PASS:
        print(f"FAIL {ROW} PC3_PASS is not set (the test user's password is read from that environment variable)")
        return
    # 1. the agent runs and registered
    pids = subprocess.run("ps -eo pid=,comm= | awk '$2 ~ /^sankasi-polkit-/ {print $1}'", shell=True, capture_output=True, text=True).stdout.split()
    if not pids:
        die("sankasi-polkit-agent is not running in the session (start-session.sh should have started it)")
    if "registered with polkitd" not in log_text():
        die("the agent is running but its log has no 'registered with polkitd' line")

    # 2. trigger pkexec from inside the graphical session
    marker = f"/tmp/bl685ok{int(time.time())}"
    n0 = len(re.findall(r"BeginAuthentication", log_text()))
    press("--super", "t")
    if not wait_for(lambda: has_window("terminal"), 15):
        die("Super+T did not open the Terminal")
    time.sleep(2.5)
    type_text(f"pkexec touch {marker}")
    if not wait_for(lambda: has_window("sankasi-polkit-agent"), 15):
        die("pkexec did not make the agent's dialog (overlay band sankasi-polkit-agent) appear on the inspect socket")
    if len(re.findall(r"BeginAuthentication", log_text())) <= n0:
        die("the dialog is open but the agent log has no BeginAuthentication line")
    shot = screenshot()

    # 3. wrong password: error, dialog stays
    type_text("definitely-wrong-" + str(int(time.time())))
    if not wait_for(lambda: re.search(r"attempt for .*Failure", log_text()), 20):
        die("a wrong password produced no failed attempt in the agent log")
    if not has_window("sankasi-polkit-agent"):
        die("the dialog closed after a wrong password (it should stay for a retry)")

    # 4. right password: authenticated, dialog closes, root created the file
    type_text(PASS)
    if not wait_for(lambda: "-> Authenticated" in log_text(), 25):
        die("the right password did not authenticate")
    if not wait_for(lambda: not has_window("sankasi-polkit-agent"), 10):
        die("the dialog is still open after authenticating")
    if not wait_for(lambda: os.path.exists(marker), 15):
        die(f"pkexec did not run the command ({marker} missing)")
    owner = os.stat(marker).st_uid
    if owner != 0:
        die(f"{marker} is owned by uid {owner}, not root: the command did not run through pkexec")
    # close the terminal
    press("--alt", "F4", settle="1.0")
    print(f"PASS {ROW} {shot or LOG} (agent registered, dialog on the inspect socket, wrong password refused, right password ran `pkexec touch` as root)")


if __name__ == "__main__":
    main()
