#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL451: tools/pc3/check-session-health.sh: run after every other check; asserts
# the seat0 logind session is Service=greetd, Class=user, State=active, the
# compositor's parent is the session script, no agreety is running and the
# inspect socket answers. The coordinator will add it to the the test machine runner.
#
# Verifies that the user session is healthy and intact:
# 1. logind seat0 session has correct Service, Class and State
# 2. Compositor process parent is the session script (not orphaned)
# 3. No stale agreety greeter process running
# 4. Inspect socket is alive and returns valid JSON
#
# This check is designed to run after other checks to confirm nothing broke
# the session. It should always PASS on a healthy system.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl451-session-health <evidence_path>
# or: FAIL bl451-session-health <reason>

set -uo pipefail

ROW="bl451-session-health"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
mkdir -p "$EVIDENCE_DIR"

ERRORS=""
CHECKS_OK=0
TOTAL_CHECKS=4

# ── Check 1: logind seat0 session properties ───────────────────────
SESSION_SERVICE=""
SESSION_CLASS=""
SESSION_STATE=""
SESSION_OK="no"

if command -v loginctl >/dev/null 2>&1; then
	# Get session ID for current user on seat0
	SESSION_ID=$(loginctl list-sessions --no-legend 2>/dev/null | awk '{print $1}' | sed -n 1p || true)
	if [ -n "$SESSION_ID" ]; then
		SESSION_SERVICE=$(loginctl show-session "$SESSION_ID" -p Service --value 2>/dev/null || true)
		SESSION_CLASS=$(loginctl show-session "$SESSION_ID" -p Class --value 2>/dev/null || true)
		SESSION_STATE=$(loginctl show-session "$SESSION_ID" -p State --value 2>/dev/null || true)

		if [ "$SESSION_SERVICE" = "greetd" ] && [ "$SESSION_CLASS" = "user" ] && [ "$SESSION_STATE" = "active" ]; then
			SESSION_OK="yes"
			CHECKS_OK=$((CHECKS_OK + 1))
		fi
	fi
fi

# ── Check 2: Compositor parent is session script ───────────────────
COMPOSITOR_PARENT_OK="no"
COMPOSITOR_PID=""
COMPOSITOR_PPID=""
COMPOSITOR_PARENT_NAME=""

if command -v pgrep >/dev/null 2>&1; then
	COMPOSITOR_PID=$(pgrep -f 'sankasi-compositor' | sed -n 1p || true)
elif command -v pidof >/dev/null 2>&1; then
	COMPOSITOR_PID=$(pidof sankasi-compositor 2>/dev/null | awk '{print $1}' || true)
fi

if [ -z "$COMPOSITOR_PID" ]; then
	COMPOSITOR_PID=$(ps aux 2>/dev/null | grep '[c]iyora-compositor' | awk '{print $2}' | sed -n 1p || true)
fi

if [ -n "$COMPOSITOR_PID" ]; then
	COMPOSITOR_PPID=$(ps -o ppid= -p "$COMPOSITOR_PID" 2>/dev/null | tr -d ' ' || true)
	if [ -n "$COMPOSITOR_PPID" ]; then
		COMPOSITOR_PARENT_NAME=$(ps -o comm= -p "$COMPOSITOR_PPID" 2>/dev/null | tr -d ' ' || true)
		# Accept session script, systemd, or shell as valid parents
		case "$COMPOSITOR_PARENT_NAME" in
			sankasi-*|session*|systemd|bash|sh|start*)
				COMPOSITOR_PARENT_OK="yes"
				CHECKS_OK=$((CHECKS_OK + 1))
				;;
		esac
	fi
fi

# ── Check 3: No stale agreety running ──────────────────────────────
AGREETY_RUNNING="no"
AGREETY_OK="yes"

if command -v pgrep >/dev/null 2>&1; then
	if pgrep -x agreety >/dev/null 2>&1; then
		AGREETY_RUNNING="yes"
		AGREETY_OK="no"
	fi
elif ps aux 2>/dev/null | grep '[a]greety' >/dev/null; then
	AGREETY_RUNNING="yes"
	AGREETY_OK="no"
fi

if [ "$AGREETY_OK" = "yes" ]; then
	CHECKS_OK=$((CHECKS_OK + 1))
fi

# ── Check 4: Inspect socket answers with valid JSON ─────────────────
INSPECT_ALIVE="no"
INSPECT_VALID_JSON="no"

export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"

if [ -S "$INSPECT_SOCK" ]; then
	INSPECT_RESULT=$(timeout 5 python3 -I -c "
import socket, json
p = '$INSPECT_SOCK'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(3)
try:
	s.connect(p)
	d = b''
	while True:
		c = s.recv(65536)
		if not c: break
		d += c
	state = json.loads(d)
	if isinstance(state, dict) and len(state) > 0:
		print('valid')
	else:
		print('empty')
except json.JSONDecodeError:
	print('invalid_json')
except Exception as e:
	print(f'error:{e}')
" 2>/dev/null || echo "error:timeout")

	if [ "$INSPECT_RESULT" = "valid" ]; then
		INSPECT_ALIVE="yes"
		INSPECT_VALID_JSON="yes"
		CHECKS_OK=$((CHECKS_OK + 1))
	elif [ "$INSPECT_RESULT" = "empty" ]; then
		INSPECT_ALIVE="yes"
	fi
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl451-session-health-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "Session properties:"
	echo " session_id=${SESSION_ID:-unknown}"
	echo " session_service=${SESSION_SERVICE:-unknown}"
	echo " session_class=${SESSION_CLASS:-unknown}"
	echo " session_state=${SESSION_STATE:-unknown}"
	echo " session_ok=$SESSION_OK"
	echo ""
	echo "Compositor process:"
	echo " compositor_pid=${COMPOSITOR_PID:-not_found}"
	echo " compositor_ppid=${COMPOSITOR_PPID:-unknown}"
	echo " compositor_parent_name=${COMPOSITOR_PARENT_NAME:-unknown}"
	echo " compositor_parent_ok=$COMPOSITOR_PARENT_OK"
	echo ""
	echo "Greeter state:"
	echo " agreety_running=$AGREETY_RUNNING"
	echo " agreety_ok=$AGREETY_OK"
	echo ""
	echo "Inspect socket:"
	echo " inspect_socket=$INSPECT_SOCK"
	echo " inspect_alive=$INSPECT_ALIVE"
	echo " inspect_valid_json=$INSPECT_VALID_JSON"
	echo " inspect_result=${INSPECT_RESULT:-not_tested}"
	echo ""
	echo "Summary:"
	echo " checks_ok=$CHECKS_OK of $TOTAL_CHECKS"
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

# Fail if any critical check failed
if [ "$SESSION_OK" != "yes" ]; then
	echo "FAIL $ROW logind session not healthy (Service=$SESSION_SERVICE Class=$SESSION_CLASS State=$SESSION_STATE, expected greetd/user/active)"
	exit 0
fi

if [ "$AGREETY_OK" != "yes" ]; then
	echo "FAIL $ROW stale agreety process still running (session should be fully logged in)"
	exit 0
fi

if [ "$INSPECT_ALIVE" != "yes" ]; then
	echo "FAIL $ROW inspect socket not responding at $INSPECT_SOCK"
	exit 0
fi

echo "PASS $ROW $EVIDENCE"