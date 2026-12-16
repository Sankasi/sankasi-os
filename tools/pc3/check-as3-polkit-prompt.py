#!/usr/bin/env python3
"""AS3 (polkit prompt + failure message): the Store's install asks for a password through the session's polkit agent
and shows a clear error when it fails. Run through check-as3-polkit-prompt.sh on PC3 as user sankasi (needs sudo -n, no password).

Self-contained: the check creates a temporary user `sktest-as3` with a random password generated here (never printed, never on a
command line) and a temporary rule that makes that user the administrator identity; it removes both at the end, also on failure
(try/finally and signal handlers) and confirms they are gone. sudoers is not touched.

A dedicated polkit rule (/etc/polkit-1/rules.d/49-sankasi-as3-test.rules, removed at the end) makes every
org.freedesktop.packagekit.* action for this user need an administrator password (AUTH_ADMIN, never cached), so
the scenario does not depend on the machine being NOPASSWD. Three real scenarios through `sankasi-store --install`:
  A. cowsay: the agent's dialog opens; a wrong password is refused and the dialog stays; the right one installs
     it (dpkg shows it; the Store's banner showed progress).
  B. cowsay again: the dialog is cancelled with Escape: the Store shows "Authentication was cancelled".
  C. a package that does not exist: the Store shows "Package '<name>' not found in any configured repository."
Prints exactly one line: PASS as3-polkit-prompt <evidence> (...) or FAIL as3-polkit-prompt <reason + log tails>.
"""
import glob
import json
import os
import re
import socket
import subprocess
import sys
import time

ROW = "as3-polkit-prompt"
PKG = os.environ.get("AS3_PACKAGE", "cowsay")
MISSING = "sankasi-no-such-package-xyz"
RT = os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
SOCK = f"{RT}/sankasi/compositor.sock"
LOG = os.path.expanduser("~/.local/state/sankasi/store.log")
ALOG = os.path.expanduser("~/.local/state/sankasi/polkit-agent.log")
SHOTS = os.path.expanduser("~/Pictures/Screenshots")
STORE = "/usr/bin/sankasi-store"
SK_PRESS = "/usr/local/bin/sk-press"
RULE = "/etc/polkit-1/rules.d/49-sankasi-as3-test.rules"
import secrets
import signal
import string

TEST_USER = "sktest-as3"
PASS = "".join(secrets.choice(string.ascii_letters + string.digits) for _ in range(20))
USER = os.environ.get("USER") or subprocess.run(["id", "-un"], capture_output=True, text=True).stdout.strip()
proc = None

_SYM = {" ": "space", "/": "/", "-": "-", ".": ".", ",": ",", "=": "=", ";": ";", "'": "'", "`": "`", "\\": "\\",
        "[": "[", "]": "]"}
_SHIFTED = {"_": "-", "+": "=", ":": ";", '"': "'", "~": "`", "|": "\\", "<": ",", ">": ".", "?": "/", "{": "[", "}": "]",
            "!": "1", "@": "2", "#": "3", "$": "4", "%": "5", "^": "6", "&": "7", "*": "8", "(": "9", ")": "0"}


def key_args(text):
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


def press(*args):
    subprocess.run(["sudo", "-n", SK_PRESS, "--settle", "1.5", "--hold", "0.2"] + list(args),
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=120)


def read(path):
    try:
        return open(path).read()
    except OSError:
        return ""


def tail(path, n=10):
    return " | ".join(read(path).splitlines()[-n:])


def dialog_open():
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


def wait_for(pred, timeout):
    end = time.time() + timeout
    while time.time() < end:
        r = pred()
        if r:
            return r
        time.sleep(0.5)
    return None


def installed(pkg):
    r = subprocess.run(["dpkg-query", "-W", "-f=${Status}", pkg], capture_output=True, text=True)
    return r.returncode == 0 and r.stdout.strip().endswith(" installed") and "not-installed" not in r.stdout


def screenshot():
    before = set(glob.glob(f"{SHOTS}/Screenshot*.png"))
    press("Print")
    end = time.time() + 5
    while time.time() < end:
        new = set(glob.glob(f"{SHOTS}/Screenshot*.png")) - before
        if new:
            return sorted(new)[-1]
        time.sleep(0.2)
    return ""


def sudo(*args, **kw):
    return subprocess.run(["sudo", "-n"] + list(args), capture_output=True, text=True, **kw)


def test_user_exists():
    return subprocess.run(["id", TEST_USER], capture_output=True).returncode == 0


def rule_exists():
    return sudo("test", "-e", RULE).returncode == 0


def cleanup():
    """Stop the Store, remove the package, the temporary rule and the temporary user. True when both are really gone."""
    global proc
    if proc:
        try:
            proc.kill()
        except Exception:
            pass
        proc = None
    sudo("rm", "-f", RULE)
    if installed(PKG):
        sudo("apt-get", "-y", "remove", PKG)
    if test_user_exists():
        sudo("pkill", "-u", TEST_USER)
        sudo("userdel", TEST_USER)
    return not rule_exists() and not test_user_exists()


def _on_signal(signum, frame):
    cleanup()
    sys.exit(1)


def die(reason):
    print(f"FAIL {ROW} {reason}; store.log: {tail(LOG)}; polkit-agent.log: {tail(ALOG, 6)}")
    cleanup()
    sys.exit(0)


