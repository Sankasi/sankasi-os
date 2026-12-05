#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# WN3 (Left-edge snap): drag a window to the left edge on the test machine and assert it
# snaps to exactly half the screen width via the compositor inspect socket.
#
# MEASURED ASSERTION: opens a terminal window, records its initial geometry
# from the inspect socket, drags it to x=0 via sk-click drag sequence, then
# re-queries the inspect socket and verifies the window's x=0 and width is
# within ±4 px of half the output width.
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Prints PASS/FAIL with evidence; exit 0 on PASS, exit 1 on FAIL.
set -euo pipefail

ROW="WN3-Snap"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "$SCRIPT_DIR/work-area.sh"
CLICK="$SCRIPT_DIR/pc3-click.py"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SK_PRESS="/usr/local/bin/sk-press"

# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------

inspect_query() {
	timeout 5 python3 -c "
import socket, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(4.0)
try:
	s.connect('$SOCK_PATH')
	data = b''
	while True:
		chunk = s.recv(65536)
		if not chunk: break
		data += chunk
	s.close()
	sys.stdout.buffer.write(data)
except Exception as e:
	print(f'inspect_query error: {e}', file=sys.stderr)
	sys.exit(1)
" 2>/dev/null || echo ""
}

get_window_geometry() {
	# Returns "x y w h" for the first focused window.
	# Inspect socket uses bounds {x,y,w,h} (not geometry).
	local json="$1"
	[ -z "$json" ] && { echo ""; return; }
	python3 -c "
import json, sys
try:
	data = json.loads('''$json''')
except:
	print(''); sys.exit(0)
for w in data.get('windows', []):
	if w.get('focused', False):
		b = w.get('bounds', {})
		if 'w' in b:
			print(f\"{b['x']} {b['y']} {b['w']} {b['h']}\")
		else:
			g = w.get('geometry', {})
			print(f\"{g.get('x',0)} {g.get('y',0)} {g.get('width',0)} {g.get('height',0)}\")
		sys.exit(0)
print('')
" 2>/dev/null || echo ""
}

launch_terminal() {
	# Launch sankasi-terminal via the launcher keystroke sequence.
	if [ -x "$SK_PRESS" ]; then
		"$SK_PRESS" Super_L t e r m i n a l Return
	else
		# Fallback: try direct launch
		nohup sankasi-terminal >/dev/null 2>&1 &
	fi
	# BL3802: activate the terminal window via compositor activate file (BL431).
	# The launcher path should activate, but the fallback direct launch does not.
	pc3_activate_app "sankasi-terminal"
	sleep 2
}

drag_to_left_edge() {
	# Drag from the window's title bar centre to x=0 at the same y.
	local start_x="$1"
	local start_y="$2"
	if [ -x "$CLICK" ]; then
		# sk-click.py supports drag: start_x,start_y -> end_x,end_y
		python3 "$CLICK" drag "$start_x" "$start_y" 0 "$start_y" 500
	else
		echo "WARN: sk-click.py not found, cannot perform drag" >&2
		return 1
	fi
}

# ---------------------------------------------------------------------------
# Main
# ---------------------------------------------------------------------------

echo "=== $ROW ==="

# 1. Output dimensions come from work-area.sh (sourced at top).
EXPECTED_HALF=$(( OUT_W / 2 ))
echo "Output width: ${OUT_W}, expected half: ${EXPECTED_HALF}"

# 2. Launch a terminal window
launch_terminal

# 3. Query initial geometry
sleep 1
INSPECT_JSON="$(inspect_query)"
INITIAL_GEOM="$(get_window_geometry "$INSPECT_JSON")"
if [ -z "$INITIAL_GEOM" ]; then
	echo "FAIL: no focused toplevel window found after launch"
	exit 1
fi
read -r ix iy iw ih <<< "$INITIAL_GEOM"
echo "Initial geometry: x=$ix y=$iy w=$iw h=$ih"

# 4. Compute drag start point (centre of title bar, ~14px from top of window)
DRAG_START_X=$(( ix + iw / 2 ))
DRAG_START_Y=$(( iy + 14 ))
echo "Drag start: ($DRAG_START_X, $DRAG_START_Y) → (0, $DRAG_START_Y)"

# 5. Perform the drag
if ! drag_to_left_edge "$DRAG_START_X" "$DRAG_START_Y"; then
	echo "FAIL: could not perform drag to left edge"
	exit 1
fi
sleep 1

# 6. Query post-drag geometry
INSPECT_JSON="$(inspect_query)"
SNAP_GEOM="$(get_window_geometry "$INSPECT_JSON")"
if [ -z "$SNAP_GEOM" ]; then
	echo "FAIL: no focused toplevel window found after drag"
	exit 1
fi
read -r sx sy sw sh <<< "$SNAP_GEOM"
echo "Post-drag geometry: x=$sx y=$sy w=$sw h=$sh"

# 7. Assert: x should be 0 (or very close), width should be ~half output
FAIL=0
TOLERANCE=4

if [ "$sx" -gt "$TOLERANCE" ]; then
	echo "FAIL: snapped x=$sx, expected ≤$TOLERANCE"
	FAIL=1
fi

DIFF=$(( sw - EXPECTED_HALF ))
ABS_DIFF=${DIFF#-}
if [ "$ABS_DIFF" -gt "$TOLERANCE" ]; then
	echo "FAIL: snapped width=$sw, expected ${EXPECTED_HALF}±${TOLERANCE} (diff=$ABS_DIFF)"
	FAIL=1
fi

if [ "$FAIL" -eq 0 ]; then
	echo "PASS: window snapped to left half (x=$sx, w=$sw, expected w≈$EXPECTED_HALF)"
	exit 0
else
	echo "FAIL: $ROW"
	exit 1
fi