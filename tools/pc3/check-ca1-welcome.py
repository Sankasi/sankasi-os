#!/usr/bin/env python3
"""CA1 / Welcome: language, keyboard, appearance + accent, wallpaper, privacy and account steps, driven with real keys.

The wizard is started with HOME set to a temporary directory seeded with a desktop.json that has a key the wizard does
not own (`zz_keep`). The installer's first-boot marker /var/lib/sankasi/welcome-done is created for the run (sudo -n) and
removed at the end. After each step's Enter the check reads that desktop.json and compares the values the step must have
saved; at the end the done marker exists, the process has exited and `zz_keep` is still there.
Prints exactly one line: PASS ca1-welcome <evidence> or FAIL ca1-welcome <reason>.
"""
import glob
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time

ROW = "ca1-welcome"
RT = os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
SOCK = f"{RT}/sankasi/compositor.sock"
SHOTS = os.path.expanduser("~/Pictures/Screenshots")
EVID = os.path.expanduser("~/.local/state/sankasi/evidence")
SK_PRESS = "/usr/local/bin/sk-press"
MARKER = "/var/lib/sankasi/welcome-done"
HOME = tempfile.mkdtemp(prefix="ca1-welcome-")
CFG = f"{HOME}/.config/sankasi/desktop.json"
proc = None


def press(*keys, settle="0.9"):
    subprocess.run(["sudo", "-n", SK_PRESS, "--settle", settle, "--hold", "0.15"] + list(keys),
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=60)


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


def welcome_window():
    try:
        for w in inspect().get("windows", []):
            if w.get("app_id") == "sankasi-welcome":
                return w
    except Exception:
        pass
    return None


def wait_for(pred, timeout, step=0.3):
    end = time.time() + timeout
    while time.time() < end:
        try:
            if pred():
                return True
        except Exception:
            pass
        time.sleep(step)
    return False


def cfg():
    try:
        return json.load(open(CFG))
    except Exception:
        return {}


def screenshot(name):
    before = set(glob.glob(f"{SHOTS}/Screenshot*.png"))
    press("Print", settle="0.5")
    end = time.time() + 5
    while time.time() < end:
        new = set(glob.glob(f"{SHOTS}/Screenshot*.png")) - before
        if new:
            dst = f"{EVID}/{ROW}-{name}.png"
            try:
                shutil.copy(sorted(new)[-1], dst)
                return dst
            except OSError:
                return sorted(new)[-1]
        time.sleep(0.2)
    return ""


def cleanup():
    if proc and proc.poll() is None:
        proc.terminate()
    subprocess.run(["sudo", "-n", "rm", "-f", MARKER], capture_output=True)
    shutil.rmtree(HOME, ignore_errors=True)


def fail(reason):
    print(f"FAIL {ROW} {reason}")
    cleanup()
    sys.exit(0)


def expect(step, want):
    """After a step's Enter: desktop.json has the values `want` (dict of key -> value)."""
    if not wait_for(lambda: all(cfg().get(k) == v for k, v in want.items()), 6):
        got = {k: cfg().get(k) for k in want}
        fail(f"after the {step} step desktop.json has {got}, wanted {want}")


def main():
    global proc
    os.makedirs(EVID, exist_ok=True)
    exe = shutil.which("sankasi-welcome") or "/usr/bin/sankasi-welcome"
    if not os.path.exists(exe):
        fail("sankasi-welcome is not installed")
    os.makedirs(os.path.dirname(CFG))
    json.dump({"zz_keep": 7, "native_mode": False}, open(CFG, "w"))
    r = subprocess.run(["sudo", "-n", "sh", "-c", f"mkdir -p /var/lib/sankasi && touch {MARKER}"], capture_output=True)
    if r.returncode != 0:
        fail("cannot create the first-boot marker (sudo -n failed)")
    env = dict(os.environ, HOME=HOME, XDG_CONFIG_HOME=f"{HOME}/.config")
    env.pop("SANKASI_WELCOME_FORCE", None)
    proc = subprocess.Popen([exe], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    if not wait_for(welcome_window, 12):
        fail("no sankasi-welcome window appeared within 12 s")
    time.sleep(1.0)
    shots = [screenshot("1-language")]
    # 1 Language: the list is this computer's installed UTF-8 locales; Down twice, Space selects, Enter continues
    installed = {l.split(".")[0] for l in subprocess.run(["locale", "-a"], capture_output=True, text=True).stdout.split()
                 if l.lower().endswith((".utf8", ".utf-8"))}
    press("Down", "Down", "space")
    press("Return")
    if not wait_for(lambda: cfg().get("locale"), 6):
        fail("after the language step desktop.json has no locale")
    loc = cfg()["locale"]
    if loc.split(".")[0] not in installed:
        fail(f"the saved locale {loc} is not an installed locale")
    if not cfg().get("keyboard_layout"):
        fail("the language step saved no keyboard layout")
    # 2 Keyboard: starts on the language's layout; Up x9 reaches the first (us), Down = English (UK) = gb, Space, Enter
    shots.append(screenshot("2-keyboard"))
    press(*(["Up"] * 9), "Down", "space")
    press("Return")
    expect("keyboard", {"keyboard_layout": "gb"})
    # 3 Appearance: starts on Dark; Up = Light, Space; Down x5 = Dark, Blue, Teal, Coral, Violet; Space; Enter
    shots.append(screenshot("3-appearance"))
    press("Up", "space")
    press("Down", "Down", "Down", "Down", "Down", "space")
    shots.append(screenshot("3b-appearance-light-violet"))
    press("Return")
    expect("appearance", {"theme_mode": "light", "accent_colour": "#A78BFA"})
    # 4 Wallpaper: starts on Aurora; Down = Fjord, Space, Enter
    shots.append(screenshot("4-wallpaper"))
    press("Down", "space")
    press("Return")
    expect("wallpaper", {"wallpaper": "fjord"})
    # 5 Privacy: Space flips the first switch (screen capture) on; Enter must NOT flip anything
    shots.append(screenshot("5-privacy"))
    press("space")
    press("Return")
    expect("privacy", {"allow_user_screencopy": True, "camera_in_use_indicator": True})
    # 6 Account (read-only), 7 Done
    shots.append(screenshot("6-account"))
    press("Return")
    shots.append(screenshot("7-done"))
    press("Return", settle="1.5")
    if not wait_for(lambda: proc.poll() is not None, 10):
        fail("Finish did not close the wizard")
    if not os.path.exists(f"{HOME}/.config/sankasi/welcome-done"):
        fail("no welcome-done marker after Finish")
    c = cfg()
    if c.get("zz_keep") != 7 or c.get("native_mode") is not False:
        fail(f"desktop.json lost keys the wizard does not own: {c}")
    cleanup()
    print(f"PASS {ROW} {[s for s in shots if s][0] if any(shots) else EVID} (7 steps driven with keys; each step saved to desktop.json: an installed locale, keyboard gb, light + Violet, fjord, screen capture on; unknown keys kept; done marker written; wizard exited)")


if __name__ == "__main__":
    main()
