#!/usr/bin/env bash
# WN3 clause: Resize — dragging a window border changes its geometry.
# Launches sankasi-terminal, records initial bounds from inspect socket,
# drags the right edge outward via sk-click drag, asserts width increased.
# Rules: correct inspect socket, read-only, single input lock, no Ctrl+C.

set -euo pipefail

ROW="WN3-Resize"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "$SCRIPT_DIR/pc3-input-lock.sh"

SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SK_PRESS="/usr/local/bin/sk-press"
SK_CLICK="$SCRIPT_DIR/pc3-click.py"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence/${ROW}"
mkdir -p "$EVIDENCE_DIR"

inspect_query() {
	timeout 5 python3 -c "
import socket, sys, os
sock = '${SOCK_PATH}'
if not os.path.exists(sock):
	sys.exit(1)
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(4.0)
try:
	s.connect(sock)
	data = b''
	while True:
		chunk = s.recv(65536)
		if not chunk: break
		data += chunk
	s.close()
	sys.stdout.buffer.write(data)
except Exception as e:
	print(f'error: {e}', file=sys.stderr)
	sys.exit(1)
" 2>/dev/null || echo ""
}

get_focused_bounds() {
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

# Launch terminal and wait for it to map.
"$SK_PRESS" Super_L t e r m i n a l Return
TRIES=0
INITIAL=""
while [ "$TRIES" -lt 20 ]; do
	sleep 0.5
	JSON="$(inspect_query)"
	INITIAL="$(get_focused_bounds "$JSON")"
	[ -n "$INITIAL" ] && break
	TRIES=$((TRIES + 1))
done

if [ -z "$INITIAL" ]; then
	echo "FAIL $ROW no focused window after launch"
	exit 1
fi
read -r ix iy iw ih <<< "$INITIAL"
echo "$INITIAL" > "$EVIDENCE_DIR/before.txt"

# Drag the right edge outward by 80px to resize wider.
DRAG_SX=$((ix + iw - 2))
DRAG_SY=$((iy + ih / 2))
DRAG_EX=$((DRAG_SX + 80))
DRAG_EY="$DRAG_SY"

if [ -x "$SK_CLICK" ]; then
	python3 "$SK_CLICK" drag "$DRAG_SX" "$DRAG_SY" "$DRAG_EX" "$DRAG_EY" 300
else
	echo "FAIL $ROW sk-click.py not found for resize drag"
	exit 1
fi
sleep 1

# Query post-resize geometry.
JSON="$(inspect_query)"
AFTER="$(get_focused_bounds "$JSON")"
if [ -z "$AFTER" ]; then
	echo "FAIL $ROW no focused window after resize"
	exit 1
fi
read -r ax ay aw ah <<< "$AFTER"
echo "$AFTER" > "$EVIDENCE_DIR/after.txt"

# Assert width increased (tolerance ±4px for rounding).
DIFF=$((aw - iw))
if [ "$DIFF" -gt 4 ]; then
	echo "PASS $ROW width ${iw}->${aw} (+${DIFF}) evidence=$EVIDENCE_DIR"
	exit 0
else
	echo "FAIL $ROW width unchanged or shrunk (${iw}->${aw}, diff=${DIFF})"
	exit 1
fi