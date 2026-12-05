#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL412: After BL410: tools/pc3/check-ctrl-c-survives.sh opens the Terminal and
# Files, presses Ctrl+C, Ctrl+Shift+C and Ctrl+Alt+F2/F7, and asserts the same
# compositor PID and session are still there (standalone, pc3-input-lock.sh,
# PASS/FAIL + evidence); the coordinator runs it.
#
# Verifies that keyboard shortcuts don't crash the compositor or kill the session:
# 1. Record compositor PID before test sequence
# 2. Launch Terminal and Files apps
# 3. Send Ctrl+C, Ctrl+Shift+C, Ctrl+Alt+F2, Ctrl+Alt+F7 via sk-press
# 4. Verify compositor PID unchanged after all key sequences
# 5. Verify session is still active (Wayland socket exists)
#
# This check validates compositor resilience to keyboard input rather than
# verifying specific shortcut effects.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl412-ctrl-c-survives <evidence_path>
# or: FAIL bl412-ctrl-c-survives <reason>

set -uo pipefail

ROW="bl412-ctrl-c-survives"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
TERMINAL_BIN="/usr/bin/sankasi-terminal"
FILES_BIN="/usr/bin/sankasi-files"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""

# ── Set Wayland session environment ────────────────────────────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
	echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
	exit 0
fi

# ── Check 1: Record compositor PID before test ─────────────────────
COMPOSITOR_PID_BEFORE=""
if command -v pgrep >/dev/null 2>&1; then
	COMPOSITOR_PID_BEFORE=$(pgrep -f 'sankasi-compositor' | sed -n 1p || true)
fi
if [ -z "$COMPOSITOR_PID_BEFORE" ]; then
	# Try alternative: find compositor process by binary name
	COMPOSITOR_PID_BEFORE=$(ps aux 2>/dev/null | grep '[c]iyora-compositor' | awk '{print $2}' | sed -n 1p || true)
fi
if [ -z "$COMPOSITOR_PID_BEFORE" ]; then
	ERRORS="${ERRORS}could not determine compositor PID before test\n"
fi

# ── Check 2: Launch Terminal app ───────────────────────────────────
TERMINAL_LAUNCHED="no"
TERMINAL_PID=""
if [ -x "$TERMINAL_BIN" ] || command -v sankasi-terminal >/dev/null 2>&1; then
	setsid "$TERMINAL_BIN" </dev/null >/tmp/bl412-terminal.log 2>&1 &
	TERMINAL_PID=$!
	. "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
	pc3_track_pid "$TERMINAL_PID"
	TERMINAL_LAUNCHED="yes"
	sleep 2.0
fi

# ── Check 3: Launch Files app ──────────────────────────────────────
FILES_LAUNCHED="no"
FILES_PID=""
if [ -x "$FILES_BIN" ] || command -v sankasi-files >/dev/null 2>&1; then
	setsid "$FILES_BIN" </dev/null >/tmp/bl412-files.log 2>&1 &
	FILES_PID=$!
	pc3_track_pid "$FILES_PID"
	FILES_LAUNCHED="yes"
	sleep 2.0
fi

# ── Check 4: Send key sequences ────────────────────────────────────
KEYS_SENT=0
TOTAL_KEYS=4

# Helper to send key via sk-press if available
send_key() {
	local key="$1"
	if command -v sk-press >/dev/null 2>&1; then
		timeout 5 sk-press "$key" 2>/dev/null && return 0
	fi
	return 1
}

# Ctrl+C
if send_key "Ctrl+c"; then
	KEYS_SENT=$((KEYS_SENT + 1))
fi
sleep 0.5

# Ctrl+Shift+C
if send_key "Ctrl+Shift+c"; then
	KEYS_SENT=$((KEYS_SENT + 1))
fi
sleep 0.5

# Ctrl+Alt+F2
if send_key "Ctrl+Alt+F2"; then
	KEYS_SENT=$((KEYS_SENT + 1))
