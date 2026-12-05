#!/usr/bin/env bash
# BL412: Ctrl+C survival check — after BL410 fix, verify the session survives
# Ctrl+C, Ctrl+Shift+C, and VT switch keys (Ctrl+Alt+F2/F7).
#
# Opens Terminal and Files, records baseline state (compositor PID, logind
# session leader/state, compositor parent PID), then sends each key combo via
# sk-press. After each, asserts:
#   1. Same compositor PID still running
#   2. Inspect socket still responds
#   3. Seat0 logind session with Service=greetd stays State=active with same Leader
#   4. Compositor's parent is still the session script (not PPID 1 / reparented)
#   5. No agreety/greeter process appeared (session didn't fall back to console login)
#
# Standalone: sources pc3-input-lock.sh, uses sk-press --settle 0.5, reads
# geometry from inspect socket. Coordinator runs this on the test machine; never run it
# yourself.
#
# Outputs one line per combo: PASS <combo> or FAIL <combo> <reason>
# Final line: PASS CTRL-C ... or FAIL CTRL-C ...

set -uo pipefail

ROW="CTRL-C"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"

# BL308: acquire the test machine-wide input lock.
. "${SCRIPT_DIR}/pc3-input-lock.sh"

SK_PRESS="/usr/local/bin/sk-press"
SCREENSHOT_DIR="$HOME/Pictures/Screenshots"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"

mkdir -p "$SCREENSHOT_DIR" "$EVIDENCE_DIR"

export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

# ---------------------------------------------------------------------------
# Pre-flight
# ---------------------------------------------------------------------------
if [ ! -x "$SK_PRESS" ]; then
	echo "FAIL $ROW sk-press not found at $SK_PRESS"
	exit 1
fi

if [ ! -S "$INSPECT_SOCK" ]; then
	echo "FAIL $ROW inspect socket not found at $INSPECT_SOCK"
	exit 1
fi

# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------

latest_screenshot() {
	local result=""
	while IFS= read -r line; do
		result="${line#* }"
		break
	done < <(find "$SCREENSHOT_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)
	echo "$result"
}

take_screenshot() {
	timeout --signal=KILL 10 "$SK_PRESS" --settle 0.5 Print >/dev/null 2>&1 || true
	sleep 1.5
	latest_screenshot
}

# Get the compositor PID. comm is cut to 15 chars ("sankasi-composi"),
# so pidof sankasi-compositor never matches (the test machine 25 Nov).
get_compositor_pid() {
	ps -eo pid=,comm= | awk '$2 ~ /^sankasi-composi/ { if (!_f) print $1; _f=1 }'
}

# Get the compositor's parent PID. Returns empty if compositor not found.
get_compositor_ppid() {
	local cpid
	cpid=$(get_compositor_pid)
	if [ -z "$cpid" ]; then
		echo ""
		return
	fi
	ps -o ppid= -p "$cpid" 2>/dev/null | tr -d ' '
}

# Check if inspect socket responds with valid JSON.
inspect_alive() {
	timeout 3 python3 -I -c "
import json, socket, sys
sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
sock.settimeout(2)
try:
    sock.connect(sys.argv[1])
    data = b''
    while True:
        chunk = sock.recv(65536)
        if not chunk:
            break
        data += chunk
    report = json.loads(data)
    if 'windows' in report or 'output' in report:
        print('ALIVE')
    else:
        print('INVALID_JSON')
except Exception as e:
    print(f'DEAD:{e}')
finally:
    sock.close()
" "$INSPECT_SOCK" 2>&1
}

# Query logind for the seat0 graphical session (Service=greetd).
# Returns "LEADER STATE" (e.g. "1234 active") or "NONE" / "ERROR:...".
get_logind_session() {
	loginctl list-sessions --no-legend 2>/dev/null | while read -r sid _uid _user _seat _rest; do
		# Only care about seat0 sessions
		if [ "$_seat" != "seat0" ]; then
			continue
		fi
		svc=$(loginctl show-session "$sid" -p Service --value 2>/dev/null || echo "")
		if [ "$svc" = "greetd" ]; then
			leader=$(loginctl show-session "$sid" -p Leader --value 2>/dev/null || echo "")
			state=$(loginctl show-session "$sid" -p State --value 2>/dev/null || echo "")
			echo "$leader $state"
			return 0
		fi
	done
	echo "NONE"
}

# Check whether any agreety or greeter process is running.
# Returns "NONE" if clean, or the matching process line(s) if found.
check_agreety() {
	local matches
	matches=$(ps -eo pid=,comm=,args= 2>/dev/null | grep -iE 'agreety|sankasi-greeter' | grep -v grep || true)
	if [ -z "$matches" ]; then
		echo "NONE"
	else
		echo "$matches"
	fi
}

send_key_combo() {
	local combo="$1"
	timeout --signal=KILL 10 "$SK_PRESS" --settle 0.5 "$combo" >/dev/null 2>&1 || true
	sleep 1.5
}

# ---------------------------------------------------------------------------
# Step 1: Record baseline state
# ---------------------------------------------------------------------------
BASELINE_PID=$(get_compositor_pid)
if [ -z "$BASELINE_PID" ]; then
	echo "FAIL $ROW compositor not running before test"
	exit 1
fi

BASELINE_PPID=$(get_compositor_ppid)
if [ -z "$BASELINE_PPID" ]; then
	echo "FAIL $ROW could not determine compositor parent PID"
	exit 1
fi

BASELINE_INSPECT=$(inspect_alive)
if [ "$BASELINE_INSPECT" != "ALIVE" ]; then
	echo "FAIL $ROW inspect socket not responding before test ($BASELINE_INSPECT)"
	exit 1
fi

BASELINE_LOGIND=$(get_logind_session)
case "$BASELINE_LOGIND" in
	NONE)
		echo "FAIL $ROW no greetd session found on seat0 before test"
		exit 1
		;;
