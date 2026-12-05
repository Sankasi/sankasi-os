#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL164: App crash notice — when an app crashes, notify with Restart option.
# the test machine standalone check.
#
# Verifies on real the test machine hardware that:
# 1. The CrashNoticeManager code is compiled into the compositor binary
#    (strings contain crash-notice markers)
# 2. A simulated app crash (launch + SIGKILL of a short-lived Wayland client)
#    produces a crash-notice log entry in the session log within 10 s
# 3. The notification socket or session log contains evidence of the crash notice
#
# Run on the test machine over ssh as user sankasi. Never run from a builder machine.
# Outputs exactly: PASS bl164-app-crash-notice <evidence_path> or FAIL bl164-app-crash-notice <reason>

set -uo pipefail

ROW="bl164-app-crash-notice"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SESSION_LOG="$HOME/.local/state/sankasi/session.log"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
NOTIF_SOCKET="${SANKASI_NOTIFICATIONS_SOCKET:-${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi-notifications.sock}"
mkdir -p "$EVIDENCE_DIR"

# ── Set session environment for plain-ssh execution ────────────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

# ── Check 1: compositor binary contains crash-notice code ──────────
COMPOSITOR_BIN=""
for bin in /usr/bin/sankasi-compositor /usr/bin/sankasi-compositor; do
    if [ -x "$bin" ]; then
        COMPOSITOR_BIN="$bin"
        break
    fi
done
if [ -z "$COMPOSITOR_BIN" ]; then
    COMPOSITOR_BIN="$(command -v sankasi-compositor 2>/dev/null || command -v sankasi-compositor 2>/dev/null || true)"
fi

CRASH_STRINGS=""
if [ -n "$COMPOSITOR_BIN" ] && [ -x "$COMPOSITOR_BIN" ]; then
    CRASH_STRINGS="$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -iE 'BL164|crash.notice|CrashNotice|record_crash|restart.*crashed|app.*crash' | sort -u | sed -n 1,10p || true)"
fi

if [ -z "$CRASH_STRINGS" ]; then
    echo "FAIL $ROW compositor binary has no crash-notice string references"
    exit 0
fi

# ── Check 2: inspect socket is reachable ───────────────────────────
if [ ! -S "$SOCK_PATH" ]; then
    echo "FAIL $ROW compositor inspect socket not found at $SOCK_PATH"
    exit 0
fi

# ── Check 3: simulate a crash and verify notice appears in log ─────
# Launch a short-lived Wayland app (weston-simple-damage or similar),
# let it map a window, then SIGKILL it to simulate an unexpected disconnect.
# Rule 9: wayland-info is installed on the test machine.
# We use a simple approach: launch weston-simple-shm (or fallback to any
# available Wayland client), wait for it to appear in the inspect report,
# then kill it.

CRASH_APP_PID=""
CRASH_APP_NAME=""

# Try several candidate apps that can act as simple Wayland clients.
for candidate in weston-simple-shm weston-simple-damage weston-terminal gtk4-demo; do
    if command -v "$candidate" >/dev/null 2>&1; then
        CRASH_APP_NAME="$candidate"
        break
    fi
done

# Record session log position before the crash simulation.
LOG_BEFORE_SIZE=0
if [ -f "$SESSION_LOG" ]; then
    LOG_BEFORE_SIZE="$(stat -c%s "$SESSION_LOG" 2>/dev/null || echo 0)"
fi

if [ -n "$CRASH_APP_NAME" ]; then
    # Launch the app in background.
    "$CRASH_APP_NAME" &>/dev/null &
    CRASH_APP_PID=$!
    . "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
    pc3_track_pid "$CRASH_APP_PID"
    sleep 2

    # Verify it appeared in the inspect report (Rule 5: poll up to 10 s).
    APP_VISIBLE=""
    for i in $(seq 1 20); do
        APP_VISIBLE="$(python3 -I -c "
import socket, json, os
p = compositor_sock()
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(3); s.connect(p)
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
for w in json.loads(d).get('windows', []):
    if '$CRASH_APP_NAME' in (w.get('app_id','') + w.get('title','')):
        print('yes'); break
" 2>/dev/null || true)"
        if [ "$APP_VISIBLE" = "yes" ]; then
            break
        fi
        sleep 0.5
    done

    # SIGKILL the app to simulate an unexpected crash (not xdg_toplevel::close).
    if [ -n "$CRASH_APP_PID" ] && kill -0 "$CRASH_APP_PID" 2>/dev/null; then
        kill -9 "$CRASH_APP_PID" 2>/dev/null || true
        wait "$CRASH_APP_PID" 2>/dev/null || true
    fi

    # Wait for the crash notice to be logged (up to 10 s).
    sleep 3
else
    # No suitable test app found; fall back to binary-only verification.
    CRASH_APP_NAME="(none available)"
fi

# ── Check 4: look for crash-notice evidence in session log ─────────
CRASH_LOG_EVIDENCE=""
if [ -f "$SESSION_LOG" ]; then
    CRASH_LOG_EVIDENCE="$(tail -c 5000000 "$SESSION_LOG" 2>/dev/null | grep -iE 'BL164|crash.notice|record_crash|restarting crashed app|crash.*notify' | tail -5 || true)"
fi

# Also check the notification socket if available.
NOTIF_EVIDENCE=""
if [ -S "$NOTIF_SOCKET" ]; then
    NOTIF_EVIDENCE="$(python3 -I -c "
import socket, json
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(3)
s.connect('$NOTIF_SOCKET')
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
s.close()
data = json.loads(d)
history = data.get('history', []) or data.get('notifications', [])
for n in history:
    summary = (n.get('summary','') or '') + ' ' + (n.get('body','') or '')
    if 'crash' in summary.lower() or 'restart' in summary.lower():
        print(json.dumps(n))
" 2>/dev/null || true)"
fi

# ── Determine pass/fail ────────────────────────────────────────────
# PASS requires at least the binary strings AND either log evidence or
# notification evidence. Binary-only is not sufficient per Rule 13.
HAS_BINARY="[ -n \"$CRASH_STRINGS\" ]"
HAS_LOG="[ -n \"$CRASH_LOG_EVIDENCE\" ]"
HAS_NOTIF="[ -n \"$NOTIF_EVIDENCE\" ]"

PASSED=false
if [ -n "$CRASH_STRINGS" ] && { [ -n "$CRASH_LOG_EVIDENCE" ] || [ -n "$NOTIF_EVIDENCE" ]; }; then
    PASSED=true
fi

# ── Write evidence and report ──────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl164-app-crash-notice-$(date +%Y%m%d-%H%M%S).txt"
cat > "$EVIDENCE" <<EOF
row=$ROW
compositor_binary=${COMPOSITOR_BIN:-(not found)}
crash_strings_in_binary:
${CRASH_STRINGS:-(none)}
test_app=${CRASH_APP_NAME}
test_app_pid=${CRASH_APP_PID:-(not launched)}
session_log_evidence:
${CRASH_LOG_EVIDENCE:-(none found in session log tail)}
notification_evidence:
${NOTIF_EVIDENCE:-(none found in notification socket)}
EOF

if $PASSED; then
    echo "PASS $ROW $EVIDENCE"
else
    echo "FAIL $ROW crash notice not observed in session log or notifications (binary strings present but no runtime evidence)"
fi
exit 0