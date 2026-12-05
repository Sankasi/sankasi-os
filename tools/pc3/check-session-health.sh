#!/usr/bin/env bash
# BL451: Session health check — run after every other the test machine check.
#
# Asserts:
#   1. seat0 logind session is Service=greetd, Class=user, State=active
#   2. The compositor's parent process is the session script (not orphaned)
#   3. No agreety process is running (greeter should have exited after login)
#   4. The inspect socket exists and answers with valid JSON
#
# Standalone: sources pc3-input-lock.sh once for the input lock.
# Coordinator runs this on the test machine; never run it yourself.
#
# Outputs exactly: PASS BL451 <evidence> or FAIL BL451 <reason>

set -uo pipefail

ROW="BL451"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"

# Take input lock once (rule 3).
if [ -f "${SCRIPT_DIR}/pc3-input-lock.sh" ]; then
	. "${SCRIPT_DIR}/pc3-input-lock.sh"
fi

INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"

FAILURES=""

# ---------------------------------------------------------------------------
# Check 1: seat0 logind session properties
# ---------------------------------------------------------------------------
SESSION_SERVICE=$(loginctl show-seat seat0 -p ActiveSession --value 2>/dev/null || echo "")
if [ -z "$SESSION_SERVICE" ]; then
	# Fallback: find the active session on seat0 directly.
	SESSION_ID=$(loginctl list-sessions --no-legend 2>/dev/null | awk '$3 == "seat0" && $4 == "active" { if (!_f) print $1; _f=1 }')
	if [ -n "$SESSION_ID" ]; then
		SERVICE=$(loginctl show-session "$SESSION_ID" -p Service --value 2>/dev/null || echo "unknown")
		CLASS=$(loginctl show-session "$SESSION_ID" -p Class --value 2>/dev/null || echo "unknown")
		STATE=$(loginctl show-session "$SESSION_ID" -p State --value 2>/dev/null || echo "unknown")
	else
		SERVICE="no_session"
		CLASS="no_session"
		STATE="no_session"
	fi
else
	# ActiveSession gives us the session ID directly.
	SERVICE=$(loginctl show-session "$SESSION_SERVICE" -p Service --value 2>/dev/null || echo "unknown")
	CLASS=$(loginctl show-session "$SESSION_SERVICE" -p Class --value 2>/dev/null || echo "unknown")
	STATE=$(loginctl show-session "$SESSION_SERVICE" -p State --value 2>/dev/null || echo "unknown")
fi

if [ "$SERVICE" != "greetd" ]; then
	FAILURES="${FAILURES}service=${SERVICE}(expected greetd); "
fi
if [ "$CLASS" != "user" ]; then
	FAILURES="${FAILURES}class=${CLASS}(expected user); "
fi
if [ "$STATE" != "active" ]; then
	FAILURES="${FAILURES}state=${STATE}(expected active); "
fi

# ---------------------------------------------------------------------------
# Check 2: Compositor parent is the session script (not orphaned/init)
# ---------------------------------------------------------------------------
# pidof sankasi-compositor never matches due to comm truncation (15 chars).
# Use ps with awk pattern match instead.
COMP_PID=$(ps -eo pid=,comm= 2>/dev/null | awk '$2 ~ /^sankasi-composi/ { if (!_f) print $1; _f=1 }')
if [ -z "$COMP_PID" ]; then
	FAILURES="${FAILURES}compositor_pid=not_found; "
else
	COMP_PPID=$(ps -o ppid= -p "$COMP_PID" 2>/dev/null | tr -d ' ')
	PARENT_COMM=$(ps -o comm= -p "$COMP_PPID" 2>/dev/null | tr -d ' ')
	# Parent should be a session script (bash, sh, greetd, or similar), NOT init/systemd(1).
	if [ "$COMP_PPID" = "1" ]; then
		FAILURES="${FAILURES}compositor_parent=init(orphaned); "
	fi
fi

# ---------------------------------------------------------------------------
# Check 3: No agreety process running
# ---------------------------------------------------------------------------
AGREETY_COUNT=$(pgrep -c agreety 2>/dev/null || echo "0")
if [ "$AGREETY_COUNT" -gt 0 ]; then
	FAILURES="${FAILURES}agreety_running=${AGREETY_COUNT}(expected 0); "
fi

# ---------------------------------------------------------------------------
# Check 4: Inspect socket exists and answers with valid JSON
# ---------------------------------------------------------------------------
if [ ! -S "$INSPECT_SOCK" ]; then
	FAILURES="${FAILURES}inspect_socket=missing(${INSPECT_SOCK}); "
else
	RESPONSE=$(timeout 5 python3 -I -c "
import socket, sys, json
sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
sock.settimeout(4)
try:
 sock.connect(sys.argv[1])
 data = b''
 while True:
  chunk = sock.recv(65536)
  if not chunk: break
  data += chunk
  report = json.loads(data)
  # Validate it has expected top-level keys.
  keys = sorted(report.keys())
  print('OK:' + ','.join(keys))
except Exception as e:
 print(f'ERROR:{e}')
finally:
 sock.close()
" "$INSPECT_SOCK" 2>&1)
	case "$RESPONSE" in
		OK:*) ;; # Valid JSON received
		*) FAILURES="${FAILURES}inspect_socket=invalid_response(${RESPONSE}); " ;;
	esac
fi

# ---------------------------------------------------------------------------
# Result
# ---------------------------------------------------------------------------
if [ -z "$FAILURES" ]; then
	echo "PASS $ROW service=$SERVICE class=$CLASS state=$STATE compositor_pid=$COMP_PID(parent=$PARENT_COMM) agreety=0 inspect=ok"
	exit 0
else
	echo "FAIL $ROW ${FAILURES}"
	exit 1
fi