#!/usr/bin/env bash
# The notification daemon is reachable on the session bus: a D-Bus activation file names the right bus name and binary, the
# session starts and supervises it, and both .deb builds install the binary and the activation file.
set -euo pipefail
R="$(cd "$(dirname "$0")/../.." && pwd)"
SVC="$R/apps/notifications/org.freedesktop.Notifications.service"
fail() { echo "FAIL: $*" >&2; exit 1; }
grep -qx 'Name=org.freedesktop.Notifications' "$SVC" || fail "activation file does not name org.freedesktop.Notifications"
grep -qx 'Exec=/usr/bin/sankasi-notifications' "$SVC" || fail "activation file does not exec /usr/bin/sankasi-notifications"
grep -q '^\[D-BUS Service\]' "$SVC" || fail "activation file has no [D-BUS Service] header"
grep -q '/usr/bin/sankasi-notifications' "$R/image/start-session.sh" || fail "start-session.sh does not start the daemon"
grep -q 'while kill -0 "\$COMPOSITOR_PID"' "$R/image/start-session.sh" || fail "no supervisor loop"
for b in build-deb.sh build-unified-deb.sh; do
  grep -q 'org.freedesktop.Notifications.service' "$R/image/$b" || fail "$b does not install the activation file"
  grep -q 'sankasi-notifications' "$R/image/$b" || fail "$b does not install the binary"
done
grep -q 'dbus-1/services/org.freedesktop.Notifications.service' "$R/image/test-unified-deb-contents.sh" || fail "unified deb contents test does not require the activation file"
sh -n "$R/image/start-session.sh" || fail "start-session.sh has a syntax error"
echo "PASS notifications-service"
# packaging order (e4769811 copied into $STG/usr/share/applications before it existed and broke build-deb.sh): in each build
# script, every `cp ... "$STG/<dir>/"` must come after a `mkdir -p` of that directory since the staging dir was (re)created.
python3 -I - "$R/image/build-deb.sh" "$R/image/build-unified-deb.sh" <<'PY' || fail "a cp targets a staging directory before it is created"
import re, sys
bad = 0
for path in sys.argv[1:]:
    known = set()
    src = open(path).read().replace("\\\n", " ")  # join continuation lines
    for n, line in enumerate(src.split("\n"), 1):
        s = line.strip()
        if re.match(r'STG=|rm -rf "\$STG"', s):
            known = set()
        if s.startswith("mkdir -p") or "mkdir -p" in s.split("&&")[0]:
            known |= set(re.findall(r'"?\$STG/([^"\s]+)"?', s))
        m = re.match(r'(?:cp|install)\b.*"\$STG/([^"]+)/"\s*$', s)
        if m and m.group(1) not in known and not any(k == m.group(1) or k.startswith(m.group(1) + "/") for k in known):
            print(f"{path}:{n}: cp into $STG/{m.group(1)}/ before its mkdir -p")
            bad = 1
sys.exit(bad)
PY
echo "PASS notifications-service-packaging-order"
