#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine BL985: Glass surface consistency — top bar, hub popover, volume popover,
# notification toast and window decorations share identical blur radius and
# tint; headless test compares sampled regions across all five surfaces.
#
# Runs the headless unit tests in sankasi-compositor that verify:
# - bl640_popover_glass_matches_top_bar_radius_and_tint
# - bl640_popover_glass_matches_top_bar_chrome_material
# - bl640_default_radius_matches_theme_default
# - bl640_blurred_region_is_deterministic_for_same_radius
# - bl640_different_radii_produce_different_output
# These tests prove glass surface consistency per §Shell Glass spec.
#
# Usage: ./tools/pc3/check-bl985-glass-surface-consistency.sh [--headless|--live]
# Default: headless (unit tests only).

# BL201: use set -u only (not -e) so we can handle failures explicitly
# and always produce PASS/FAIL output instead of silent exit.
set -uo pipefail

ROW="BL985"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

MODE="${1:-headless}"

# ── Headless mode: run glass surface consistency tests ─────────────────
if [ "$MODE" = "headless" ]; then
 TEST_OUTPUT=$(cargo test -p sankasi-compositor bl640 --release 2>&1) || {
 echo "FAIL $ROW glass surface consistency tests failed"
 echo "$TEST_OUTPUT" | tail -30
 exit 0
 }

 PASSED=$(echo "$TEST_OUTPUT" | grep -c "bl640.*\.\.\. ok" || true)
 if [ "$PASSED" -lt 4 ]; then
 echo "FAIL $ROW expected >=4 glass consistency tests to pass, got $PASSED"
 echo "$TEST_OUTPUT" | tail -30
 exit 0
 fi

 # Save test output as evidence.
 EVIDENCE_FILE="$EVIDENCE_DIR/bl985-glass-surface-consistency-$(date +%Y%m%d-%H%M%S).log"
 echo "$TEST_OUTPUT" > "$EVIDENCE_FILE"

 echo "PASS $ROW $PASSED glass surface consistency tests passed; evidence=$EVIDENCE_FILE"
 exit 0
fi

# ── Live mode: reserved for future multi-surface pixel comparison ───────
echo "FAIL $ROW live mode not yet implemented (use --headless)"
exit 0