esac
read -r BASELINE_LEADER BASELINE_STATE <<< "$BASELINE_LOGIND"
if [ "$BASELINE_STATE" != "active" ]; then
	echo "FAIL $ROW seat0 greetd session not active before test (state=$BASELINE_STATE)"
	exit 1
fi

BASELINE_AGREETY=$(check_agreety)
if [ "$BASELINE_AGREETY" != "NONE" ]; then
	echo "FAIL $ROW agreety/greeter already running before test: $BASELINE_AGREETY"
	exit 1
fi

echo "[$(date +%T)] Baseline: compositor PID=$BASELINE_PID PPID=$BASELINE_PPID"
echo "[$(date +%T)] Baseline: logind leader=$BASELINE_LEADER state=$BASELINE_STATE"
echo "[$(date +%T)] Baseline: agreety=$BASELINE_AGREETY"

# ---------------------------------------------------------------------------
# Step 2: Launch Terminal and Files so there are active apps to receive keys
# ---------------------------------------------------------------------------
sankasi-terminal &>/dev/null &
TERM_PID=$!
. "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
pc3_track_pid "$TERM_PID"
sleep 2.0

sankasi-files &>/dev/null &
FILES_PID=$!
pc3_track_pid "$FILES_PID"
sleep 2.0

if ! kill -0 "$TERM_PID" 2>/dev/null; then
	echo "FAIL $ROW sankasi-terminal did not start"
	kill "$FILES_PID" 2>/dev/null || true
	exit 1
fi
if ! kill -0 "$FILES_PID" 2>/dev/null; then
	echo "FAIL $ROW sankasi-files did not start"
	kill "$TERM_PID" 2>/dev/null || true
	exit 1
fi

echo "[$(date +%T)] Apps launched: terminal=$TERM_PID files=$FILES_PID"

# ---------------------------------------------------------------------------
# Step 3: Test each key combo
# ---------------------------------------------------------------------------
PASS_COUNT=0
TOTAL=4
declare -a COMBOS=("ctrl+c" "ctrl+shift+c" "ctrl+alt+f2" "ctrl+alt+f7")
declare -a RESULTS=()

