#!/usr/bin/env python3
"""CA1: the lock screen locks, rejects a wrong password with an error and unlocks through PAM.

Run through check-ca1-lock-unlock.sh. Needs PC3_PASS (the test user's password) in the environment; it is never
written anywhere. Prints exactly one line: PASS ca1-lock-unlock <evidence> (...) or FAIL ca1-lock-unlock <reason>.

Steps (each is observed, not assumed):
  1. `loginctl lock-session` (the logind Lock signal the compositor now subscribes to): the compositor's inspect report
     says session_lock.locked, logind's LockedHint turns yes, session.log has "CA1: lock state changed: locked=true",
     and a screenshot of the lock frame shows the clock, the avatar disc and the glass card.
  2. a wrong password + Enter: session.log gets "lock screen auth failed", the inspect report still says locked with a
     message under the field and failed_attempts raised.
  3. PC3_PASS + Enter: session.log gets "lock screen auth succeeded", the inspect report says unlocked, LockedHint=no.
  4. Super+L locks again (real key chord) and `loginctl unlock-session` lifts it, so PC3 is never left locked.
The lock screen is drawn by the compositor, not by a client, so it has no band; the inspect report's session_lock
object (state, user, number of typed characters, message) is the compositor's own statement of it.
"""
import glob
import json
import os
import re
import socket
import subprocess
import sys
import time

ROW = "ca1-lock-unlock"
RT = os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
SOCK = f"{RT}/sankasi/compositor.sock"
SESSION_LOG = os.path.expanduser("~/.local/state/sankasi/session.log")
SHOTS = os.path.expanduser("~/Pictures/Screenshots")
EVID = os.path.expanduser("~/.local/state/sankasi/evidence")
SK_PRESS = "/usr/local/bin/sk-press"
PASS = os.environ.get("PC3_PASS", "")
ANSI = re.compile(r"\x1b\[[0-9;]*m")

SYMBOLS = {" ": "space", "/": "slash", "-": "minus", ".": "dot", ",": "comma", "=": "equal", ";": "semicolon",
           "'": "apostrophe", "`": "grave", "\\": "backslash", "[": "leftbrace", "]": "rightbrace"}
SHIFTED = {"_": "minus", "+": "equal", ":": "semicolon", '"': "apostrophe", "~": "grave", "|": "backslash",
           "<": "comma", ">": "dot", "?": "slash", "{": "leftbrace", "}": "rightbrace",
           "!": "1", "@": "2", "#": "3", "$": "4", "%": "5", "^": "6", "&": "7", "*": "8", "(": "9", ")": "0"}


def key_args(text):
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
        fail("the password contains a character this check cannot type")
    press(*(a + (["Return"] if enter else [])))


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


def lock_info():
    try:
        return inspect().get("session_lock")
    except Exception:
        return None


def wait_for(pred, timeout, step=0.4):
    end = time.time() + timeout
    while time.time() < end:
        try:
            if pred():
                return True
        except Exception:
            pass
        time.sleep(step)
    return False


def sid():
    out = subprocess.run("loginctl list-sessions --no-legend | awk '$4==\"seat0\"{print $1;exit}'", shell=True,
                         capture_output=True, text=True).stdout.strip()
    return out


def locked_hint(s):
    return subprocess.run(["loginctl", "show-session", s, "-p", "LockedHint", "--value"], capture_output=True, text=True).stdout.strip()


class Log:
    """session.log lines written after this object was made (ANSI colours stripped)."""
    def __init__(self):
        try:
            self.pos = os.path.getsize(SESSION_LOG)
        except OSError:
            self.pos = 0

    def text(self):
        try:
            with open(SESSION_LOG, "rb") as f:
                size = os.fstat(f.fileno()).st_size
                f.seek(self.pos if self.pos <= size else 0)
                return ANSI.sub("", f.read().decode("utf-8", "replace"))
        except OSError:
            return ""

    def count(self, needle):
        return self.text().count(needle)


def screenshot():
    before = set(glob.glob(f"{SHOTS}/Screenshot*.png"))
    press("Print", settle="1.0")
    end = time.time() + 6
    while time.time() < end:
        new = set(glob.glob(f"{SHOTS}/Screenshot*.png")) - before
        if new:
            return sorted(new)[-1]
        time.sleep(0.25)
    return ""


def unlock_quietly(s):
    subprocess.run(["loginctl", "unlock-session", s], capture_output=True)


SID = ""


def fail(reason):
    tail = " | ".join(Log().text().splitlines()[-6:])
    print(f"FAIL {ROW} {reason}; session.log tail: {tail}")
    if SID:
        unlock_quietly(SID)   # never leave the test machine locked
    sys.exit(0)


