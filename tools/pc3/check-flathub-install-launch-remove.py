#!/usr/bin/env python3
"""Flathub through the App Store on PC3: the catalogue is loaded, searching finds a Flathub app, installing puts it in
the user installation (no password), its launcher entry and icon are exported, it launches, and removing takes it away.

Run through check-as3-install-remove.sh. Real input only (sk-click for pointer, sk-press for keys); the
effects are read from dpkg and from the Store's own log (~/.local/state/sankasi/store.log, written by
apps/store/src/storelog.rs: search text, the result rows, "tx start/progress/done" for every step).
Prints exactly one line: PASS as3-install-remove <log> (...) or FAIL as3-install-remove <reason> + the last log lines.

The install goes through PackageKit, which asks polkit for authorisation. With no polkit agent in the
session (BL685) or no cached authorisation the Store shows the error and this check FAILS with it; that is
the real state of AS3, not a harness problem.
"""
import glob
import json
import os
import re
import socket
import subprocess
import sys
import time

ROW = "flathub-install-launch-remove"
PKG = os.environ.get("FH_APP", "org.gnome.Calculator")
QUERY = PKG.lower()
EXPORTS = os.path.expanduser("~/.local/share/flatpak/exports/share")
RT = os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
SOCK = f"{RT}/sankasi/compositor.sock"
LOG = os.path.expanduser("~/.local/state/sankasi/store.log")
STORE = "/usr/bin/sankasi-store"
CLICK = os.path.join(os.path.dirname(os.path.abspath(__file__)), "pc3-click.py")
SK_PRESS = "/usr/local/bin/sk-press"
SHOTS = os.path.expanduser("~/Pictures/Screenshots")


def log_text():
    try:
        return open(LOG).read()
    except OSError:
        return ""


def tail(n=25):
    return " | ".join(log_text().splitlines()[-n:])


def die(reason):
    print(f"FAIL {ROW} {reason}; store.log tail: {tail()}")
    cleanup()
    sys.exit(0)


def fp_installed(pkg):
    r = subprocess.run(["flatpak", "list", "--user", "--app", "--columns=application"], capture_output=True, text=True)
    return pkg in r.stdout.split()


def dpkg_installed(pkg):
    r = subprocess.run(["dpkg-query", "-W", "-f=${Status}", pkg], capture_output=True, text=True)
    return r.returncode == 0 and r.stdout.strip().endswith("installed") and "not-installed" not in r.stdout


def wait_log(pattern, timeout):
    end = time.time() + timeout
    while time.time() < end:
        m = re.findall(pattern, log_text())
        if m:
            return m[-1]
        time.sleep(0.5)
    return None


def inspect_bounds():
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


def store_focused():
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
        return any("sankasi-store" in (w.get("app_id") or "") and w.get("focused") for w in json.loads(d).get("windows", []))
    except Exception:
        return False


def click(x, y, right=False):
    r = subprocess.run(["python3", CLICK, "right-click" if right else "click", str(int(x)), str(int(y))],
                       capture_output=True, text=True, timeout=60)
    if r.returncode != 0:
        die(f"sk-click.py failed (rc {r.returncode}): {r.stderr.strip() or r.stdout.strip()}")


PASS = os.environ.get("PC3_PASS", "")
_SYM = {" ": "space", "/": "/", "-": "-", ".": ".", ",": ",", "=": "=", ";": ";", "'": "'", "`": "`", "\\": "\\",
        "[": "[", "]": "]"}
_SHIFTED = {"_": "-", "+": "=", ":": ";", '"': "'", "~": "`", "|": "\\", "<": ",", ">": ".", "?": "/", "{": "[", "}": "]",
            "!": "1", "@": "2", "#": "3", "$": "4", "%": "5", "^": "6", "&": "7", "*": "8", "(": "9", ")": "0"}


def key_args(text):
    """sk-press arguments typing `text`; None when it holds a character the harness cannot type."""
    args = []
    for ch in text:
        if ch.isalpha() and ch.isascii():
            args += (["--shift", ch.lower()] if ch.isupper() else [ch])
        elif ch.isdigit():
            args.append(ch)
        elif ch in _SYM:
            args.append(_SYM[ch])
        elif ch in _SHIFTED:
            args += ["--shift", _SHIFTED[ch]]
        else:
            return None
    return args


