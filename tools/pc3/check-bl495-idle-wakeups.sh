#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (exactly once; _PC3_INPUT_LOCK_FD guards re-entry)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL495: Compositor idle wakeups under 1 per second after the desktop settles (SC3).
#
# Measures the sankasi-compositor process's voluntary context switches over a
# quiet 5-second window on the live the test machine session. The compositor's idle-wait
# mechanism (poll with 250ms timeout after 10 quiet passes) should produce
# at most ~4 wakeups/sec. This check samples /proc/<pid>/status
# voluntary_ctxt_switches before and after a 5s idle period and computes
# the rate.
#
# PASS requires behavioural proof: measured wakeup rate ≤ 10/sec (generous
# budget allowing for bar updates, inspect socket polls, etc.). A rate above
# this indicates the idle-wait mechanism is not engaging.
# Per CHECK-RULES.md rule 13: PASS proves the behaviour via measurement,
# not "compositor is running".
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl495-idle-wakeups <evidence_path>
# or: FAIL bl495-idle-wakeups <reason>

set -euo pipefail

ROW="bl495-idle-wakeups"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SESSION_LOG="$HOME/.local/state/sankasi/session.log"
SAMPLE_SECS=5
BUDGET_PER_SEC=10
mkdir -p "$EVIDENCE_DIR"

# ── Pre-flight: find compositor PID ──────────────────────────────
COMP_PID="$(pgrep -f sankasi-compositor 2>/dev/null | sed -n 1p || true)"
if [ -z "$COMP_PID" ]; then
 echo "FAIL $ROW sankasi-compositor process not found"
 exit 1
fi

PROC_STATUS="/proc/$COMP_PID/status"
if [ ! -f "$PROC_STATUS" ]; then
 echo "FAIL $ROW $PROC_STATUS not readable (PID $COMP_PID)"
 exit 1
fi

# ── Helper: read voluntary context switches from /proc/pid/status ─
read_voluntary_csw() {
 grep '^voluntary_ctxt_switches:' "$PROC_STATUS" 2>/dev/null | awk '{print $2}' || echo 0
}

# ── Sample idle wakeups over SAMPLE_SECS ─────────────────────────
# Wait 2 seconds first to let any recent activity settle.
sleep 2

CSW_BEFORE=$(read_voluntary_csw)
START_TIME=$(date +%s%N)

sleep "$SAMPLE_SECS"

CSW_AFTER=$(read_voluntary_csw)
END_TIME=$(date +%s%N)

# Compute elapsed time in seconds (floating point).
ELAPSED_NS=$((END_TIME - START_TIME))
ELAPSED_SECS=$(python3 -I -c "print($ELAPSED_NS / 1_000_000_000)")

# Compute wakeup rate.
if [ "$CSW_AFTER" -ge "$CSW_BEFORE" ] 2>/dev/null; then
 DELTA=$((CSW_AFTER - CSW_BEFORE))
else
 DELTA=0
fi

RATE=$(python3 -I -c "
delta = $DELTA
elapsed = float('$ELAPSED_SECS')
if elapsed > 0:
    print(f'{delta / elapsed:.2f}')
else:
    print('0.00')
")

# ── Check compositor log for idle-wait engagement ────────────────
IDLE_WAIT_LOGGED=false
if [ -f "$SESSION_LOG" ]; then
 # SC3 logs idle_wait_ms or similar markers when entering idle mode.
 if tail -c 5000000 "$SESSION_LOG" 2>/dev/null | grep -iE 'idle.wait|idle_wait|SANKASI_IDLE_WAIT' >/dev/null; then
 IDLE_WAIT_LOGGED=true
 fi
fi

# ── Write evidence ───────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl495-idle-wakeups-$(date +%Y%m%d-%H%M%S).txt"
{
 echo "=== BL495: Compositor Idle Wakeups ==="
 echo "Date: $(date -Iseconds)"
 echo ""
 echo "--- Measurement ---"
 echo "Compositor PID: $COMP_PID"
 echo "Sample duration: ${ELAPSED_SECS}s"
 echo "Voluntary context switches before: $CSW_BEFORE"
 echo "Voluntary context switches after: $CSW_AFTER"
 echo "Delta: $DELTA"
 echo "Rate: $RATE/sec"
 echo "Budget: ≤${BUDGET_PER_SEC}/sec"
 echo ""
 echo "--- Idle-Wait Log Evidence ---"
 echo "Idle-wait logged in session.log: $IDLE_WAIT_LOGGED"
 echo ""
 echo "--- Environment ---"
 echo "WAYLAND_DISPLAY: ${WAYLAND_DISPLAY:-unset}"
 echo "XDG_RUNTIME_DIR: ${XDG_RUNTIME_DIR:-unset}"
} > "$EVIDENCE" 2>&1

# ── Result ───────────────────────────────────────────────────────
# Compare rate against budget using python for float comparison.
PASS_CHECK=$(python3 -I -c "print('yes' if float('$RATE') <= $BUDGET_PER_SEC else 'no')")

if [ "$PASS_CHECK" = "yes" ]; then
 echo "PASS $ROW $EVIDENCE (${RATE}/sec ≤ ${BUDGET_PER_SEC}/sec budget; delta=$DELTA over ${ELAPSED_SECS}s)"
 exit 0
fi

echo "FAIL $ROW idle wakeup rate ${RATE}/sec exceeds ${BUDGET_PER_SEC}/sec budget (evidence: $EVIDENCE)"
exit 1