#!/usr/bin/env bash
# BL410: Ctrl+C in Terminal must not kill the session.
#
# The compositor puts its VT in KD_GRAPHICS with keyboard mode K_OFF and
# start-session.sh detaches from the controlling tty (setsid, stdin
# </dev/null), so Ctrl+C no longer becomes SIGINT for the whole session.
# This check launches Terminal, sends Ctrl+c, waits briefly, then asserts
# the compositor process is still alive and the session log shows no
# SIGINT / "Bus killed by signal 2" after the keypress.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl410-ctrl-c-survives <evidence_path>
# or:              FAIL bl410-ctrl-c-survives <reason>

set -euo pipefail

ROW="bl410-ctrl-c-survives"
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"

SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SESSION_LOG="$HOME/.local/state/sankasi/session.log"
mkdir -p "$EVIDENCE_DIR"

export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
    echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
    exit 0
fi

if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 0
fi

# Record compositor PID before the test.
COMP_PID_BEFORE=$(pidof sankasi-compositor || true)
if [ -z "$COMP_PID_BEFORE" ]; then
    echo "FAIL $ROW compositor not running before test"
    exit 0
fi

# Record session log size before sending Ctrl+c so we can inspect only new lines.
LOG_SIZE_BEFORE=0
if [ -f "$SESSION_LOG" ]; then
    LOG_SIZE_BEFORE=$(stat -c%s "$SESSION_LOG" 2>/dev/null || echo 0)
fi

# Launch Terminal via the bar appicon.
. "${SCRIPT_DIR}/bar-layout.sh"
TERM_X=$(bx appicon)
# Click the first appicon (Terminal is typically pinned first); if not,
# fall back to launching directly.
sudo -n "$SK_PRESS" click "$TERM_X" 56 2>/dev/null || true
sleep 2.0

# Verify a Terminal window appeared via the inspect socket.
TERM_WIN=$(python3 -I -c "
import socket, json, os
p = compositor_sock()
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(5); s.connect(p)
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
for w in json.loads(d).get('windows', []):
    if 'terminal' in (w.get('app_id') or '').lower() or 'terminal' in (w.get('title') or '').lower():
        print(w['app_id']); break
" 2>/dev/null || true)

if [ -z "$TERM_WIN" ]; then
    # Fallback: launch terminal directly.
    sankasi-terminal &
    TERM_PID=$!
    . "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
    pc3_track_pid "$TERM_PID"
    sleep 2.0
    if ! kill -0 "$TERM_PID" 2>/dev/null; then
        echo "FAIL $ROW could not launch Terminal"
        exit 0
    fi
fi

# Focus the Terminal window (click centre of work area).
. "${SCRIPT_DIR}/work-area.sh"
CX=$((OUT_W / 2))
CY=$((WORK_Y + WORK_H / 2))
sudo -n "$SK_PRESS" click "$CX" "$CY" 2>/dev/null || true
sleep 0.5

# Send Ctrl+c to the focused Terminal.
sudo -n "$SK_PRESS" Ctrl+c 2>/dev/null || {
    echo "FAIL $ROW sk-press Ctrl+c failed"
    exit 0
}

# Wait for any potential session teardown.
sleep 2.0

# ── Assertions ────────────────────────────────────────────────────────

# 1. Compositor process must still be alive with the same PID.
COMP_PID_AFTER=$(pidof sankasi-compositor || true)
if [ -z "$COMP_PID_AFTER" ]; then
    echo "FAIL $ROW compositor exited after Ctrl+c (was PID $COMP_PID_BEFORE)"
    exit 0
fi
if [ "$COMP_PID_AFTER" != "$COMP_PID_BEFORE" ]; then
    echo "FAIL $ROW compositor restarted (PID $COMP_PID_BEFORE -> $COMP_PID_AFTER)"
    exit 0
fi

# 2. Session log must not contain SIGINT / "signal 2" / "Bus killed" after our keypress.
VIOLATION=""
if [ -f "$SESSION_LOG" ]; then
    VIOLATION=$(tail -c +"$((LOG_SIZE_BEFORE + 1))" "$SESSION_LOG" 2>/dev/null \
        | grep -iE 'signal 2|SIGINT|Bus killed|greetd.*agreety' | sed -n 1p || true)
fi
if [ -n "$VIOLATION" ]; then
    EVIDENCE="$EVIDENCE_DIR/bl410-sigint-after-ctrl-c.log"
    tail -c 50000 "$SESSION_LOG" > "$EVIDENCE" 2>/dev/null || true
    echo "FAIL $ROW session log shows SIGINT after Ctrl+c: $VIOLATION ($EVIDENCE)"
    exit 0
fi

# 3. greetd must still be running (session did not fall back to login).
if ! pgrep -x greetd >/dev/null 2>&1; then
    echo "FAIL $ROW greetd not running after Ctrl+c (session may have ended)"
    exit 0
fi

# Save evidence: tail of session log showing no SIGINT around the test.
EVIDENCE="$EVIDENCE_DIR/bl410-ctrl-c-survives.log"
{
    echo "# BL410 evidence: compositor PID $COMP_PID_BEFORE survived Ctrl+c"
    echo "# Session log excerpt (last 2000 bytes after test):"
    tail -c +"$((LOG_SIZE_BEFORE + 1))" "$SESSION_LOG" 2>/dev/null | tail -c 2000
} > "$EVIDENCE" 2>/dev/null || true

echo "PASS $ROW $EVIDENCE"