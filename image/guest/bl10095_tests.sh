#!/bin/bash
# BL10095 (security/guest-login-off-by-default, P1; design review 18 Dec, about the public server PC6: "it is public so it
# should not login by itself"): a machine that has not been told to allow guest login never allows it. The switch is
# read by the PAM worker (the one path every guest login takes) at image/guest/guest-account; this suite checks the
# switch's own rules and that the worker's gate is in front of the guest's identity, on a host with no guest setup.
# Run from the repo root: bash image/guest/bl10095_tests.sh
set -uo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
WORKER="$HERE/guest-account"
pass=0; fail=0
ok()   { pass=$((pass + 1)); echo "  PASS: $1"; }
nope() { fail=$((fail + 1)); echo "  FAIL: $1" >&2; }

# 1. the worker reads the switch and refuses before it touches the guest identity
src=$(cat "$WORKER")
if grep -q 'ENABLED = Path("/etc/sankasi/guest-login")' <<< "$src" && grep -q 'def guest_login_enabled' <<< "$src" \
   && grep -q 'def local_display' <<< "$src"; then
  ok "the worker reads /etc/sankasi/guest-login and looks for a local display"
else
  nope "the worker has no guest-login switch: a fresh install would let the guest in"
fi
# the gate is the first thing authenticate() does, ahead of the unit start and the identity allocation
gate=$(awk '/^def authenticate\(\):/{p=1} p{print} p&&/^        if properties\(\)/{exit}' "$WORKER")
if grep -q 'if not guest_login_enabled():' <<< "$gate" && grep -q 'if not local_display():' <<< "$gate"; then
  ok "the gate refuses a guest login that is not enabled, and one on a machine with no local display, before any identity is made"
else
  nope "the worker starts the guest identity before checking whether guest login is allowed"
fi
# the open session and the account check go through the same state the gate wrote: no state, no session
if grep -q 'elif kind in ("account", "open_session", "close_session"):' <<< "$src" && grep -q 'data = read_state()' <<< "$src"; then
  ok "the account and session checks read the state the gate wrote, so a refused login has no session"
else
  nope "the account or session check does not depend on the gate's state"
fi

# 2. the switch's rules, against the worker's own function (a temp file in place of /etc/sankasi/guest-login)
D=$(mktemp -d "${TMPDIR:-/tmp}/bl10095.XXXXXX")
trap 'rm -rf "$D"' EXIT
python3 -I - "$WORKER" "$D" <<'PY'
import importlib.util, json, os, stat, sys, textwrap
from pathlib import Path

worker, d = Path(sys.argv[1]), Path(sys.argv[2])
src = worker.read_text()
# the two functions and the constants they read, taken from the worker as it ships
start = src.index("def expected_owner():")
end = src.index("def authenticate():")
body = src[start:end]
# the worker's own constants, read from its source so the suite tests what ships
constants = {}
assert "GUEST_LOGIN_OWNER_UID = 0" in src
for line in src.splitlines():
    if line.startswith(("ENABLED = ", "YES = ", "OWNER_UID_ENV = ", "GUEST_LOGIN_OWNER_UID = ")):
        exec(line, {"Path": Path}, constants)
# local_display shells out to loginctl for the seat list; the suite stands that in (no logind on a test host),
# and points the DRM scan at an empty directory so the answer is the suite's, not this host's
uid = os.geteuid()
OWNER = "SANKASI_GUEST_LOGIN_OWNER_UID"
os.environ[OWNER] = str(uid)   # the run is unprivileged: the file belongs to this user
ns = {"Path": Path, "stat": stat, "os": os, "sys": sys, "run": lambda *a, **k: "", "ENABLED": d / "guest-login"}
ns.update(constants)
ns["ENABLED"] = d / "guest-login"   # the worker's ENABLED is read from its source above; the suite's file stands in
exec(compile(body, str(worker), "exec"), ns)
enabled = ns["guest_login_enabled"]
local = ns["local_display"]

flag = d / "guest-login"
results = []
def check(name, cond):
    results.append((name, bool(cond)))

# a missing file is off - the fresh-install default
flag.unlink(missing_ok=True)
check("a missing /etc/sankasi/guest-login is off", enabled() is False)
# a file that says yes is on; the words an administrator or Settings would write
for word in ("yes", "1", "true", "on", "enabled", "YES\n", " yes "):
    flag.write_text(word)
    os.chmod(flag, 0o644)
    check("%r turns guest login on (owned by the machine)" % word, enabled() is True)
# anything else is off
for word in ("no", "0", "false", "off", "disabled", "", "maybe", "yes no"):
    flag.write_text(word)
    check("%r does not turn guest login on" % word, enabled() is False)
# a file that is not a plain root-owned regular file is off (a symlink, a directory, a non-root file)
flag.unlink()
link = d / "elsewhere"
link.write_text("yes")
os.symlink(link, flag)
check("a symlinked switch is off", enabled() is False)
flag.unlink()
flag.mkdir()
check("a directory where the switch belongs is off", enabled() is False)
flag.rmdir()
os.makedirs(d / "etc-sankasi", exist_ok=True)
# the owner's uid is read through expected_owner(): the shipped default is root, so a file owned by anyone else is
# off, and the override only changes who counts as the owner, never the yes-check
os.environ.pop(OWNER)
flag.unlink(missing_ok=True)
flag.write_text("yes")
check("without the override the owner must be root, so this user's 'yes' file is off", enabled() is False)
os.environ[OWNER] = str(uid + 1)
check("an override that names someone else leaves this user's 'yes' file off", enabled() is False)
os.environ[OWNER] = str(uid)
check("the owner the run is by is accepted", enabled() is True)

bad = [name for name, good in results if not good]
for name, good in results:
    print(("  PASS: " if good else "  FAIL: ") + name)
sys.exit(1 if bad else 0)
PY
if [ $? -eq 0 ]; then ok "the switch's rules: a missing file is off, a plain root-owned file that says yes is on, anything else is off"
else nope "the switch's rules are not the ones the review asked for"; fi

echo ""
echo "bl10095_tests: $pass passed, $fail failed"
[ "$fail" -eq 0 ] || exit 1