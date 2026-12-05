#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine BL674: TB2 hub popover blocks screenshots — screenshots must work while
# any bar popover is open. Headless test verifies wlr-screencopy and Print
# both compose correctly with an Overlay-layer popover present.
#
# Runs the headless unit test in sankasi-compositor that verifies:
# - bl674_screenshot_while_a_bar_popover_is_open_includes_it
# This test proves screenshots are not blocked by bar popovers per §Top Bar spec.
#
# Usage: ./tools/pc3/check-bl674-hub-popover-screenshots.sh [--headless|--live]
# Default: headless (unit tests only).

# BL201: use set -u only (not -e) so we can handle failures explicitly
# and always produce PASS/FAIL output instead of silent exit.
set -uo pipefail

ROW="BL674"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

MODE="${1:-headless}"

# ── Headless mode: run hub popover screenshot test ─────────────────────
if [ "$MODE" = "headless" ]; then
 TEST_OUTPUT=$(cargo test -p sankasi-compositor bl674 --release 2>&1) || {
 echo "FAIL $ROW hub popover screenshot test failed"
 echo "$TEST_OUTPUT" | tail -30
 exit 0
 }

 PASSED=$(echo "$TEST_OUTPUT" | grep -c "bl674.*\.\.\. ok" || true)
 if [ "$PASSED" -lt 1 ]; then
 echo "FAIL $ROW expected >=1 hub popover screenshot test to pass, got $PASSED"
 echo "$TEST_OUTPUT" | tail -30
 exit 0
 fi

 # Save test output as evidence.
 EVIDENCE_FILE="$EVIDENCE_DIR/bl674-hub-popover-screenshots-$(date +%Y%m%d-%H%M%S).log"
 echo "$TEST_OUTPUT" > "$EVIDENCE_FILE"

 echo "PASS $ROW $PASSED hub popover screenshot test(s) passed; evidence=$EVIDENCE_FILE"
 exit 0
fi

# ── Live mode: reserved for future live popover screenshot verification ─
echo "FAIL $ROW live mode not yet implemented (use --headless)"
exit 0