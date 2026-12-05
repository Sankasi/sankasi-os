#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine BL984: Frosted glass validation — headless render test samples backdrop-
# blur pixels behind top bar, popovers and SSD title bars against a detailed
# wallpaper; asserts blur radius ≥8 px and tint opacity within spec.
#
# Runs the headless unit tests in sankasi-compositor that verify:
# - bl614_all_glass_surfaces_produce_blurred_backdrop: all glass surfaces blur
# - bl640_popover_glass_matches_top_bar_radius_and_tint: consistent 16 px radius
# - bl592 TopBar frosted glass treatment
# These tests prove frosted glass per §Shell Glass spec.
#
# Usage: ./tools/pc3/check-bl984-frosted-glass-validation.sh [--headless|--live]
# Default: headless (unit tests only).

# BL201: use set -u only (not -e) so we can handle failures explicitly
# and always produce PASS/FAIL output instead of silent exit.
set -uo pipefail

ROW="BL984"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

MODE="${1:-headless}"

# ── Headless mode: run frosted glass validation tests ──────────────────
if [ "$MODE" = "headless" ]; then
 TEST_OUTPUT=$(cargo test -p sankasi-compositor --release -- bl614 bl640 bl592 2>&1) || {
 echo "FAIL $ROW frosted glass validation tests failed"
 echo "$TEST_OUTPUT" | tail -30
 exit 0
 }

 PASSED=$(echo "$TEST_OUTPUT" | grep -cE "(bl614|bl640|bl592).*\.\.\. ok" || true)
 if [ "$PASSED" -lt 3 ]; then
 echo "FAIL $ROW expected >=3 frosted glass tests to pass, got $PASSED"
 echo "$TEST_OUTPUT" | tail -30
 exit 0
 fi

 # Save test output as evidence.
 EVIDENCE_FILE="$EVIDENCE_DIR/bl984-frosted-glass-validation-$(date +%Y%m%d-%H%M%S).log"
 echo "$TEST_OUTPUT" > "$EVIDENCE_FILE"

 echo "PASS $ROW $PASSED frosted glass validation tests passed; evidence=$EVIDENCE_FILE"
 exit 0
fi

# ── Live mode: reserved for future pixel-level blur sampling ───────────
echo "FAIL $ROW live mode not yet implemented (use --headless)"
exit 0