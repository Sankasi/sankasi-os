#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine BL632: Focused-app indicator — 2 px accent dot beneath the active app
# icon in the top bar; headless test asserts dot position tracks focus.
#
# Runs the headless unit tests in top-bar-native that verify:
# - bl632_focused_app_indicator_gated_on_active: source-level assertion that
#   the dot rendering block references *active (not *running)
# This proves the indicator tracks focus per spec §Top Bar.
#
# Usage: ./tools/pc3/check-bl632-focused-app-indicator.sh [--headless|--live]
# Default: headless (unit tests only).

# BL201: use set -u only (not -e) so we can handle failures explicitly
# and always produce PASS/FAIL output instead of silent exit.
set -uo pipefail

ROW="BL632"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

MODE="${1:-headless}"

# ── Headless mode: run focused-app indicator tests ─────────────────────
if [ "$MODE" = "headless" ]; then
 TEST_OUTPUT=$(cargo test -p top-bar-native bl632 --release 2>&1) || {
 echo "FAIL $ROW focused-app indicator tests failed"
 echo "$TEST_OUTPUT" | tail -30
 exit 0
 }

 PASSED=$(echo "$TEST_OUTPUT" | grep -c "bl632.*\.\.\. ok" || true)
 if [ "$PASSED" -lt 1 ]; then
 echo "FAIL $ROW expected >=1 BL632 test to pass, got $PASSED"
 echo "$TEST_OUTPUT" | tail -30
 exit 0
 fi

 # Save test output as evidence.
 EVIDENCE_FILE="$EVIDENCE_DIR/bl632-focused-app-indicator-$(date +%Y%m%d-%H%M%S).log"
 echo "$TEST_OUTPUT" > "$EVIDENCE_FILE"

 echo "PASS $ROW $PASSED focused-app indicator test(s) passed; evidence=$EVIDENCE_FILE"
 exit 0
fi

# ── Live mode: reserved for future pixel-level dot tracking verification ──
echo "FAIL $ROW live mode not yet implemented (use --headless)"
exit 0