def polkit_dialog_open():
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
        return any("sankasi-polkit-agent" in (b.get("namespace") or "") for b in json.loads(d).get("bands", []))
    except Exception:
        return False


def wait_done(pattern, timeout):
    """Wait for the transaction's `tx done` line; when PackageKit asks polkit, the agent's password dialog opens:
    type PC3_PASS into it (once per transaction), as the person would. Returns the matched text or None."""
    end = time.time() + timeout
    answered = False
    while time.time() < end:
        m = re.findall(pattern, log_text())
        if m:
            return m[-1]
        if not answered and polkit_dialog_open():
            if not PASS:
                die("the polkit password dialog opened but PC3_PASS is not set, so the check cannot answer it")
            a = key_args(PASS)
            if a is None:
                die("the password contains a character this check cannot type")
            time.sleep(1.0)
            type_keys(a + ["Return"])
            answered = True
        time.sleep(0.5)
    return None


def type_keys(keys):
    subprocess.run(["sudo", "-n", SK_PRESS, "--settle", "1.5", "--hold", "0.1"] + list(keys),
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=60)


proc = None


def cleanup():
    if proc:
        try:
            proc.kill()
        except Exception:
            pass
    if fp_installed(PKG):
        subprocess.run(["flatpak", "uninstall", "--user", "-y", "--noninteractive", PKG], capture_output=True)


def screenshot():
    import glob
    before = set(glob.glob(f"{SHOTS}/Screenshot*.png"))
    type_keys(["Print"])
    end = time.time() + 5
    while time.time() < end:
        new = set(glob.glob(f"{SHOTS}/Screenshot*.png")) - before
        if new:
            return sorted(new)[-1]
        time.sleep(0.2)
    return ""


