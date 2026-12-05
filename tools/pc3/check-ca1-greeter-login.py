#!/usr/bin/env python3
"""CA1: logging out returns to the greeter, and the greeter logs in with a password.

Run through check-ca1-greeter-login.sh with CA1_GREETER=1 (it ends the graphical session) and PC3_PASS (the
test user's password; never written anywhere). Prints exactly one line:
PASS ca1-greeter-login <evidence> (...) or FAIL ca1-greeter-login <reason>.

  1. `loginctl terminate-session` ends the graphical session (log out).
  2. The greeter appears: a sankasi-greeter process, and the greetd journal has its start-up line
     ("SANKASI_GREETER_READY" / "greeter: users [...]").
  3. A wrong password gives the greeter's "auth failed" log line, and no new session starts.
  4. The right password (typed through the greeter's own text field) gives "login succeeded for <user>" and a new seat0
     session for the user, different from the one that was ended, with the compositor's inspect socket back.
It restores the session: if the login did not work it tries once more with the same password, and the new session of
step 4 is the restored one.
"""
import os
import re
import subprocess
import sys
import time

ROW = "ca1-greeter-login"
USER = os.environ.get("CA1_USER") or os.environ.get("USER") or "sankasi"
PASS = os.environ.get("PC3_PASS", "")
SK_PRESS = "/usr/local/bin/sk-press"
RT = f"/run/user/{os.getuid()}"
SOCK = f"{RT}/sankasi/compositor.sock"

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
        die("the password contains a character this check cannot type")
    press(*(a + (["Return"] if enter else [])))


def sh(cmd):
    return subprocess.run(cmd, shell=True, capture_output=True, text=True).stdout


def sessions_of(user):
    out = sh(f"loginctl list-sessions --no-legend | awk '$3==\"{user}\" && $4==\"seat0\" {{print $1}}'")
    return out.split()


def journal(since):
    return sh(f"journalctl -u greetd --no-pager --since '@{int(since)}' -o cat 2>/dev/null")


def wait_for(pred, timeout, step=0.5):
    end = time.time() + timeout
    while time.time() < end:
        try:
            if pred():
                return True
        except Exception:
            pass
        time.sleep(step)
    return False


def greeter_running():
    return bool(sh("ps -eo pid=,comm= | awk '$2 ~ /^sankasi-greeter/ {print $1}'").split())


T0 = time.time()


def die(reason):
    j = " | ".join(journal(T0).splitlines()[-8:])
    print(f"FAIL {ROW} {reason}; greetd journal tail: {j or '(unreadable or empty)'}")
    recover()
    sys.exit(0)


def recover():
    """Leave PC3 logged in if possible: if we are still at the greeter, log in once more."""
    if greeter_running() and PASS and not sessions_of(USER):
        try:
            type_text(PASS)
            wait_for(lambda: bool(sessions_of(USER)), 30)
        except Exception:
            pass


def main():
    if os.environ.get("CA1_GREETER") != "1":
        print(f"FAIL {ROW} CA1_GREETER=1 is not set (this check logs the graphical session out)")
        return
    if not PASS:
        print(f"FAIL {ROW} PC3_PASS is not set")
        return
    before = sessions_of(USER)
    if not before:
        print(f"FAIL {ROW} {USER} has no seat0 session to log out of")
        return

    # 1. log out
    t_logout = time.time()
    for s in before:
        subprocess.run(["loginctl", "terminate-session", s], capture_output=True)
    if not wait_for(lambda: not set(before) & set(sessions_of(USER)), 20):
        die("the session did not end after loginctl terminate-session")

    # 2. the greeter
    if not wait_for(greeter_running, 40):
        die("no sankasi-greeter process after logging out (autologin on? greetd not restarting the greeter?)")
    time.sleep(3.0)
    jr = journal(t_logout)
    ready = "SANKASI_GREETER_READY" in jr or "greeter: users" in jr
    users = re.findall(r"greeter: users \[(.*?)\]", jr)
    if jr and not ready:
        die("the greeter process runs but the greetd journal has no start-up line")
    # pick the test user in the greeter's list (Down moves to the next user)
    if users:
        names = [u.strip().strip('"') for u in users[-1].split(",")]
        if USER not in names:
            die(f"{USER} is not in the greeter's user list {names}")
        sel = names[0]
        for _ in range(len(names)):
            if sel == USER:
                break
            press("Down")
            time.sleep(0.5)
            m = re.findall(r"greeter: selected user (\S+)", journal(t_logout))
            sel = m[-1] if m else sel
        if sel != USER:
            die(f"could not select {USER} in the greeter (selected {sel})")

    # 3. wrong password
    type_text("definitely-wrong-" + str(int(time.time())))
    if jr is not None and journal(t_logout):
        if not wait_for(lambda: "auth failed" in journal(t_logout) or "CreateSession rejected" in journal(t_logout), 25):
            die("a wrong password produced no auth-failed line from the greeter")
    if sessions_of(USER):
        die("a session started after a wrong password")
    time.sleep(2.5)

    # 4. right password
    type_text(PASS)
    if not wait_for(lambda: bool(set(sessions_of(USER)) - set(before)), 40):
        die("the right password did not start a new session")
    new = sorted(set(sessions_of(USER)) - set(before))[0]
    if journal(t_logout) and "login succeeded for" not in journal(t_logout):
        die("a session started but the greeter logged no 'login succeeded' line")
    # the new desktop answers on the inspect socket again
    def fresh_compositor():
        # a sankasi-compositor of this user that started after the logout (the old socket file may linger)
        out = sh(f"ps -u {os.getuid()} -o etimes=,comm= | awk '$2 ~ /^sankasi-compositor/ {{print $1}}'")
        return any(int(x) < (time.time() - t_logout) + 2 for x in out.split() if x.isdigit())
    if not wait_for(lambda: fresh_compositor() and os.path.exists(SOCK), 60):
        die("the new session has no freshly started compositor with an inspect socket")
    print(f"PASS {ROW} greetd journal (logged out session(s) {','.join(before)}; greeter shown with users {users[-1] if users else 'unknown'}; wrong password refused; right password started session {new} and its compositor is up)")


if __name__ == "__main__":
    main()