for combo in "${COMBOS[@]}"; do
	echo "[$(date +%T)] Testing $combo..."

	send_key_combo "$combo"

	# For VT switch combos (F2/F7), wait for potential VT switch back.
	if [[ "$combo" == *"f2"* ]] || [[ "$combo" == *"f7"* ]]; then
		sleep 2.0
	fi

	FAIL_REASON=""

	# Check 1: compositor PID survived.
	CURRENT_PID=$(get_compositor_pid)
	if [ "$CURRENT_PID" != "$BASELINE_PID" ]; then
		if [ -z "$CURRENT_PID" ]; then
			FAIL_REASON="compositor died (PID $BASELINE_PID gone)"
		else
			FAIL_REASON="compositor PID changed ($BASELINE_PID → $CURRENT_PID)"
		fi
	fi

	# Check 2: inspect socket still responds.
	if [ -z "$FAIL_REASON" ]; then
		CURRENT_INSPECT=$(inspect_alive)
		if [ "$CURRENT_INSPECT" != "ALIVE" ]; then
			FAIL_REASON="inspect socket dead ($CURRENT_INSPECT)"
		fi
	fi

	# Check 3: logind seat0 greetd session still active with same leader.
	if [ -z "$FAIL_REASON" ]; then
		CURRENT_LOGIND=$(get_logind_session)
		case "$CURRENT_LOGIND" in
			NONE)
				FAIL_REASON="logind seat0 greetd session gone"
				;;
			*)
				read -r CUR_LEADER CUR_STATE <<< "$CURRENT_LOGIND"
				if [ "$CUR_LEADER" != "$BASELINE_LEADER" ]; then
					FAIL_REASON="logind leader changed ($BASELINE_LEADER → $CUR_LEADER)"
				elif [ "$CUR_STATE" != "active" ]; then
					FAIL_REASON="logind session state=$CUR_STATE (expected active)"
				fi
				;;
		esac
	fi

	# Check 4: compositor parent is still the session script (not reparented to PID 1).
	if [ -z "$FAIL_REASON" ]; then
		CURRENT_PPID=$(get_compositor_ppid)
		if [ "$CURRENT_PPID" = "1" ]; then
			FAIL_REASON="compositor reparented to init (PPID=1, session script died)"
		elif [ -n "$CURRENT_PPID" ] && [ "$CURRENT_PPID" != "$BASELINE_PPID" ]; then
			FAIL_REASON="compositor PPID changed ($BASELINE_PPID → $CURRENT_PPID)"
		fi
	fi

	# Check 5: no agreety/greeter process appeared.
	if [ -z "$FAIL_REASON" ]; then
		CURRENT_AGREETY=$(check_agreety)
		if [ "$CURRENT_AGREETY" != "NONE" ]; then
			FAIL_REASON="agreety/greeter appeared: $(echo "$CURRENT_AGREETY" | sed -n 1p)"
		fi
	fi

	if [ -n "$FAIL_REASON" ]; then
		RESULTS+=("FAIL $combo $FAIL_REASON")
	else
		SHOT=$(take_screenshot)
		if [ -n "$SHOT" ] && [ -f "$SHOT" ]; then
			EVIDENCE_NAME="ctrl-c-${combo//+/-}.png"
			cp "$SHOT" "$EVIDENCE_DIR/$EVIDENCE_NAME" 2>/dev/null || true
			RESULTS+=("PASS $combo pid=$CURRENT_PID evidence=$EVIDENCE_DIR/$EVIDENCE_NAME")
		else
			RESULTS+=("PASS $combo pid=$CURRENT_PID (no screenshot)")
		fi
		PASS_COUNT=$((PASS_COUNT + 1))
	fi
done

# ---------------------------------------------------------------------------
# Step 4: Clean up apps
# ---------------------------------------------------------------------------
kill "$TERM_PID" "$FILES_PID" 2>/dev/null || true
wait "$TERM_PID" "$FILES_PID" 2>/dev/null || true

# ---------------------------------------------------------------------------
# Step 5: Print results
# ---------------------------------------------------------------------------
echo ""
echo "┌─────────────────────┬──────────────────────────────────────────┐"
echo "│ Combo               │ Result                                   │"
echo "├─────────────────────┼──────────────────────────────────────────┤"
for i in "${!COMBOS[@]}"; do
	printf "│ %-19s │ %-40s │\n" "${COMBOS[$i]}" "${RESULTS[$i]}"
done
echo "└─────────────────────┴──────────────────────────────────────────┘"
echo ""

if [ "$PASS_COUNT" -eq "$TOTAL" ]; then
	echo "PASS $ROW all $TOTAL combos survived (compositor PID=$BASELINE_PID, logind leader=$BASELINE_LEADER)"
	exit 0
else
	echo "FAIL $ROW $((TOTAL - PASS_COUNT))/$TOTAL combos failed"
	exit 1
fi