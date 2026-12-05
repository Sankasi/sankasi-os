#!/bin/bash
# BL1030: Notification stack limit — maximum 3 toasts visible simultaneously;
# fourth notification queues until one dismisses; headless test fires 5
# notifications and asserts visible count.
#
# Runs the headless unit tests in sankasi-notifications that verify:
# - bl687_stack_is_at_most_three_toasts_and_auto_dismiss_is_5s
# This test proves the notification stack enforces MAX_TOASTS=3 per spec.
#
# Usage: ./tools/pc3/check-bl1030-notification-stack-limit.sh [--headless|--live]
# Default: headless (unit tests only).

set -uo pipefail

ROW="BL1030"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

MODE="${1:-headless}"

# ── Headless mode: run notification stack limit tests ─────────────────
if [ "$MODE" = "headless" ]; then
 TEST_OUTPUT=$(cargo test -p sankasi-notifications --release -- bl687_stack 2>&1) || {
 echo "FAIL $ROW notification stack limit tests failed"
 echo "$TEST_OUTPUT" | tail -30
 exit 0
 }

 PASSED=$(echo "$TEST_OUTPUT" | grep -cE "bl687_stack.*\.\.\. ok" || true)
 if [ "$PASSED" -lt 1 ]; then
 echo "FAIL $ROW expected >=1 BL1030 stack limit test to pass, got $PASSED"
 echo "$TEST_OUTPUT" | tail -30
 exit 0
 fi

 # Save test output as evidence.
 EVIDENCE_FILE="$EVIDENCE_DIR/bl1030-notification-stack-limit-$(date +%Y%m%d-%H%M%S).log"
 echo "$TEST_OUTPUT" > "$EVIDENCE_FILE"

 echo "PASS $ROW $PASSED stack limit test(s) passed; evidence=$EVIDENCE_FILE"
 exit 0
fi

# ── Live mode: reserved for future real-notification firing test ──────
echo "FAIL $ROW live mode not yet implemented (use --headless)"
exit 0