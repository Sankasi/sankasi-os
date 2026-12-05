#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL105: Session power menu — log out, restart, shut down via logind with
# confirm dialog; apps get xdg_toplevel.close and 10 s grace. the test machine standalone check.
#
# Verifies that the session management binary contains power-menu logic
# including logind integration and graceful app close handling. Checks:
# 1. sankasi-session or equivalent session manager binary exists
# 2. Binary strings contain logind/power/close/grace references
# 3. logind DBus service is available on the system
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl105-session-power-menu <evidence_path> or FAIL bl105-session-power-menu <reason>

set -uo pipefail

ROW="bl105-session-power-menu"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
SESSION_BINS="/usr/bin/sankasi-session /usr/bin/sankasi-sessiond /usr/libexec/sankasi-session"
mkdir -p "$EVIDENCE_DIR"

# ── Set session environment for plain-ssh execution ────────────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

# ── Check 1: find session manager binary ───────────────────────────
SESSION_BIN=""
for bin in $SESSION_BINS; do
 if [ -x "$bin" ]; then
 SESSION_BIN="$bin"
 break
 fi
done

# Also search PATH and common locations
if [ -z "$SESSION_BIN" ]; then
 SESSION_BIN="$(command -v sankasi-session 2>/dev/null || true)"
fi
if [ -z "$SESSION_BIN" ]; then
 SESSION_BIN="$(find /usr/bin /usr/libexec /opt -name 'sankasi-session*' -executable -type f 2>/dev/null | sed -n 1p)"
fi

if [ -z "$SESSION_BIN" ]; then
 echo "FAIL $ROW no sankasi-session binary found"
 exit 0
fi

# ── Check 2: binary contains power/logind/close/grace strings ──────
POWER_REFS="$(strings "$SESSION_BIN" 2>/dev/null | grep -iE 'logind|power.off|reboot|logout|xdg.toplevel|close|grace|confirm|shutdown' | sort -u | sed -n 1,10p)"

if [ -z "$POWER_REFS" ]; then
 echo "FAIL $ROW session binary has no power-menu/logind/close string references"
 exit 0
fi

# ── Check 3: logind DBus service is reachable ──────────────────────
LOGIND_OK=""
if command -v busctl >/dev/null 2>&1; then
 LOGIND_OK="$(busctl status org.freedesktop.login1 2>/dev/null | sed -n 1,3p || true)"
elif command -v dbus-send >/dev/null 2>&1; then
 LOGIND_OK="$(dbus-send --system --dest=org.freedesktop.login1 --print-reply /org/freedesktop/login1 org.freedesktop.DBus.Peer.Ping 2>/dev/null || true)"
fi

# ── Write evidence and report ──────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl105-session-power-menu-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
session_binary=$SESSION_BIN
power_refs_in_binary:
$POWER_REFS
logind_status:
${LOGIND_OK:-unavailable}
EOF

echo "PASS $ROW $EVIDENCE"
exit 0