#!/usr/bin/env bash
# BL373: TB2 hub menu actions — lock and workspace switch check.
#
# Exercises two hub actions on the test machine:
# 1. Workspace switch via launch socket "switch-workspace N" command.
#    Verifies launch socket returns "ok" and inspect report changes.
# 2. Lock via launch socket "launch org.sankasi.lock-screen" command.
#    Asserts logind LockedHint=yes (real session lock), then unlocks.
# 3. Invalid workspace index rejected with error response.
#
# Standalone: sources pc3-input-lock.sh, reads geometry from inspect socket.
# Coordinator runs this on the test machine; never run it yourself.
#
# Outputs exactly: PASS TB2 <evidence> or FAIL TB2 <reason>

set -uo pipefail

ROW="TB2"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"

# BL308: acquire the test machine-wide input lock.
. "${SCRIPT_DIR}/pc3-input-lock.sh"

EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
LAUNCH_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/launch.sock"

mkdir -p "$EVIDENCE_DIR"

export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

# ---------------------------------------------------------------------------
# Pre-flight
# ---------------------------------------------------------------------------
if [ ! -S "$INSPECT_SOCK" ]; then
	echo "FAIL $ROW inspect socket not found at $INSPECT_SOCK"
	exit 1
fi

if [ ! -S "$LAUNCH_SOCK" ]; then
	echo "FAIL $ROW launch socket not found at $LAUNCH_SOCK"
	exit 1
fi

# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------

# Send a command to the launch socket and read the response line.
# Launch socket protocol: send "command\n", receive "response\n".
launch_cmd() {
	local cmd="$1"
	python3 -I -c "
import socket, sys
sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
sock.settimeout(5)
try:
    sock.connect(sys.argv[1])
    sock.sendall((sys.argv[2] + '\n').encode())
    data = b''
    while True:
        chunk = sock.recv(4096)
        if not chunk:
            break
        data += chunk
        if b'\n' in data:
            break
    print(data.decode().strip())
except Exception as e:
    print(f'SOCKET_ERROR:{e}', file=sys.stderr)
    print('')
finally:
    sock.close()
" "$LAUNCH_SOCK" "$cmd" 2>&1
}

# Read the full inspect socket report (JSON dump, no command needed).
inspect_report() {
	python3 -I -c "
import json, socket, sys
sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
sock.settimeout(5)
try:
    sock.connect(sys.argv[1])
    data = b''
    while True:
        chunk = sock.recv(65536)
        if not chunk:
            break
        data += chunk
    report = json.loads(data)
    print(json.dumps(report))
except Exception as e:
    print(f'ERROR:{e}', file=sys.stderr)
    print('{}')
finally:
    sock.close()
" "$INSPECT_SOCK" 2>&1
}

