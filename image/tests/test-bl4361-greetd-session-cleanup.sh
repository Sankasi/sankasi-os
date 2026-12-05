#!/usr/bin/env bash
# BL4361: a greetd unit restart (ExecStartPre) or the package postinst must end
# the stale greeter logind session and its sankasi-compositor before the new
# greeter starts, else the old compositor keeps DRM master and the new one
# fails SETCRTC. This test drives the shipped helper with stubbed loginctl and
# pkill, and checks the deb wiring (helper shipped, ExecStartPre, postinst call).
set -uo pipefail
FAIL=0
ok() { echo "  PASS: $1"; }
bad() { echo "  FAIL: $1" >&2; FAIL=$((FAIL+1)); }
WS=$(cd "$(dirname "$0")/../.." && pwd)
CLEANUP="$WS/image/libexec/sankasi-greetd-session-cleanup"
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT

[ -x "$CLEANUP" ] && ok "helper is executable" || bad "helper missing or not executable"
SANKASI_GREETER_CLEANUP_TEST=1 . "$CLEANUP"
type terminate_stale_greeter_sessions >/dev/null 2>&1 \
	&& ok "helper sources cleanly in test mode" || bad "helper did not define the function"

mkdir -p "$T/bin"
cat > "$T/bin/loginctl" <<'EOF'
#!/bin/sh
LOG="${SANKASI_GREETER_CLEANUP_T:?}"
CASE="$SANKASI_GREETER_CLEANUP_STUB"
if [ "$1" = terminate-session ]; then
  echo "$2" >> "$LOG/terminated"
  exit 0
fi
if [ "$1" = show-session ]; then
  case "$2" in
    1) echo greeter ;;
    *) echo user ;;
  esac
  exit 0
fi
N=$(cat "$LOG/terminated" 2>/dev/null | wc -l)
if [ "$CASE" = linger ]; then
  echo "1 greeter"
  echo "2 user"
elif [ "$N" -ge 1 ]; then
  exit 0
else
  echo "1 greeter"
  echo "2 user"
fi
EOF
cat > "$T/bin/pkill" <<'EOF'
#!/bin/sh
echo "$*" >> "${SANKASI_GREETER_CLEANUP_T:?}/pkilled"
exit 0
EOF
chmod +x "$T/bin"/*
run() { PATH="$T/bin:$PATH" SANKASI_GREETER_CLEANUP_T="$T" SANKASI_GREETER_CLEANUP_STUB="$1" terminate_stale_greeter_sessions; }

run normal
[ "$(cat "$T/terminated" 2>/dev/null | wc -l)" = 1 ] && grep -q '^1$' "$T/terminated" 2>/dev/null \
	&& ok "the greeter-class session is terminated" || bad "greeter session not terminated"
grep -q '^2$' "$T/terminated" 2>/dev/null && bad "the user session was terminated" || ok "user sessions untouched"
[ -f "$T/pkilled" ] && bad "pkill used although sessions ended cleanly" || ok "no pkill when sessions end cleanly"

rm -f "$T/terminated" "$T/pkilled"
run linger
grep -q 'sankasi-compositor' "$T/pkilled" 2>/dev/null \
	&& ok "lingering sessions: the compositor is killed as a last resort" || bad "lingering sessions: no compositor kill"
[ "$(cat "$T/terminated" 2>/dev/null | wc -l)" = 1 ] \
	&& ok "logind terminate is still tried before pkill" || bad "terminate not attempted"

# packaging wiring: the deb ships the helper, the unit calls it, the postinst calls it before restarting
for f in image/build-deb.sh image/build-unified-deb.sh; do
	grep -q 'libexec/sankasi-greetd-session-cleanup' "$WS/$f" \
		&& ok "$f installs the helper" || bad "$f does not install the helper"
	done
grep -q 'ExecStartPre=/usr/libexec/sankasi/sankasi-greetd-session-cleanup' "$WS/image/systemd-dropin/greetd.service" \
	&& ok "greetd.service has the ExecStartPre" || bad "greetd.service lacks the ExecStartPre"
grep -B2 'systemctl try-restart greetd.service' "$WS/image/build-deb.sh" | grep -q 'sankasi-greetd-session-cleanup' \
	&& ok "postinst (build-deb) runs the cleanup before try-restart" || bad "postinst (build-deb) ordering wrong"
grep -B2 'systemctl try-restart greetd.service' "$WS/image/build-unified-deb.sh" | grep -q 'sankasi-greetd-session-cleanup' \
	&& ok "postinst (unified) runs the cleanup before try-restart" || bad "postinst (unified) ordering wrong"

exit $FAIL
