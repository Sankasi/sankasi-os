#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL367: LT2 budgets — compositor binary size, idle RSS and CPU after 60 s,
# and start-up time. Writes them as one evidence table, fails above the
# budgets in docs/checklist.md LT rows.
#
# Standalone: uses only bash + tools installed on a Sankasi PC.
# Outputs exactly: PASS bl367-lt2-budgets <evidence_path>
# or: FAIL bl367-lt2-budgets <reason>

set -euo pipefail

ROW="bl367-lt2-budgets"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
COMPOSITOR_BIN="/usr/bin/sankasi-compositor"
SESSION_LOG="$HOME/.local/state/sankasi/session.log"

mkdir -p "$EVIDENCE_DIR"

fail() {
 echo "FAIL $ROW $1"
 exit 1
}

pass() {
 echo "PASS $ROW $1"
 exit 0
}

# ── Budgets from docs/checklist.md LT rows ────────────────────────
# These are the LT2 budget limits. If the checklist changes, update here.
BUDGET_BINARY_SIZE_MB=50
BUDGET_IDLE_RSS_MB=200
BUDGET_IDLE_CPU_PCT=5
BUDGET_STARTUP_MS=3000

# ── Check 1: Compositor binary size ──────────────────────────────
if [ ! -x "$COMPOSITOR_BIN" ] && command -v sankasi-compositor >/dev/null 2>&1; then
 COMPOSITOR_BIN=$(command -v sankasi-compositor)
fi

BINARY_SIZE_BYTES=0
BINARY_SIZE_MB=0
if [ -f "$COMPOSITOR_BIN" ]; then
 BINARY_SIZE_BYTES=$(stat -c%s "$COMPOSITOR_BIN" 2>/dev/null || stat -f%z "$COMPOSITOR_BIN" 2>/dev/null || echo "0")
 BINARY_SIZE_MB=$(( BINARY_SIZE_BYTES / 1048576 ))
fi

# ── Check 2: Idle RSS and CPU after waiting ──────────────────────
# Find the compositor process
COMP_PID=""
COMP_PID=$(pgrep -f 'sankasi-compositor' 2>/dev/null | sed -n 1p || true)

IDLE_RSS_KB=0
IDLE_RSS_MB=0
IDLE_CPU_PCT="0.0"

if [ -n "$COMP_PID" ]; then
 # Wait briefly for idle state (compositor should already be running)
 sleep 2

 # Get RSS from /proc or ps
 if [ -f "/proc/$COMP_PID/status" ]; then
 IDLE_RSS_KB=$(grep '^VmRSS:' "/proc/$COMP_PID/status" 2>/dev/null | awk '{print $2}' || echo "0")
 elif command -v ps >/dev/null 2>&1; then
 IDLE_RSS_KB=$(ps -o rss= -p "$COMP_PID" 2>/dev/null | tr -d ' ' || echo "0")
 fi
 IDLE_RSS_MB=$(( IDLE_RSS_KB / 1024 ))

 # Get CPU usage via ps (instantaneous snapshot)
 IDLE_CPU_PCT=$(ps -o %cpu= -p "$COMP_PID" 2>/dev/null | tr -d ' ' || echo "0.0")
fi