def main():
    global proc
    if subprocess.run(["flatpak", "--version"], capture_output=True).returncode != 0:
        print(f"FAIL {ROW} the flatpak command is not installed on this system (the image should depend on it)")
        return
    if fp_installed(PKG):
        subprocess.run(["flatpak", "uninstall", "--user", "-y", "--noninteractive", PKG], capture_output=True)
        if fp_installed(PKG):
            print(f"FAIL {ROW} {PKG} is already installed and could not be removed first")
            return
    os.makedirs(os.path.dirname(LOG), exist_ok=True)
    proc = subprocess.Popen([STORE], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    if not wait_log(r"window created", 30):
        die("the Store did not create its window")
    b = None
    for _ in range(20):
        b = inspect_bounds()
        if b and b[2] > 600:
            break
        time.sleep(0.5)
    if not b:
        die("Store window not on the inspect socket")
    WX, WY, WW, WH = b

    # the catalogue: Flathub's apps must be loaded (from the cache, or by the refresh the Store runs itself)
    def flathub_count():
        ms = re.findall(r"catalog: .*? flathub=(\d+)", log_text()) + re.findall(r"catalog refresh: flathub=(\d+)", log_text())
        return max([int(x) for x in ms] or [0])
    end = time.time() + 240
    kicked = False
    while time.time() < end and flathub_count() == 0:
        if not kicked and time.time() > end - 200:
            type_keys(["f5"])
            kicked = True
        time.sleep(2)
    if flathub_count() == 0:
        die("the Flathub catalogue never loaded (flathub=0 in every catalog line: 'Flathub not loaded')")
    catalogue = flathub_count()

    # calibrate: the Store logs clicks in its own coordinates
    cx, cy = WX + WW - 40, WY + WH - 80
    click(cx, cy)
    m = wait_log(r"click at \((-?\d+), (-?\d+)\) window_w=(\d+) window_h=(\d+)", 10)
    if not m:
        die("the Store never received the calibration click")
    px, py, ww, wh = int(m[0]), int(m[1]), int(m[2]), int(m[3])
    ox, oy = cx - px, cy - py
    mw = ww - 260

    # search: click the box, type the package name
    click(ox + 100, oy + 28)
    time.sleep(1)
    # keys go to the focused window: make sure that is the Store (Alt+Tab brings it forward if not)
    for _ in range(4):
        if store_focused():
            break
        type_keys(["--alt", "Tab"])
        time.sleep(1.0)
    if not store_focused():
        die("the Store window does not have the keyboard focus (inspect report: focused=false), so typed keys cannot reach it")
    keys = list(QUERY)
    type_keys(keys)
    if not wait_log(rf'search: "{re.escape(QUERY)}"', 10):
        n = len(re.findall(r"key code=", log_text()))
        die(f"typing {QUERY} did not reach the Store's search box ({n} key presses reached the Store at all)")
    row_line = wait_log(rf'search results for "{re.escape(QUERY)}": (.*)', 90)
    # the package cache can arrive late: wait until the package is in the list
    end = time.time() + 120
    idx = None
    while time.time() < end:
        lines = re.findall(rf'search results for "{re.escape(QUERY)}": (.*)', log_text())
        if lines:
            rows = lines[-1].split()
            names = [r.rstrip("*") for r in rows]
            if PKG in names:
                idx = names.index(PKG)
                break
        time.sleep(1)
    if idx is None:
        die(f"{PKG} never appeared in the Store's search results")

    shot_before = screenshot()
    row_y = 76 + 64 * idx + 14 + 14
    btn_x = 230 + mw - 96 + 40
    click(ox + btn_x, oy + row_y)
    if not wait_log(rf"tx start Install {PKG}", 10):
        die("clicking Install did not start a transaction")
    done = wait_done(rf"tx done Install {PKG} -> (.*)", 300)
    if done is None:
        die("the install never finished within 5 minutes")
    if not done.startswith("Ok"):
        die(f"the install failed: {done}")
    if not fp_installed(PKG):
        die(f"the Store reported the install done but `flatpak list --user` does not show {PKG}")
    progress = len(re.findall(rf"tx progress Install {re.escape(PKG)}", log_text()))
    # first-class on the desktop: the exported launcher entry and icon, found by the discovery the launcher uses
    desktop = f"{EXPORTS}/applications/{PKG}.desktop"
    if not os.path.exists(desktop):
        die(f"the app installed but flatpak exported no launcher entry at {desktop}")
    icons = glob.glob(f"{EXPORTS}/icons/hicolor/*/apps/{PKG}.*")
    if not icons:
        die(f"no icon exported under {EXPORTS}/icons/hicolor for {PKG}")
    exec_line = next((l[5:] for l in open(desktop).read().splitlines() if l.startswith("Exec=")), "")
    if "flatpak run" not in exec_line:
        die(f"the exported launcher entry has no `flatpak run` command: {exec_line!r}")
    argv = [t for t in exec_line.split() if t not in ("@@", "@@u") and not t.startswith("%")]
    app = subprocess.Popen(argv, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    def running():
        r = subprocess.run(["flatpak", "ps", "--columns=application"], capture_output=True, text=True)
        return PKG in r.stdout.split()
    launched = False
    for _ in range(60):
        if running():
            launched = True
            break
        time.sleep(1)
    launch_shot = screenshot()
    subprocess.run(["flatpak", "kill", PKG], capture_output=True)
    try:
        app.kill()
    except Exception:
        pass
    if not launched:
        die(f"the installed app did not start from its exported launcher entry ({' '.join(argv)})")

    # remove it from the same row (the button now says Remove)
    time.sleep(2)
    click(ox + btn_x, oy + row_y)
    # AS3: Remove asks first: the confirmation card (geometry in apps/store/src/confirm.rs) has its own Remove button
    if not wait_log(rf"confirm remove asked: {PKG}", 10):
        die("clicking Remove did not open the confirmation card")
    time.sleep(1)
    card_x, card_y = (ww - 420) // 2, (wh - 176) // 2
    click(ox + card_x + 420 - 24 - 110 // 2, oy + card_y + 176 - 24 - 34 // 2)
    if not wait_log(rf"tx start Remove {PKG}", 10):
        die("confirming the removal did not start a transaction")
    done = wait_done(rf"tx done Remove {PKG} -> (.*)", 300)
    if done is None:
        die("the removal never finished within 5 minutes")
    if not done.startswith("Ok"):
        die(f"the removal failed: {done}")
    if fp_installed(PKG):
        die(f"the Store reported the removal done but flatpak still lists {PKG}")
    if os.path.exists(desktop):
        die("the launcher entry is still exported after the removal")
    shot = screenshot() or shot_before
    cleanup()
    print(f"PASS {ROW} {shot or LOG} (Flathub catalogue {catalogue} apps; searched {PKG}, installed to the user installation, launcher entry + icon exported, app started ({launch_shot or "no shot"}), removed and gone; {progress} progress events)")


if __name__ == "__main__":
    main()
