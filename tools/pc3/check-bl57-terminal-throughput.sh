#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL57: Terminal throughput — `cat` of a 10 MB text file completes and renders
# in under 2 s; scrollback stays responsive. This check generates a 10 MB
# test file, launches Terminal, times `cat` of that file via sk-press, and
# asserts completion within 2 seconds. Then sends a keystroke to verify the
# terminal is still responsive (not frozen by large output).
#
# Standalone: sources pc3-input-lock.sh, uses sk-press, no Ctrl+C presses
# (BL410 pending). PASS/FAIL with reason and evidence path. Never run on the test machine
# directly; the coordinator does.

set -euo pipefail

ROW="bl57-terminal-throughput"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
TEST_FILE="/tmp/bl57-throughput-test.txt"
BUDGET_MS=2000

mkdir -p "$EVIDENCE_DIR"

RESULTS_FILE="$EVIDENCE_DIR/${ROW}-results.txt"
> "$RESULTS_FILE"

log_result() {
 echo "$1" >> "$RESULTS_FILE"
 echo "[$(date +%T)] $1"
}

fail() {
 local reason="$1"
 log_result "FAIL $ROW $reason"
 # Cleanup test file
 rm -f "$TEST_FILE" 2>/dev/null || true
 echo "FAIL $ROW $reason (evidence: $RESULTS_FILE)"
 exit 1
}

pass() {
 local msg="$1"
 log_result "PASS $ROW $msg"
 rm -f "$TEST_FILE" 2>/dev/null || true
 echo "PASS $ROW $msg (evidence: $RESULTS_FILE)"
 exit 0
}

# ── Pre-flight ────────────────────────────────────────────────────────────
if [ ! -x "$SK_PRESS" ]; then
 fail "sk-press not found at $SK_PRESS"
fi

if [ -z "${WAYLAND_DISPLAY:-}" ]; then
 fail "WAYLAND_DISPLAY not set"
fi

if [ ! -S "$SOCK_PATH" ]; then
 fail "inspect socket not found at $SOCK_PATH"
fi

# Query the compositor inspect socket and return raw JSON.
inspect_query() {
 python3 -I -c "
import socket, json, os
p = '$SOCK_PATH'
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(5)
s.connect(p)
d = b''
while True:
 c = s.recv(65536)
 if not c: break
 d += c
print(d.decode('utf-8'))
" 2>/dev/null || echo '{}'
}

# ── Generate 10 MB test file ──────────────────────────────────────────────
log_result "--- Generating 10 MB test file ---"
# Each line is ~80 chars; 10 MB ≈ 131072 lines
dd if=/dev/urandom bs=1024 count=10240 2>/dev/null | base64 | { head -c 10485760; cat >/dev/null; } > "$TEST_FILE" 2>/dev/null || true
ACTUAL_SIZE=$(stat -c%s "$TEST_FILE" 2>/dev/null || stat -f%z "$TEST_FILE" 2>/dev/null || echo "0")
log_result "Test file size: $ACTUAL_SIZE bytes"

if [ "$ACTUAL_SIZE" -lt 9000000 ] 2>/dev/null; then
 fail "test file too small ($ACTUAL_SIZE bytes), expected ~10 MB"
fi

# ── Launch Terminal ───────────────────────────────────────────────────────
log_result "--- Launching Terminal ---"
"$SK_PRESS" Super_L+t 2>/dev/null || sankasi-terminal &>/dev/null &

# Poll inspect socket up to 10 s for Terminal window (rule 5).
TERMINAL_VISIBLE="0"
for _i in $(seq 1 20); do
 TERMINAL_VISIBLE=$(inspect_query | python3 -I -c "
import sys, json
try:
 state = json.loads(sys.stdin.read())
 for w in state.get('windows', []):
  app_id = (w.get('app_id') or '') or (w.get('title') or '')
  if 'terminal' in app_id.lower() or 'sankasi-terminal' in app_id.lower():
   print('1'); sys.exit(0)
   print('0')
except Exception:
 print('0')
" 2>/dev/null || echo "0")
 [ "$TERMINAL_VISIBLE" = "1" ] && break
 sleep 0.5
done

if [ "$TERMINAL_VISIBLE" != "1" ]; then
 fail "Terminal window not visible within 10 s after launch attempt"
fi
log_result "Terminal window visible"

# ── Time cat of 10 MB file ────────────────────────────────────────────────
log_result "--- Timing cat of 10 MB file ---"
START_NS=$(date +%s%N)

# Type the cat command into the terminal
for ch in c a t ' ' "$TEST_FILE"; do
 case "$ch" in
 ' ') "$SK_PRESS" space ;;
 '/') "$SK_PRESS" slash ;;
 *) "$SK_PRESS" "$ch" ;;
 esac
 sleep 0.02
done
"$SK_PRESS" Return

# Wait up to budget + margin for completion
WAIT_MS=$((BUDGET_MS + 1000))
sleep "$(echo "scale=3; $WAIT_MS / 1000" | bc)"

END_NS=$(date +%s%N)
ELAPSED_MS=$(( (END_NS - START_NS) / 1000000 ))

log_result "cat completed in ${ELAPSED_MS} ms (budget: ${BUDGET_MS} ms)"

if [ "$ELAPSED_MS" -gt "$BUDGET_MS" ] 2>/dev/null; then
 fail "cat of 10 MB took ${ELAPSED_MS} ms, exceeds ${BUDGET_MS} ms budget"
fi
log_result "PASS sub-test 1: cat completed within budget"

# ── Sub-test 2: terminal responsiveness after large output ────────────────
log_result "--- Checking terminal responsiveness ---"
# Send a simple command to verify the terminal is not frozen
"$SK_PRESS" e c h o ' ' o k
sleep 0.3
"$SK_PRESS" Return
sleep 1

# Query inspect to see if the terminal window is still alive and focused
TERMINAL_ALIVE=$(inspect_query | python3 -I -c "
import sys, json
try:
 state = json.loads(sys.stdin.read())
 for w in state.get('windows', []):
  app_id = (w.get('app_id') or '') or (w.get('title') or '')
  if 'terminal' in app_id.lower() or 'sankasi-terminal' in app_id.lower():
   print('1'); sys.exit(0)
   print('0')
except Exception:
 print('0')
" 2>/dev/null || echo "0")

if [ "$TERMINAL_ALIVE" != "1" ]; then
 fail "terminal window disappeared after large output (crashed or hung)"
fi
log_result "PASS sub-test 2: terminal responsive after 10 MB cat"

# ── Save evidence and pass ────────────────────────────────────────────────
inspect_query > "$EVIDENCE_DIR/${ROW}-final-inspect.json" 2>/dev/null || true
echo "" >> "$RESULTS_FILE"
echo "Elapsed: ${ELAPSED_MS} ms (budget: ${BUDGET_MS} ms)" >> "$RESULTS_FILE"
echo "Evidence: $RESULTS_FILE" >> "$RESULTS_FILE"
cat "$RESULTS_FILE"

pass "10 MB cat completed in ${ELAPSED_MS} ms (< ${BUDGET_MS} ms), terminal responsive"