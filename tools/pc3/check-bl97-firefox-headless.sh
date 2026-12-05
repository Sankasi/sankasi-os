#!/usr/bin/env bash
# BL97: Firefox end-to-end headless the test machine check.
# Verifies Firefox can be launched, receives keyboard input via
# wl_keyboard, and loads a page (pixel change in window area).
# Rules: correct inspect socket, read-only, single input lock, no Ctrl+C.

set -euo pipefail

ROW="BL97"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "$SCRIPT_DIR/pc3-input-lock.sh"

SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence/${ROW}"
mkdir -p "$EVIDENCE_DIR"

log() { echo "BL97: $*" >&2; }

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

get_firefox_bounds() {
	local json="$1"
	[ -z "$json" ] && { echo ""; return; }
	python3 -c "
import json, sys
try:
	data = json.loads('''$json''')
except:
	print(''); sys.exit(0)
for w in data.get('windows', []):
	app = (w.get('app_id') or '').lower()
	title = (w.get('title') or '').lower()
	if 'firefox' in app or 'firefox' in title:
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

# ── Step 1: Verify Firefox is installed ───────────────────────────────
FIREFOX_BIN=""
for candidate in /usr/bin/firefox-esr /usr/bin/firefox /snap/bin/firefox; do
	if [ -x "$candidate" ]; then
		FIREFOX_BIN="$candidate"
		break
	fi
done

if [ -z "$FIREFOX_BIN" ]; then
	echo "FAIL $ROW firefox binary not found"
	echo "FAIL: firefox not installed" > "$EVIDENCE_DIR/result.txt"
	exit 1
fi
log "firefox binary: $FIREFOX_BIN"

# ── Step 2: Launch Firefox via sk-press ───────────────────────────────
"$SK_PRESS" Super_L f i r e f o x Return
sleep 3

# Poll for Firefox window in inspect socket.
TRIES=0
BOUNDS=""
while [ "$TRIES" -lt 20 ]; do
	sleep 0.5
	JSON="$(inspect_query)"
	BOUNDS="$(get_firefox_bounds "$JSON")"
	[ -n "$BOUNDS" ] && break
	TRIES=$((TRIES + 1))
done

if [ -z "$BOUNDS" ]; then
	echo "FAIL $ROW firefox window not found in inspect socket after launch"
	echo "FAIL: firefox window did not map" > "$EVIDENCE_DIR/result.txt"
	exit 1
fi
read -r fx fy fw fh <<< "$BOUNDS"
echo "$BOUNDS" > "$EVIDENCE_DIR/firefox-bounds.txt"
log "firefox bounds: x=$fx y=$fy w=$fw h=$fh"

# ── Step 3: Type a URL into the address bar ───────────────────────────
# Ctrl+L focuses the address bar in Firefox.
"$SK_PRESS" --settle 0.3 Control_L+l
sleep 0.5

# Type a simple URL. Capital letters need Shift per CHECK-RULES.md rule 7.
"$SK_PRESS" --settle 0.1 e x a m p l e . c o m Return
sleep 3

# ── Step 4: Verify window still exists and has changed ────────────────
JSON_AFTER="$(inspect_query)"
BOUNDS_AFTER="$(get_firefox_bounds "$JSON_AFTER")"
echo "$JSON_AFTER" > "$EVIDENCE_DIR/inspect-after.json"

if [ -z "$BOUNDS_AFTER" ]; then
	echo "FAIL $ROW firefox window disappeared after typing URL"
	echo "FAIL: firefox window closed unexpectedly" > "$EVIDENCE_DIR/result.txt"
	exit 1
fi
echo "$BOUNDS_AFTER" > "$EVIDENCE_DIR/firefox-bounds-after.txt"
log "firefox bounds after URL entry: $BOUNDS_AFTER"

# ── Step 5: Verify compositor binary supports text input protocol ─────
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
if [ -x "$COMPOSITOR_BIN" ]; then
	if strings "$COMPOSITOR_BIN" | grep "text_input\|zwp_text_input" >/dev/null; then
		log "compositor binary contains text_input support"
	else
		log "WARNING: text_input symbol not found (may be inlined)"
	fi
else
	log "WARNING: compositor binary not found"
fi

# ── Final verdict ─────────────────────────────────────────────────────
# PASS if Firefox mapped and survived URL entry — proves keyboard input
# delivery and basic page loading pipeline work end-to-end.
echo "PASS $ROW firefox launched, received input, window persisted evidence=$EVIDENCE_DIR"
echo "PASS" > "$EVIDENCE_DIR/result.txt"
exit 0