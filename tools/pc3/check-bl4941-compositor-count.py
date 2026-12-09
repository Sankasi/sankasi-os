#!/usr/bin/env python3
"""BL4941 (P0, PC4 flicker): after a greetd login, EXACTLY ONE sankasi-compositor.

Run through check-bl4941-compositor-count.sh with BL4941_GREETER=1 and PC3_PASS
(the test user's password; never written anywhere). Reuses the CA1 login machinery:
log the graphical session out (loginctl terminate-session), the greeter appears,
type the password through the greeter's own text field, the user session starts.
Then, for SETTLE seconds (default 300), poll every 5 s:
  - exactly one `sankasi-compositor` process (pgrep -x)
  - it belongs to the test user, not _greetd (the greeter's must be gone; a
    surviving one has PPID 1 — that is the orphan this row fixes)
  - the user compositor's inspect socket answers (the session is healthy)
Prints exactly one line: PASS bl4941-compositor-count <evidence> (...) or
FAIL bl4941-compositor-count <reason>.
"""
import os
import subprocess
import sys
import time

# reuse CA1's greeter-driving helpers verbatim (press, type_text, sessions_of,
# wait_for, journal, sh): import it as a module path, not a package
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import importlib.util

_spec = importlib.util.spec_from_file_location(
    "ca1_mod", os.path.join(os.path.dirname(os.path.abspath(__file__)), "check-ca1-greeter-login.py"))
ca1_mod = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(ca1_mod)

ROW = "bl4941-compositor-count"
SETTLE = int(os.environ.get("BL4941_SETTLE", "300"))


def sh(cmd):
    return subprocess.run(cmd, shell=True, capture_output=True, text=True).stdout


def compositors():
    out = sh("ps -o user=,ppid=,pid= -C sankasi-compositor --no-headers 2>/dev/null")
    rows = []
    for line in out.splitlines():
        parts = line.split()
        if len(parts) >= 3:
            rows.append({"user": parts[0], "ppid": int(parts[1]), "pid": int(parts[2])})
    return rows


def fail(reason):
    print(f"FAIL {ROW} {reason}")
    sys.exit(0)


def main():
    user = ca1_mod.USER
    before = ca1_mod.sessions_of(user)
    if not before:
        fail("no seat0 session for the test user before the logout (is PC3 logged in?)")
    ca1_mod.sh(f"loginctl terminate-session {before[0]}")

    # the greeter appears: a sankasi-greeter process within 30 s
    if not ca1_mod.wait_for(lambda: sh("pgrep -x sankasi-greeter").strip(), 30):
        fail("the greeter did not appear within 30 s of the logout")

    # log in through the greeter with the password (CA1 machinery: type + Return)
    ca1_mod.type_text(ca1_mod.PASS)
    new = None
    end = time.time() + 60
    while time.time() < end:
        new = [s for s in ca1_mod.sessions_of(user) if s not in before]
        if new:
            break
        time.sleep(1)
    if not new:
        fail("no new seat0 session 60 s after typing the password (login did not happen)")

    # the settle window: exactly one compositor, the user's, every sample
    evid = os.path.expanduser("~/.local/state/sankasi/evidence")
    os.makedirs(evid, exist_ok=True)
    path = os.path.join(evid, f"bl4941-{time.strftime('%Y%m%d-%H%M%S')}.txt")
    bad = None
    with open(path, "w") as f:
        deadline = time.time() + SETTLE
        while time.time() < deadline:
            rows = compositors()
            f.write(time.strftime('%H:%M:%S ') + repr(rows) + "\n")
            f.flush()
            if len(rows) != 1:
                bad = f"{len(rows)} sankasi-compositor processes during the settle window: {rows}"
                break
            if rows[0]["user"] != user:
                bad = f"the only compositor runs as {rows[0]['user']}, not {user}: {rows}"
                break
            if rows[0]["ppid"] == 1:
                bad = f"the compositor is an orphan (PPID 1): {rows}"
                break
            if not sh(f"test -S {ca1_mod.SOCK} && echo ok").strip():
                bad = "the user compositor's inspect socket is gone"
                break
            time.sleep(5)
    if bad:
        fail(f"{bad} (evidence: {path})")

    print(f"PASS {ROW} {path} one compositor as {user} for {SETTLE}s after a greetd login")


if __name__ == "__main__":
    main()
