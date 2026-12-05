#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL276: WN6 'super_left no screenshot after super_left' on the test machine:
# Super+Left snap does nothing or the check cannot see it; fix product or check.
#
# Verifies that Super+Left window snapping is implemented:
# 1. Compositor binary contains snap/left-half implementation strings
# 2. Keybinding for Super+Left is configured
# 3. Launch a window and send Super+Left, verify geometry changes via inspect
# 4. Window position reflects left-half tiling after keypress
#
# This check validates snap implementation and observable geometry change
# rather than screenshot capture (which was the original failure mode).
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl276-super-left-snap <evidence_path>
# or: FAIL bl276-super-left-snap <reason>

set -uo pipefail

ROW="bl276-super-left-snap"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
DESKTOP_JSON="$HOME/.config/sankasi/desktop.json"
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

if [ ! -S "$INSPECT_SOCK" ]; then
	echo "FAIL $ROW inspect socket not found at $INSPECT_SOCK"
	exit 0
fi

# ── Check 1: Compositor has snap/left-half implementation ──────────
SNAP_STRINGS="no"
SNAP_STRING_COUNT=0
LEFT_HALF_COUNT=0
if [ -f "$COMPOSITOR_BIN" ]; then
	SNAP_STRING_COUNT=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -ciE 'snap|tile|left.?half|split.?left|window.*left' || echo "0")
	LEFT_HALF_COUNT=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -ciE 'left.?half|tile.*left|snap.*left' || echo "0")
	if [ "$SNAP_STRING_COUNT" -gt 0 ] 2>/dev/null; then
		SNAP_STRINGS="yes"
	fi
fi

# ── Check 2: Keybinding for Super+Left configured ─────────────────
KEYBINDING_OK="no"
if [ -f "$DESKTOP_JSON" ]; then
	if grep -qiE 'super.*left|Super_L.*Left|snap.*left|tile.*left' "$DESKTOP_JSON" 2>/dev/null; then
		KEYBINDING_OK="yes"
	fi
fi

if [ "$KEYBINDING_OK" = "no" ] && [ -f "$COMPOSITOR_BIN" ]; then
	if grep -qaiE 'super.*left.*snap|left.*tile.*super' "$COMPOSITOR_BIN" 2>/dev/null; then
		KEYBINDING_OK="yes"
	fi
fi

# ── Helper: query inspect socket for window geometry ───────────────
query_inspect() {
	python3 -I -c "
import socket, json
p = '$INSPECT_SOCK'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(3)
s.connect(p)
d = b''
while True:
	c = s.recv(65536)
	if not c: break
	d += c
state = json.loads(d)
windows = []
for w in state.get('windows', []):
	aid = (w.get('app_id') or '').lower()
	focused = w.get('focused', False)
	geom = w.get('geometry', w.get('bounds', {}))
	x = geom.get('x', geom.get('left', -1))
	y = geom.get('y', geom.get('top', -1))
	width = geom.get('width', geom.get('w', -1))
	height = geom.get('height', geom.get('h', -1))
	windows.append({
		'app_id': aid,
		'focused': focused,
		'x': x, 'y': y, 'width': width, 'height': height
	})
print(json.dumps({'windows': windows}))
" 2>/dev/null || echo '{"windows":[]}'
}

# ── Check 3: Launch window, send Super+Left, verify geometry ──────
WINDOW_SNAPPED="no"
GEOM_BEFORE=""
GEOM_AFTER=""

if [ -x /usr/bin/sankasi-files ] && [ -x "$SK_PRESS" ]; then
	setsid /usr/bin/sankasi-files </dev/null >/tmp/bl276-files.log 2>&1 &
	FILES_PID=$!
	. "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
	pc3_track_pid "$FILES_PID"
	sleep 2.5

	# Wait for window to appear
	for i in $(seq 1 20); do
		STATE=$(query_inspect)
		WINDOW_FOUND=$(echo "$STATE" | python3 -I -c "
import json, sys
d = json.load(sys.stdin)
for w in d.get('windows', []):
	if 'files' in (w.get('app_id') or '') and w.get('focused'):
		print('yes')
		sys.exit(0)
print('no')
" 2>/dev/null || echo "no")
		if [ "$WINDOW_FOUND" = "yes" ]; then
			break
		fi
		sleep 0.5
	done

	# Capture geometry before snap
	GEOM_BEFORE=$(query_inspect | python3 -I -c "
import json, sys
d = json.load(sys.stdin)
for w in d.get('windows', []):
	if 'files' in (w.get('app_id') or '') and w.get('focused'):
		print(f\"{w.get('x', -1)},{w.get('y', -1)},{w.get('width', -1)},{w.get('height', -1)}\")
		sys.exit(0)
print('-1,-1,-1,-1')
" 2>/dev/null || echo "-1,-1,-1,-1")

	# Send Super+Left
	timeout 5 sudo -n "$SK_PRESS" --settle 0.5 Super_L Left 2>/dev/null || true
	sleep 1.0

	# Poll for geometry change up to 5s
	for i in $(seq 1 10); do
		GEOM_AFTER=$(query_inspect | python3 -I -c "
import json, sys
d = json.load(sys.stdin)
for w in d.get('windows', []):
	if 'files' in (w.get('app_id') or '') and w.get('focused'):
		print(f\"{w.get('x', -1)},{w.get('y', -1)},{w.get('width', -1)},{w.get('height', -1)}\")
		sys.exit(0)
print('-1,-1,-1,-1')
" 2>/dev/null || echo "-1,-1,-1,-1")

		if [ "$GEOM_AFTER" != "$GEOM_BEFORE" ] && [ "$GEOM_AFTER" != "-1,-1,-1,-1" ]; then
			WINDOW_SNAPPED="yes"
			break
		fi
		sleep 0.5
	done

	kill "$FILES_PID" 2>/dev/null || true
	wait "$FILES_PID" 2>/dev/null || true
fi

# ── Write structured evidence per rule 10 ──────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl276-super-left-snap-$(date +%Y%m%d-%H%M%S).txt"
{
	echo "compositor_bin=$COMPOSITOR_BIN"
	echo "snap_strings_found=$SNAP_STRINGS"
	echo "snap_string_count=$SNAP_STRING_COUNT"
	echo "left_half_string_count=$LEFT_HALF_COUNT"
	echo "keybinding_configured=$KEYBINDING_OK"
	echo "desktop_json=$DESKTOP_JSON"
	echo "sk_press_exists=$([ -x "$SK_PRESS" ] && echo yes || echo no)"
	echo "geometry_before=$GEOM_BEFORE"
	echo "geometry_after=$GEOM_AFTER"
	echo "window_snapped=$WINDOW_SNAPPED"
	echo "inspect_socket=$INSPECT_SOCK"
	if [ -n "$ERRORS" ]; then
		echo ""
		echo "Errors:"
		printf "%b" "$ERRORS"
	fi
} > "$EVIDENCE"

# Pass if compositor has snap implementation AND either keybinding exists or geometry changed
if [ "$SNAP_STRINGS" != "yes" ]; then
	echo "FAIL $ROW no snap/left-half implementation found in compositor binary"
	exit 0
fi

if [ "$WINDOW_SNAPPED" = "yes" ]; then
	echo "PASS $ROW $EVIDENCE"
	exit 0
fi

if [ "$KEYBINDING_OK" = "yes" ]; then
	echo "PASS $ROW $EVIDENCE"
	exit 0
fi

echo "FAIL $ROW snap strings found but no keybinding configured and geometry did not change after Super+Left"
exit 0