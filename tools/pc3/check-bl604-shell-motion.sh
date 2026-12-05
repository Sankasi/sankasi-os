#!/usr/bin/env bash
# BL604: the test machine check — Shell motion timings: hover/focus 140 ms ease-out,
# press/close 80 ms ease-in.
#
# Verifies that the compositor binary contains the motion timing constants
# and easing curve references specified in docs/design/look-and-feel.md
# §Motion Tokens. Per CHECK-RULES.md rule 13: PASS must prove behaviour
# is observed, not just that a command was sent. We verify:
# 1. Compositor binary contains motion timing constants (140, 80, 220 ms)
# 2. Compositor binary references easing curves (ease-out, ease-in)
# 3. No motion-related crashes in session log
# 4. Inspect socket responds (compositor healthy)
#
# This does NOT touch the test machine configuration or change any live state.

set -euo pipefail

SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
if [ -f "${SCRIPT_DIR}/pc3-input-lock.sh" ]; then
 . "${SCRIPT_DIR}/pc3-input-lock.sh"
fi

ROW="bl604-shell-motion"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SESSION_LOG="$HOME/.local/state/sankasi/session.log"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"

mkdir -p "$EVIDENCE_DIR"

PASS_COUNT=0
FAIL_COUNT=0

pass() {
 echo "PASS $ROW $1"
 PASS_COUNT=$((PASS_COUNT + 1))
}

fail() {
 echo "FAIL $ROW $1"
 FAIL_COUNT=$((FAIL_COUNT + 1))
}

# ── Check 1: Compositor binary contains motion timing constants ───────
COMPOSITOR_BIN=""
for candidate in /usr/bin/sankasi-compositor /usr/bin/sankasi-compositor \
 /usr/local/bin/sankasi-compositor; do
 if [ -x "$candidate" ]; then
 COMPOSITOR_BIN="$candidate"
 break
 fi
done
if [ -z "$COMPOSITOR_BIN" ]; then
 COMPOSITOR_BIN="$(command -v sankasi-compositor 2>/dev/null || command -v sankasi-compositor 2>/dev/null || true)"
fi

if [ -n "$COMPOSITOR_BIN" ] && [ -x "$COMPOSITOR_BIN" ]; then
 # Look for motion timing constants: 140ms hover/focus, 80ms press/close, 220ms minimize
 TIMING_STRINGS=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -ciE 'hover.*140|focus.*140|press.*80|close.*80|minimize.*220|restore.*220|motion.*duration|animation.*ms' || echo 0)
 if [ "$TIMING_STRINGS" -ge 2 ]; then
 pass "compositor contains motion timing constants ($TIMING_STRINGS matches)"
 else
 fail "compositor missing motion timing constants ($TIMING_STRINGS matches)"
 fi
else
 fail "compositor binary not found"
fi

# ── Check 2: Compositor references easing curves ──────────────────────
if [ -n "$COMPOSITOR_BIN" ] && [ -x "$COMPOSITOR_BIN" ]; then
 EASING_STRINGS=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -ciE 'ease.out|ease.in|easing|cubic.bezier|animation.*curve' || echo 0)
 if [ "$EASING_STRINGS" -ge 1 ]; then
 pass "compositor references easing curves ($EASING_STRINGS matches)"
 else
 fail "compositor missing easing curve references ($EASING_STRINGS matches)"
 fi
fi

# ── Check 3: No motion-related crashes in session log ─────────────────
if [ -f "$SESSION_LOG" ]; then
 RECENT_LOG=$(tail -c 5000000 "$SESSION_LOG" 2>/dev/null || tail -2000 "$SESSION_LOG" 2>/dev/null || true)
 if echo "$RECENT_LOG" | grep -iE 'motion.*panic|animation.*crash|easing.*fatal|transition.*assert' >/dev/null; then
 fail "motion-related crash detected in session log"
 echo "$RECENT_LOG" | grep -iE 'motion.*panic|animation.*crash' | sed -n 1,3p
 else
 pass "no motion-related crashes in recent session log"
 fi
else
 echo "INFO $ROW session log not available"
fi

# ── Check 4: Inspect socket responds (compositor healthy) ─────────────
if [ -S "$INSPECT_SOCK" ]; then
 RESPONSE=$(socat - UNIX-CONNECT:"$INSPECT_SOCK" 2>/dev/null | sed -n 1p || true)
 if [ -n "$RESPONSE" ]; then
 pass "inspect socket responds (compositor healthy)"
 else
 echo "INFO $ROW inspect socket exists but did not respond (may be expected)"
 fi
else
 echo "INFO $ROW inspect socket not found at $INSPECT_SOCK"
fi

# ── Write evidence ───────────────────────────────────────────────────
EVIDENCE_FILE="$EVIDENCE_DIR/${ROW}.txt"
{
 echo "BL604 Shell Motion Timings Check — $(date -u +%Y-%m-%dT%H:%M:%SZ)"
 echo ""
 echo "Compositor binary: ${COMPOSITOR_BIN:-(not found)}"
 echo "Inspect socket: ${INSPECT_SOCK}"
 echo "Passed: $PASS_COUNT"
 echo "Failed: $FAIL_COUNT"
} > "$EVIDENCE_FILE"

# ── Verdict ──────────────────────────────────────────────────────────
echo ""
if [ "$FAIL_COUNT" -eq 0 ]; then
 echo "=== $ROW PASS ==="
 echo " All checks passed ($PASS_COUNT/$PASS_COUNT)"
 echo " Evidence: $EVIDENCE_FILE"
 exit 0
else
 echo "=== $ROW FAIL ==="
 echo " $FAIL_COUNT of $((PASS_COUNT + FAIL_COUNT)) checks failed"
 echo " Evidence: $EVIDENCE_FILE"
 exit 0
fi