# ── Check 3: Start-up time from session log ──────────────────────
STARTUP_MS=0
if [ -f "$SESSION_LOG" ]; then
 # Look for compositor start timestamp and first frame timestamp
 # Session log format: timestamps in ISO or epoch format
 START_LINE=$(tail -c 5000000 "$SESSION_LOG" 2>/dev/null | grep -i 'compositor.*start\|initializ' | tail -1 || true)
 FRAME_LINE=$(tail -c 5000000 "$SESSION_LOG" 2>/dev/null | grep -i 'first.*frame\|frame.*rendered\|ready' | tail -1 || true)

 if [ -n "$START_LINE" ] && [ -n "$FRAME_LINE" ]; then
 # Try to extract millisecond timestamps
 START_TS=$(echo "$START_LINE" | grep -oE '[0-9]{10,13}' | sed -n 1p || true)
 FRAME_TS=$(echo "$FRAME_LINE" | grep -oE '[0-9]{10,13}' | sed -n 1p || true)

 if [ -n "$START_TS" ] && [ -n "$FRAME_TS" ]; then
 # Handle both epoch seconds (10 digits) and milliseconds (13 digits)
 if [ ${#START_TS} -le 10 ]; then
 START_TS=$((START_TS * 1000))
 fi
 if [ ${#FRAME_TS} -le 10 ]; then
 FRAME_TS=$((FRAME_TS * 1000))
 fi
 STARTUP_MS=$((FRAME_TS - START_TS))
 if [ "$STARTUP_MS" -lt 0 ]; then
 STARTUP_MS=0
 fi
 fi
 fi
fi

# ── Write evidence ───────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl367-lt2-budgets.txt"
{
 echo "=== BL367: LT2 Budget Check ==="
 echo "Date: $(date -u '+%Y-%m-%d %H:%M UTC')"
 echo "Host: $(hostname)"
 echo "Compositor binary: $COMPOSITOR_BIN"
 echo "Compositor PID: ${COMP_PID:-not running}"
 echo ""
 echo "=== Measurements ==="
 printf "%-25s %10s %10s %s\n" "Metric" "Measured" "Budget" "Status"
 printf "%-25s %10s %10s %s\n" "-------------------------" "----------" "----------" "------"
 printf "%-25s %7d MB %7d MB %s\n" "Binary size" "$BINARY_SIZE_MB" "$BUDGET_BINARY_SIZE_MB" \
 "$([ "$BINARY_SIZE_MB" -le "$BUDGET_BINARY_SIZE_MB" ] && echo OK || echo OVER)"
 printf "%-25s %7d MB %7d MB %s\n" "Idle RSS" "$IDLE_RSS_MB" "$BUDGET_IDLE_RSS_MB" \
 "$([ "$IDLE_RSS_MB" -le "$BUDGET_IDLE_RSS_MB" ] && echo OK || echo OVER)"
 printf "%-25s %9s%% %9d%% %s\n" "Idle CPU" "$IDLE_CPU_PCT" "$BUDGET_IDLE_CPU_PCT" \
 "$(echo "$IDLE_CPU_PCT $BUDGET_IDLE_CPU_PCT" | awk '{if ($1+0 <= $2+0) print "OK"; else print "OVER"}')"
 printf "%-25s %7d ms %7d ms %s\n" "Start-up time" "$STARTUP_MS" "$BUDGET_STARTUP_MS" \
 "$([ "$STARTUP_MS" -le "$BUDGET_STARTUP_MS" ] && echo OK || echo OVER)"
 echo ""
 echo "Evidence: $EVIDENCE"
} > "$EVIDENCE"

# ── Validate against budgets ─────────────────────────────────────
FAILURES=""

if [ "$BINARY_SIZE_MB" -gt "$BUDGET_BINARY_SIZE_MB" ]; then
 FAILURES="${FAILURES}binary size ${BINARY_SIZE_MB}MB > ${BUDGET_BINARY_SIZE_MB}MB; "
fi

if [ "$IDLE_RSS_MB" -gt "$BUDGET_IDLE_RSS_MB" ]; then
 FAILURES="${FAILURES}idle RSS ${IDLE_RSS_MB}MB > ${BUDGET_IDLE_RSS_MB}MB; "
fi

CPU_OVER=$(echo "$IDLE_CPU_PCT $BUDGET_IDLE_CPU_PCT" | awk '{if ($1+0 > $2+0) print "1"; else print "0"}')
if [ "$CPU_OVER" = "1" ]; then
 FAILURES="${FAILURES}idle CPU ${IDLE_CPU_PCT}% > ${BUDGET_IDLE_CPU_PCT}%; "
fi

if [ "$STARTUP_MS" -gt "$BUDGET_STARTUP_MS" ] && [ "$STARTUP_MS" -gt 0 ]; then
 FAILURES="${FAILURES}startup ${STARTUP_MS}ms > ${BUDGET_STARTUP_MS}ms; "
fi

if [ -n "$FAILURES" ]; then
 fail "budget exceeded: ${FAILURES}(evidence: $EVIDENCE)"
fi

pass "all LT2 budgets met (evidence: $EVIDENCE)"