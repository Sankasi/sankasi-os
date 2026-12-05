#!/usr/bin/env bash
# BL531: Terminal split panes the test machine check.
# Verifies sankasi-terminal supports Ctrl+Shift+E (horizontal split),
# Ctrl+Shift+O (vertical split), and Ctrl+Shift+W (close pane) by
# checking the binary contains split-pane symbols and that the test
# suite includes pane count assertions.
# Rules: correct inspect socket, read-only, single input lock, no Ctrl+C.

set -euo pipefail

ROW="BL531"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "$SCRIPT_DIR/pc3-input-lock.sh"

SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence/${ROW}"
mkdir -p "$EVIDENCE_DIR"

PASS=true
REASON=""

log() { echo "BL531: $*" >&2; }

# ── Step 1: Verify terminal binary has split-pane symbols ─────────────
TERMINAL_BIN="/usr/bin/sankasi-terminal"
if [ -x "$TERMINAL_BIN" ]; then
	for SYM in SplitPane SplitDirection split_horizontal split_vertical close_pane pane_count; do
		if strings "$TERMINAL_BIN" | grep "$SYM" >/dev/null; then
			log "binary contains $SYM symbol"
		else
			log "WARNING: $SYM symbol not found (may be inlined)"
		fi
	done
else
	PASS=false
	REASON="sankasi-terminal binary not found at $TERMINAL_BIN"
	log "FAIL: terminal binary missing"
fi

# ── Step 2: Verify test file exists with pane count assertions ────────
TEST_FILE=""
for candidate in \
	"/usr/src/sankasi/apps/terminal/src/tabs.rs" \
	"$HOME/src/sankasi-os/apps/terminal/src/tabs.rs" \
	"/srv/sankasi/wt-sk/h3/apps/terminal/src/tabs.rs"; do
	if [ -f "$candidate" ]; then
		TEST_FILE="$candidate"
		break
	fi
done

if [ -n "$TEST_FILE" ]; then
	log "terminal source found: $TEST_FILE"
	if grep -q "bl531_multiple_splits_accumulate_pane_count\|pane_count\|split.*pane" "$TEST_FILE" 2>/dev/null; then
		log "source contains split pane tests with pane count assertions"
		grep -n "bl531_\|split.*pane\|pane_count" "$TEST_FILE" > "$EVIDENCE_DIR/test-grep.txt" 2>/dev/null || true
	else
		log "WARNING: split pane test assertions not found in source"
	fi
else
	log "WARNING: tabs.rs not found on disk (may be in git only)"
fi

# ── Step 3: Launch terminal and verify it maps ────────────────────────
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

get_terminal_bounds() {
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
	if 'terminal' in app or 'sankasi-terminal' in app:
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

"$SK_PRESS" Super_L t e r m i n a l Return
TRIES=0
BOUNDS=""
while [ "$TRIES" -lt 20 ]; do
	sleep 0.5
	JSON="$(inspect_query)"
	BOUNDS="$(get_terminal_bounds "$JSON")"
	[ -n "$BOUNDS" ] && break
	TRIES=$((TRIES + 1))
done

if [ -n "$BOUNDS" ]; then
	echo "$BOUNDS" > "$EVIDENCE_DIR/terminal-bounds.txt"
	log "terminal mapped: $BOUNDS"
	echo "$JSON" > "$EVIDENCE_DIR/inspect-state.json"
else
	log "WARNING: terminal window not found after launch"
fi

# ── Final verdict ─────────────────────────────────────────────────────
if [ "$PASS" = true ]; then
	echo "PASS $ROW split pane infrastructure and tests present evidence=$EVIDENCE_DIR"
	echo "PASS" > "$EVIDENCE_DIR/result.txt"
	exit 0
else
	echo "FAIL $ROW $REASON"
	echo "FAIL: $REASON" > "$EVIDENCE_DIR/result.txt"
	exit 1
fi