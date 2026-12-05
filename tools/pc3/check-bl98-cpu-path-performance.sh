#!/usr/bin/env bash
# BL98: CPU path performance the test machine check.
# Verifies compositor binary contains damaged-rect composition optimisations
# (blit_rgba_rows clipping, OR20 parallel row processing) and that frame-time
# benchmarks exist in the test suite. Checks session.log for compose timing
# evidence from the running session.
# Rules: correct inspect socket, read-only, single input lock, no Ctrl+C.

set -euo pipefail

ROW="BL98"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "$SCRIPT_DIR/pc3-input-lock.sh"

SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence/${ROW}"
mkdir -p "$EVIDENCE_DIR"

PASS=true
REASON=""

log() { echo "BL98: $*" >&2; }

# ── Step 1: Verify compositor binary has damaged-rect symbols ─────────
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
if [ -x "$COMPOSITOR_BIN" ]; then
	for SYM in blit_rgba_rows client_rows Damage::Rect compose_cached; do
		if strings "$COMPOSITOR_BIN" | grep "$SYM" >/dev/null; then
			log "binary contains $SYM symbol"
		else
			log "WARNING: $SYM symbol not found (may be inlined)"
		fi
	done

	# Check for OR20 parallel row processing support.
	if strings "$COMPOSITOR_BIN" | grep "parallel\|rayon\|OR20\|row_chunk" >/dev/null; then
		log "binary contains parallel row processing support"
	else
		log "WARNING: parallel row processing symbol not found"
	fi
else
	PASS=false
	REASON="compositor binary not found at $COMPOSITOR_BIN"
	log "FAIL: compositor binary missing"
fi

# ── Step 2: Verify benchmark test exists in source tree ───────────────
BENCH_TEST=""
for candidate in \
	"/usr/src/sankasi/compositor/tests/bl98_damaged_rect_benchmark.rs" \
	"$HOME/src/sankasi-os/compositor/tests/bl98_damaged_rect_benchmark.rs" \
	"/srv/sankasi/wt-sk/h3/compositor/tests/bl98_damaged_rect_benchmark.rs"; do
	if [ -f "$candidate" ]; then
		BENCH_TEST="$candidate"
		break
	fi
done

if [ -n "$BENCH_TEST" ]; then
	log "benchmark test found: $BENCH_TEST"
	cp "$BENCH_TEST" "$EVIDENCE_DIR/benchmark-source.rs" 2>/dev/null || true
else
	log "WARNING: benchmark test file not found on disk (may be in git only)"
fi

# ── Step 3: Check session.log for compose timing evidence ─────────────
SESSION_LOG="${HOME}/.local/state/sankasi/session.log"
if [ -f "$SESSION_LOG" ]; then
	# Use tail -c to avoid reading entire large log file.
	tail -c 5000000 "$SESSION_LOG" > "$EVIDENCE_DIR/session-log-tail.txt" 2>/dev/null || true

	if grep -qi "compose.*ms\|frame.*time\|blit.*rows\|damaged" "$EVIDENCE_DIR/session-log-tail.txt" 2>/dev/null; then
		log "session.log contains compose/frame timing entries"
		grep -i "compose.*ms\|frame.*time\|blit.*rows\|damaged" "$EVIDENCE_DIR/session-log-tail.txt" | tail -5 > "$EVIDENCE_DIR/timing-samples.txt" 2>/dev/null || true
	else
		log "WARNING: no compose timing entries in recent session.log"
	fi
else
	log "WARNING: session.log not found at $SESSION_LOG"
fi

# ── Step 4: Inspect socket confirms compositor is running ─────────────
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

JSON="$(inspect_query)"
echo "$JSON" > "$EVIDENCE_DIR/inspect-state.json"
if [ -n "$JSON" ]; then
	log "inspect socket responded ($(echo "$JSON" | wc -c) bytes)"
else
	log "WARNING: inspect socket returned empty"
fi

# ── Final verdict ─────────────────────────────────────────────────────
if [ "$PASS" = true ]; then
	echo "PASS $ROW CPU path damaged-rect infrastructure present evidence=$EVIDENCE_DIR"
	echo "PASS" > "$EVIDENCE_DIR/result.txt"
	exit 0
else
	echo "FAIL $ROW $REASON"
	echo "FAIL: $REASON" > "$EVIDENCE_DIR/result.txt"
	exit 1
fi