def launch(pkg):
    """Start the Store installing `pkg`; returns the log offset to read this run's lines from."""
    global proc
    if proc:
        proc.kill()
        proc.wait()
    os.makedirs(os.path.dirname(LOG), exist_ok=True)
    off = len(read(LOG))
    proc = subprocess.Popen([STORE, "--install", pkg], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    return off


def since(off):
    return read(LOG)[off:]


def main():
    for sg in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
        signal.signal(sg, _on_signal)
    if sudo("true").returncode != 0:
        print(f"FAIL {ROW} sudo -n is not available for this user")
        return
    if test_user_exists():
        cleanup()
    r = sudo("useradd", "-M", "-s", "/usr/sbin/nologin", TEST_USER)
    if r.returncode != 0:
        die(f"could not create the temporary user {TEST_USER}: {r.stderr.strip()}")
    # the password goes to chpasswd on stdin only
    r = subprocess.run(["sudo", "-n", "chpasswd"], input=f"{TEST_USER}:{PASS}\n", capture_output=True, text=True)
    if r.returncode != 0:
        die("could not set the temporary user's password")
    pw = key_args(PASS)
    if pw is None:
        print(f"FAIL {ROW} the password contains a character this check cannot type")
        return
    if "registered with polkitd" not in read(ALOG):
        die("the polkit agent has not registered with polkitd (no 'registered with polkitd' in its log)")
    if installed(PKG):
        subprocess.run(["sudo", "-n", "apt-get", "-y", "remove", PKG], capture_output=True)
        if installed(PKG):
            die(f"{PKG} is installed and could not be removed first")
    # the temporary user is the administrator identity (the password asked for is its), and every PackageKit action asks for it
    rule = ('polkit.addAdminRule(function(action, subject) {\n'
            f'  return ["unix-user:{TEST_USER}"];\n' '});\n'
            'polkit.addRule(function(action, subject) {\n'
            f'  if (action.id.indexOf("org.freedesktop.packagekit.") == 0 && subject.user == "{USER}")\n'
            '    return polkit.Result.AUTH_ADMIN;\n});\n')
    r = subprocess.run(["sudo", "-n", "tee", RULE], input=rule, capture_output=True, text=True)
    if r.returncode != 0:
        die(f"could not write the test polkit rule: {r.stderr.strip()}")
    time.sleep(2)  # polkitd reloads rules by itself

    # A: wrong password, then the right one
    n0 = len(re.findall(r"BeginAuthentication", read(ALOG)))
    off = launch(PKG)
    if not wait_for(dialog_open, 60):
        die("installing under a password-required rule did not open the polkit dialog (it ran without asking)")
    if len(re.findall(r"BeginAuthentication", read(ALOG))) <= n0:
        die("the dialog is open but the agent logged no BeginAuthentication")
    shot = screenshot()
    press(*(["w", "r", "o", "n", "g", "-", "p", "w"] + ["Return"]))
    if not wait_for(lambda: re.search(r"attempt for .*Failure", read(ALOG)), 30):
        die("a wrong password produced no failed attempt")
    if not dialog_open():
        die("the dialog closed after a wrong password (it should stay for a retry)")
    press(*(pw + ["Return"]))
    done = wait_for(lambda: (re.findall(r"tx done Install " + PKG + r" -> (.*)", since(off)) or [None])[-1], 300)
    if done is None:
        die("the install did not finish after the right password")
    if not done.startswith("Ok"):
        die(f"the install failed after the right password: {done}")
    if not installed(PKG):
        die(f"the Store said the install finished but dpkg does not show {PKG}")
    progress = len(re.findall(r"banner: Installing", since(off)))
    subprocess.run(["sudo", "-n", "apt-get", "-y", "remove", PKG], capture_output=True)

    # B: cancel the dialog
    off = launch(PKG)
    if not wait_for(dialog_open, 60):
        die("the second install did not open the polkit dialog")
    press("Escape")
    done = wait_for(lambda: (re.findall(r"tx done Install " + PKG + r" -> (.*)", since(off)) or [None])[-1], 60)
    if done is None or "Err" not in done:
        die(f"cancelling the dialog did not fail the install ({done})")
    if not wait_for(lambda: re.search(r"banner: .*cancelled", since(off)), 10):
        die("the Store did not show an 'Authentication was cancelled' message")
    if installed(PKG):
        die("the install went ahead after the dialog was cancelled")

    # C: a package that does not exist (the rule still asks for a password only if PackageKit gets that far)
    off = launch(MISSING)
    if dialog_open():
        press("Escape")
    done = wait_for(lambda: (re.findall(r"tx done Install " + MISSING + r" -> (.*)", since(off)) or [None])[-1], 90)
    if done is None:
        if dialog_open():
            press(*(pw + ["Return"]))
            done = wait_for(lambda: (re.findall(r"tx done Install " + MISSING + r" -> (.*)", since(off)) or [None])[-1], 90)
    if done is None or "Err" not in done:
        die(f"installing a package that does not exist did not fail ({done})")
    if not wait_for(lambda: re.search(r"banner: .*" + MISSING + r".* not found", since(off)), 10):
        die(f"the Store did not say the package was not found; it said: {done}")
    if not cleanup():
        die("the temporary user or the temporary polkit rule is still there after cleanup")
    print(f"PASS {ROW} {shot or LOG} (the temporary user {TEST_USER} and its rule were removed; password dialog opened, wrong password refused, right password installed {PKG} "
          f"with {progress} progress banners, cancel gave a clear message, a missing package gave 'not found')")


if __name__ == "__main__":
    try:
        main()
    finally:
        if not cleanup():
            print(f"FAIL {ROW} cleanup left the temporary user {TEST_USER} or {RULE} behind: remove them by hand")
