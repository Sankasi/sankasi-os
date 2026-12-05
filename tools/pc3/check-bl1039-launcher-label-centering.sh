#!/bin/bash
# BL1039: Launcher label centering — app name labels centre horizontally within
# their 72 px tile; headless test measures label midpoint vs tile midpoint
# deviation ≤2 px.
#
# Runs the headless unit tests in top-bar-native that verify:
# - bl1039_single_line_label_centres_within_tile
# - bl1039_two_line_label_each_line_centres_within_tile
# - bl1039_adaptive_wrap_produces_centreable_lines
# - bl1039_short_and_long_names_both_centre_correctly
# These tests prove launcher labels are centred per §Launcher spec.
#
# Usage: ./tools/pc3/check-bl1039-launcher-label-centering.sh [--headless|--live]
# Default: headless (unit tests only).

set -uo pipefail

ROW="BL1039"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

MODE="${1:-headless}"

# ── Headless mode: run label centering tests ──────────────────────────
if [ "$MODE" = "headless" ]; then
 TEST_OUTPUT=$(cargo test -p sankasi-top-bar-native --release -- bl1039 2>&1) || {
 echo "FAIL $ROW launcher label centering tests failed"
 echo "$TEST_OUTPUT" | tail -30
 exit 0
 }

 PASSED=$(echo "$TEST_OUTPUT" | grep -cE "bl1039.*\.\.\. ok" || true)
 if [ "$PASSED" -lt 4 ]; then
 echo "FAIL $ROW expected >=4 BL1039 tests to pass, got $PASSED"
 echo "$TEST_OUTPUT" | tail -30
 exit 0
 fi

 # Save test output as evidence.
 EVIDENCE_FILE="$EVIDENCE_DIR/bl1039-launcher-label-centering-$(date +%Y%m%d-%H%M%S).log"
 echo "$TEST_OUTPUT" > "$EVIDENCE_FILE"

 echo "PASS $ROW $PASSED label centering test(s) passed; evidence=$EVIDENCE_FILE"
 exit 0
fi

# ── Live mode: reserved for future pixel-level centering measurement ──
echo "FAIL $ROW live mode not yet implemented (use --headless)"
exit 0