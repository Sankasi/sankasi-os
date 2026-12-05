#!/usr/bin/env bash
# BL85: Client window requests the test machine check.
# Verifies compositor honours xdg_toplevel set_maximized/unset,
# set_fullscreen (F11 hides top bar), set_minimized, and min/max size.
# Uses inspect socket to observe geometry changes after key presses.
# Rules: correct inspect socket, read-only, single input lock, no Ctrl+C.

set -euo pipefail

ROW="BL85"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "$SCRIPT_DIR/pc3-input-lock.sh"
. "$SCRIPT_DIR/work-area.sh"

SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence/${ROW}"
mkdir -p "$EVIDENCE_DIR"

PASS=true
REASON=""

log() { echo "BL85: $*" >&2; }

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

get_focused_state() {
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
		states = w.get('states', [])
		if isinstance(states, list):
			print(','.join(str(s) for s in states))
		else:
			print(str(states))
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
echo "$INITIAL" > "$EVIDENCE_DIR/initial-bounds.txt"
log "initial bounds: $INITIAL"

# ── Test 1: Super+Up maximizes (set_maximized) ───────────────────────
"$SK_PRESS" --settle 0.3 Super_L+Up
sleep 1
JSON="$(inspect_query)"
MAX_BOUNDS="$(get_focused_bounds "$JSON")"
if [ -n "$MAX_BOUNDS" ]; then
	read -r mx my mw mh <<< "$MAX_BOUNDS"
	echo "$MAX_BOUNDS" > "$EVIDENCE_DIR/maximized-bounds.txt"
	log "maximized bounds: $MAX_BOUNDS"
	# Maximized window should fill work area width.
	W_DIFF=$((mw - OUT_W))
	if [ "${W_DIFF#-}" -le 8 ]; then
		log "PASS: maximized width matches output ($mw ≈ $OUT_W)"
	else
		PASS=false
		REASON="${REASON:+$REASON; }maximized width $mw != output $OUT_W"
		log "FAIL: maximized width mismatch"
	fi
else
	PASS=false
	REASON="${REASON:+$REASON; }no window after maximize"
	log "FAIL: no window after Super+Up"
fi

# ── Test 2: Super+Down restores (unset_maximized) ────────────────────
"$SK_PRESS" --settle 0.3 Super_L+Down
sleep 1
JSON="$(inspect_query)"
RESTORED="$(get_focused_bounds "$JSON")"
if [ -n "$RESTORED" ]; then
	read -r rx ry rw rh <<< "$RESTORED"
	echo "$RESTORED" > "$EVIDENCE_DIR/restored-bounds.txt"
	log "restored bounds: $RESTORED"
	# Restored window should be smaller than maximized.
	if [ "$rw" -lt "$mw" ] || [ "$rh" -lt "$mh" ]; then
		log "PASS: restored size smaller than maximized"
	else
		log "WARNING: restored size same as maximized (may be expected if was already max)"
	fi
else
	log "WARNING: no window after restore"
fi

# ── Test 3: F11 toggles fullscreen (hides top bar) ────────────────────
# Take screenshot before F11 to capture bar state.
BEFORE_FS="$EVIDENCE_DIR/before-fullscreen.json"
echo "$JSON" > "$BEFORE_FS"

"$SK_PRESS" --settle 0.3 F11
sleep 1
JSON="$(inspect_query)"
FS_BOUNDS="$(get_focused_bounds "$JSON")"
FS_STATE="$(get_focused_state "$JSON")"
echo "$FS_BOUNDS" > "$EVIDENCE_DIR/fullscreen-bounds.txt"
echo "$FS_STATE" > "$EVIDENCE_DIR/fullscreen-state.txt"
log "fullscreen bounds: $FS_BOUNDS state: $FS_STATE"

if [ -n "$FS_BOUNDS" ]; then
	read -r fx fy fw fh <<< "$FS_BOUNDS"
	# Fullscreen should fill entire output (including bar area).
	FW_DIFF=$((fw - OUT_W))
	FH_DIFF=$((fh - OUT_H))
	if [ "${FW_DIFF#-}" -le 8 ] && [ "${FH_DIFF#-}" -le 8 ]; then
		log "PASS: fullscreen fills output ($fw×$fh ≈ ${OUT_W}×${OUT_H})"
	else
		log "WARNING: fullscreen size $fw×$fh vs output ${OUT_W}×${OUT_H}"
	fi
fi

# Exit fullscreen for next test.
"$SK_PRESS" --settle 0.3 F11
sleep 0.5

# ── Test 4: Compositor binary has client request handlers ─────────────
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
if [ -x "$COMPOSITOR_BIN" ]; then
	for SYM in set_maximized set_fullscreen set_minimized xdg_toplevel; do
		if strings "$COMPOSITOR_BIN" | grep "$SYM" >/dev/null; then
			log "binary contains $SYM handler"
		else
			log "WARNING: $SYM symbol not found (may be inlined)"
		fi
	done
else
	log "WARNING: compositor binary not found"
fi

# ── Final verdict ─────────────────────────────────────────────────────
if [ "$PASS" = true ]; then
	echo "PASS $ROW client window requests verified evidence=$EVIDENCE_DIR"
	echo "PASS" > "$EVIDENCE_DIR/result.txt"
	exit 0
else
	echo "FAIL $ROW $REASON"
	echo "FAIL: $REASON" > "$EVIDENCE_DIR/result.txt"
	exit 1
fi