fi
sleep 1.0

# Ctrl+Alt+F7 (return from potential VT switch)
if send_key "Ctrl+Alt+F7"; then
	KEYS_SENT=$((KEYS_SENT + 1))
fi
sleep 1.0

# ── Check 5: Verify compositor PID unchanged ───────────────────────
COMPOSITOR_PID_AFTER=""
if command -v pgrep >/dev/null 2>&1; then
	COMPOSITOR_PID_AFTER=$(pgrep -f 'sankasi-compositor' | sed -n 1p || true)
fi
if [ -z "$COMPOSITOR_PID_AFTER" ]; then
	COMPOSITOR_PID_AFTER=$(ps aux 2>/dev/null | grep '[c]iyora-compositor' | awk '{print $2}' | sed -n 1p || true)
fi

PID_UNCHANGED="no"
if [ -n "$COMPOSITOR_PID_BEFORE" ] && [ -n "$COMPOSITOR_PID_AFTER" ]; then
	if [ "$COMPOSITOR_PID_BEFORE" = "$COMPOSITOR_PID_AFTER" ]; then
		PID_UNCHANGED="yes"
	fi
fi

# ── Check 6: Verify session still active ───────────────────────────
SESSION_ACTIVE="no"
if [ -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
	SESSION_ACTIVE="yes"
fi

# Also verify inspect socket still responds
INSPECT_ALIVE="no"
if [ -S "$INSPECT_SOCK" ]; then
	INSPECT_TEST=$(timeout 3 python3 -I -c "
import socket
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(10)
try:
	s.connect('$INSPECT_SOCK')
	d = b''
	while True:
		c = s.recv(4096)
		if not c: break
		d += c
	print('yes' if len(d) > 10 else 'no')
except:
	print('no')
" 2>/dev/null || echo "no")
	if [ "$INSPECT_TEST" = "yes" ]; then
		INSPECT_ALIVE="yes"
	fi
fi

# ── Cleanup launched apps ──────────────────────────────────────────
[ -n "$TERMINAL_PID" ] && kill "$TERMINAL_PID" 2>/dev/null || true
[ -n "$FILES_PID" ] && kill "$FILES_PID" 2>/dev/null || true
wait 2>/dev/null || true

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl412-ctrl-c-survives-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "compositor_pid_before=${COMPOSITOR_PID_BEFORE:-unknown}"
	echo "compositor_pid_after=${COMPOSITOR_PID_AFTER:-unknown}"
	echo "pid_unchanged=$PID_UNCHANGED"
	echo ""
	echo "Apps launched:"
	echo " terminal_launched=$TERMINAL_LAUNCHED"
	echo " files_launched=$FILES_LAUNCHED"
	echo ""
	echo "Key sequences:"
	echo " keys_sent=$KEYS_SENT of $TOTAL_KEYS"
	echo ""
	echo "Session state:"
	echo " session_active=$SESSION_ACTIVE"
	echo " inspect_alive=$INSPECT_ALIVE"
	echo " wayland_socket=${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}"
	echo " inspect_socket=$INSPECT_SOCK"
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

# Fail if compositor PID changed (crash/restart)
if [ -n "$COMPOSITOR_PID_BEFORE" ] && [ -n "$COMPOSITOR_PID_AFTER" ] && [ "$PID_UNCHANGED" != "yes" ]; then
	echo "FAIL $ROW compositor PID changed from $COMPOSITOR_PID_BEFORE to $COMPOSITOR_PID_AFTER (crash or restart during key sequence)"
	exit 0
fi

# Fail if session no longer active
if [ "$SESSION_ACTIVE" != "yes" ]; then
	echo "FAIL $ROW Wayland session no longer active after key sequence"
	exit 0
fi

# Fail if inspect socket dead
if [ "$INSPECT_ALIVE" != "yes" ]; then
	echo "FAIL $ROW inspect socket not responding after key sequence"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"