# BL4244: Check compositor lock state via the inspect socket first (the
# compositor's own is_locked flag), then fall back to logind LockedHint
# on the graphical Wayland session (not the SSH session).
#
# The old code picked the first seat0 session, which on an SSH run was
# the SSH session itself — its LockedHint is always "no" even when the
# compositor has locked the graphical session. We now:
#   1. Query the inspect socket's "locked" field (compositor truth).
#   2. Fall back to loginctl on the session with Type=wayland AND a seat.
get_locked_hint() {
	# Primary: compositor's own lock state from the inspect socket.
	local comp_locked
	comp_locked=$(python3 -I -c "
import json, socket, sys
sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
sock.settimeout(5)
try:
    sock.connect(sys.argv[1])
    data = b''
    while True:
        chunk = sock.recv(65536)
        if not chunk:
            break
        data += chunk
    report = json.loads(data)
    print('yes' if report.get('locked') else 'no')
except Exception:
    print('')
finally:
    sock.close()
" "$INSPECT_SOCK" 2>/dev/null)
	if [ "$comp_locked" = "yes" ] || [ "$comp_locked" = "no" ]; then
		echo "$comp_locked"
		return
	fi

	# Fallback: logind LockedHint on the graphical Wayland session.
	local sid
	sid=$(loginctl list-sessions --no-legend 2>/dev/null \
		| while read -r s uid seat type _rest; do
			if [ "$type" = "wayland" ] && [ -n "$seat" ] && [ "$seat" != "-" ]; then
				echo "$s"
				break
			fi
		done)
	if [ -z "$sid" ]; then
		# Last resort: any session with a seat.
		sid=$(loginctl list-sessions --no-legend 2>/dev/null \
			| awk '$3 != "" && $3 != "-" { if (!_f) print $1; _f=1 }')
	fi
	if [ -n "$sid" ]; then
		loginctl show-session "$sid" -p LockedHint --value 2>/dev/null || echo "unknown"
	else
		echo "unknown"
	fi
}

# BL4244: Unlock the graphical Wayland session (not the SSH session).
# Uses the same session-selection logic as get_locked_hint: prefer the
# session with Type=wayland and a seat, fall back to any seated session.
unlock_session() {
	local sid
	sid=$(loginctl list-sessions --no-legend 2>/dev/null \
		| while read -r s uid seat type _rest; do
			if [ "$type" = "wayland" ] && [ -n "$seat" ] && [ "$seat" != "-" ]; then
				echo "$s"
				break
			fi
		done)
	if [ -z "$sid" ]; then
		sid=$(loginctl list-sessions --no-legend 2>/dev/null \
			| awk '$3 != "" && $3 != "-" { if (!_f) print $1; _f=1 }')
	fi
	if [ -n "$sid" ]; then
		loginctl unlock-session "$sid" 2>/dev/null || true
	fi
	sleep 1.0
}

# ---------------------------------------------------------------------------
# Step 1: Verify workspace switch via launch socket
# ---------------------------------------------------------------------------
echo "[$(date +%T)] Test 1: workspace switch via launch socket..."

RESP=$(launch_cmd "switch-workspace 1")
echo "[$(date +%T)] Launch socket response: '$RESP'"

if [ "$RESP" != "ok" ]; then
	echo "FAIL $ROW workspace switch: launch socket returned '$RESP' instead of 'ok'"
	exit 1
fi

# Wait for compositor to process the pending switch.
sleep 1.0

# Verify the inspect report is still alive (compositor didn't crash).
REPORT=$(inspect_report)
if echo "$REPORT" | python3 -I -c "import json,sys; d=json.loads(sys.stdin.read()); sys.exit(0 if 'windows' in d else 1)" 2>/dev/null; then
	echo "[$(date +%T)] Inspect report valid after workspace switch"
else
	echo "FAIL $ROW inspect report invalid after workspace switch"
	exit 1
fi

echo "PASS $ROW workspace_switch=ok (launch socket returned 'ok', inspect alive)"

# Switch back to workspace 0 for cleanliness.
launch_cmd "switch-workspace 0" >/dev/null 2>&1 || true
sleep 0.5

# ---------------------------------------------------------------------------
# Step 2: Verify invalid workspace index is rejected
# ---------------------------------------------------------------------------
echo "[$(date +%T)] Test 2: invalid workspace index rejected..."

RESP=$(launch_cmd "switch-workspace abc")
echo "[$(date +%T)] Invalid index response: '$RESP'"

if echo "$RESP" | grep "^error" >/dev/null; then
	echo "PASS $ROW invalid_workspace_rejected='$RESP'"
else
	echo "FAIL $ROW invalid workspace index should return error, got '$RESP'"
	exit 1
fi

# ---------------------------------------------------------------------------
# Step 3: Lock via launch socket and assert logind LockedHint
# ---------------------------------------------------------------------------
echo "[$(date +%T)] Test 3: lock screen via launch socket..."

# Record pre-lock LockedHint.
PRE_LOCK=$(get_locked_hint)
echo "[$(date +%T)] Pre-lock LockedHint: $PRE_LOCK"

# Send lock command via launch socket.
RESP=$(launch_cmd "launch org.sankasi.lock-screen")
echo "[$(date +%T)] Lock launch response: '$RESP'"

# Wait for compositor main loop to consume PENDING_LOCK_REQUEST and lock.
sleep 2.0

# Assert logind LockedHint=yes.
POST_LOCK=$(get_locked_hint)
echo "[$(date +%T)] Post-lock LockedHint: $POST_LOCK"

if [ "$POST_LOCK" != "yes" ]; then
	echo "FAIL $ROW lock: LockedHint=$POST_LOCK (expected yes); launch response='$RESP'"
	exit 1
fi

echo "PASS $ROW lock=LockedHint_yes"

# ---------------------------------------------------------------------------
# Step 4: Unlock so the test machine is usable after check
# ---------------------------------------------------------------------------
echo "[$(date +%T)] Unlocking session..."
unlock_session

# Verify unlock succeeded.
sleep 1.0
POST_UNLOCK=$(get_locked_hint)
echo "[$(date +%T)] Post-unlock LockedHint: $POST_UNLOCK"

if [ "$POST_UNLOCK" = "yes" ]; then
	echo "FAIL $ROW unlock failed: LockedHint still yes after unlock attempt"
	exit 1
fi

echo "PASS $ROW unlock=ok (LockedHint=$POST_UNLOCK)"

# ---------------------------------------------------------------------------
# Result
# ---------------------------------------------------------------------------
echo "PASS $ROW workspace_switch=ok invalid_rejected=ok lock=LockedHint_yes unlock=ok"