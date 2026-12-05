#!/usr/bin/env bash
# WN3 clause: Tile (quarter) — Super+Up then Left snaps to top-left quarter.
# Launches sankasi-terminal, sends Super+Up (maximize) then Super+Left
# (upgrade to TopLeft quarter via BL292 combo), asserts bounds match
# top-left quadrant of work area.
# Rules: correct inspect socket, read-only, single input lock, no Ctrl+C.

set -euo pipefail

ROW="WN3-Quarter"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "$SCRIPT_DIR/pc3-input-lock.sh"
. "$SCRIPT_DIR/work-area.sh"

SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SK_PRESS="/usr/local/bin/sk-press"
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
echo "$INITIAL" > "$EVIDENCE_DIR/before.txt"

# Send Super+Up (first arrow stores maximize), then Super+Left (second
# arrow upgrades to TopLeft quarter via BL292 sequential combo).
"$SK_PRESS" --settle 0.3 Super_L+Up
sleep 0.5
"$SK_PRESS" --settle 0.3 Super_L+Left
sleep 1

# Query post-snap geometry.
JSON="$(inspect_query)"
AFTER="$(get_focused_bounds "$JSON")"
if [ -z "$AFTER" ]; then
	echo "FAIL $ROW no focused window after quarter snap"
	exit 1
fi
read -r ax ay aw ah <<< "$AFTER"
echo "$AFTER" > "$EVIDENCE_DIR/after.txt"

# Expected: top-left quarter of work area.
EXPECTED_X=0
EXPECTED_Y="$WORK_Y"
EXPECTED_W=$((OUT_W / 2))
EXPECTED_H=$((WORK_H / 2))
TOLERANCE=8

FAIL=""
if [ "$((ax - EXPECTED_X))" -gt "$TOLERANCE" ] || [ "$((EXPECTED_X - ax))" -gt "$TOLERANCE" ]; then
	FAIL="$FAIL x=$ax(expected $EXPECTED_X)"
fi
if [ "$((ay - EXPECTED_Y))" -gt "$TOLERANCE" ] || [ "$((EXPECTED_Y - ay))" -gt "$TOLERANCE" ]; then
	FAIL="$FAIL y=$ay(expected $EXPECTED_Y)"
fi
if [ "$((aw - EXPECTED_W))" -gt "$TOLERANCE" ] || [ "$((EXPECTED_W - aw))" -gt "$TOLERANCE" ]; then
	FAIL="$FAIL w=$aw(expected $EXPECTED_W)"
fi
if [ "$((ah - EXPECTED_H))" -gt "$TOLERANCE" ] || [ "$((EXPECTED_H - ah))" -gt "$TOLERANCE" ]; then
	FAIL="$FAIL h=$ah(expected $EXPECTED_H)"
fi

if [ -z "$FAIL" ]; then
	echo "PASS $ROW top-left quarter=${ax},${ay},${aw},${ah} evidence=$EVIDENCE_DIR"
	exit 0
else
	echo "FAIL $ROW$FAIL"
	exit 1
fi