def check_lock_frame(path):
    """Pixel assertions on a screenshot of the lock frame (1080p geometry scaled by height/1080)."""
    try:
        from PIL import Image
    except Exception:
        fail("python3 PIL is not installed, cannot assert the lock screen pixels")
    img = Image.open(path).convert("RGB")
    w, h = img.size
    k = h / 1080.0
    cx, cy = w // 2, h // 2
    px = img.load()
    # avatar disc: fill colour #344050 at the centre of the card header, right of the initial letter
    ax, ay = int(cx + 22 * k), cy
    av = px[ax, ay]
    if not all(abs(av[i] - c) <= 8 for i, c in enumerate((52, 64, 80))):
        fail(f"no avatar disc at the card header: pixel {av} at ({ax},{ay}), expected about (52, 64, 80)")
    # clock: bright text above the card
    bright = 0
    for x in range(int(cx - 150 * k), int(cx + 150 * k), 2):
        for y in range(int(cy - 175 * k), int(cy - 125 * k), 2):
            r, g, b = px[x, y]
            if r > 200 and g > 200 and b > 200:
                bright += 1
    if bright < 30:
        fail(f"no clock text above the card ({bright} bright pixels)")
    # glass card: darker than the backdrop beside it, same rows
    def mean(x0, x1, y0, y1):
        tot = n = 0
        for x in range(int(x0), int(x1), 3):
            for y in range(int(y0), int(y1), 3):
                r, g, b = px[x, y]
                tot += r + g + b
                n += 1
        return tot / max(1, n)
    inside = mean(cx - 165 * k, cx - 150 * k, cy + 140 * k, cy + 230 * k)
    outside = mean(cx - 330 * k, cx - 300 * k, cy + 140 * k, cy + 230 * k)
    if outside > 30 and inside > 0.9 * outside:
        fail(f"the card is not darker than the backdrop (inside {inside:.0f}, outside {outside:.0f})")
    return bright


def main():
    global SID
    if not PASS:
        print(f"FAIL {ROW} PC3_PASS is not set")
        return
    SID = sid()
    if not SID:
        print(f"FAIL {ROW} no seat0 session")
        return
    os.makedirs(EVID, exist_ok=True)
    info = lock_info()
    if info is None:
        print(f"FAIL {ROW} the inspect report has no session_lock object (compositor build too old, or the socket is not readable)")
        return
    if info.get("locked"):
        unlock_quietly(SID)
        if not wait_for(lambda: not (lock_info() or {}).get("locked"), 10):
            print(f"FAIL {ROW} the session was locked at the start and loginctl unlock-session did not lift it")
            return

    # 1. lock through logind
    log = Log()
    subprocess.run(["loginctl", "lock-session", SID], check=False)
    if not wait_for(lambda: (lock_info() or {}).get("locked"), 10):
        fail("loginctl lock-session did not lock: the inspect report says session_lock.locked is false")
    if not wait_for(lambda: locked_hint(SID) == "yes", 8):
        fail(f"logind LockedHint is '{locked_hint(SID)}' while the compositor is locked (the compositor should publish it)")
    if "CA1: lock state changed: locked=true" not in log.text():
        fail("session.log has no 'CA1: lock state changed: locked=true' line")
    time.sleep(1.0)
    shot = screenshot()
    if not shot:
        fail("no screenshot of the lock screen")
    bright = check_lock_frame(shot)

    # 2. wrong password
    log2 = Log()
    n_fail = (lock_info() or {}).get("failed_attempts", 0)
    type_text("definitely-wrong-" + str(int(time.time())))
    if not wait_for(lambda: log2.count("lock screen auth failed") >= 1, 25):
        fail("a wrong password produced no 'lock screen auth failed' line in session.log")
    li = lock_info() or {}
    if not li.get("locked"):
        fail("the session unlocked after a wrong password")
    if li.get("failed_attempts", 0) <= n_fail:
        fail("failed_attempts did not rise after a wrong password")
    if not wait_for(lambda: bool((lock_info() or {}).get("message")), 5):
        fail("no error message under the password field after a wrong password")
    err = (lock_info() or {}).get("message")

    # 3. right password
    time.sleep(2.0)
    log3 = Log()
    type_text(PASS)
    if not wait_for(lambda: log3.count("lock screen auth succeeded") >= 1, 30):
        fail("the right password produced no 'lock screen auth succeeded' line (PAM refused it?)")
    if not wait_for(lambda: not (lock_info() or {}).get("locked"), 10):
        fail("the compositor still reports locked after PAM succeeded")
    if not wait_for(lambda: locked_hint(SID) == "no", 8):
        fail(f"logind LockedHint is '{locked_hint(SID)}' after unlocking")

    # 4. Super+L, then loginctl unlock-session
    time.sleep(1.0)
    press("--super", "l")
    if not wait_for(lambda: (lock_info() or {}).get("locked"), 10):
        fail("Super+L did not lock")
    unlock_quietly(SID)
    if not wait_for(lambda: not (lock_info() or {}).get("locked"), 10):
        fail("loginctl unlock-session did not lift the Super+L lock")
    print(f"PASS {ROW} {shot} (lock-session locked it and LockedHint=yes; lock frame has clock ({bright} bright px), avatar disc and glass card; wrong password -> '{err}'; right password unlocked through PAM and LockedHint=no; Super+L locks and unlock-session lifts)")


if __name__ == "__main__":
    main()
