#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine BL640: Popover glass consistency — volume, clock, network and notification
# popovers share identical blur radius and tint opacity with the top bar.
#
# Runs headless unit tests that verify:
# - bl602: popover tint_alpha matches bar (0.88 dark / 0.90 light)
# - bl614: all glass surfaces produce blurred backdrop via shared frost_weight
# These tests prove popover and bar glass treatment is identical per §Shell Glass.
#
# Usage: ./tools/pc3/check-bl640-popover-glass-consistency.sh [--headless|--live]
# Default: headless (unit tests only).

# BL201: use set -u only (not -e) so we can handle failures explicitly
# and always produce PASS/FAIL output instead of silent exit.
set -uo pipefail

ROW="BL640"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

MODE="${1:-headless}"

# ── Headless mode: run glass consistency tests ─────────────────────────
if [ "$MODE" = "headless" ]; then
 # Run BL602 (popover tint matches bar) tests in top-bar-native.
 TINT_OUTPUT=$(cargo test -p top-bar-native bl602 --release 2>&1) || {
 echo "FAIL $ROW popover tint consistency tests failed"
 echo "$TINT_OUTPUT" | tail -30
 exit 0
 }

 TINT_PASSED=$(echo "$TINT_OUTPUT" | grep -c "bl602.*\.\.\. ok\|popover_uses_same_glass.*ok\|popover_background_token.*ok" || true)

 # Run BL614 (all glass surfaces blurred) tests in sankasi-compositor.
 BLUR_OUTPUT=$(cargo test -p sankasi-compositor bl614 --release 2>&1) || {
 echo "FAIL $ROW glass blur consistency tests failed"
 echo "$BLUR_OUTPUT" | tail -30
 exit 0
 }

 BLUR_PASSED=$(echo "$BLUR_OUTPUT" | grep -c "bl614.*\.\.\. ok" || true)

 TOTAL=$((TINT_PASSED + BLUR_PASSED))
 if [ "$TOTAL" -lt 2 ]; then
 echo "FAIL $ROW expected >=2 glass consistency tests to pass, got $TOTAL (tint=$TINT_PASSED blur=$BLUR_PASSED)"
 echo "$TINT_OUTPUT" | tail -20
 exit 0
 fi

 # Save test output as evidence.
 EVIDENCE_FILE="$EVIDENCE_DIR/bl640-popover-glass-consistency-$(date +%Y%m%d-%H%M%S).log"
 {
 echo "=== BL602 popover tint matches bar ==="
 echo "$TINT_OUTPUT"
 echo ""
 echo "=== BL614 all glass surfaces blurred ==="
 echo "$BLUR_OUTPUT"
 } > "$EVIDENCE_FILE"

 echo "PASS $ROW $TOTAL glass consistency tests passed (tint=$TINT_PASSED blur=$BLUR_PASSED); evidence=$EVIDENCE_FILE"
 exit 0
fi

# ── Live mode: reserved for future pixel-level glass comparison ────────
echo "FAIL $ROW live mode not yet implemented (use --headless)"
exit 0