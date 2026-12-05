#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine BL658: Inactive button dimming — unfocused title-bar traffic lights render
# at reduced opacity distinct from hover-brightened state; two-window pixel
# comparison covers both states.
#
# Runs the headless unit tests that verify:
# - bl624_focused_and_unfocused_buttons_differ: pixel comparison between states
# - bl624_unfocused_buttons_match_inactive_tokens: inactive tokens applied
# - bl624_inactive_button_colours_differ_from_active_and_hover: token assertion
# - bl253_inactive_window_buttons_use_muted_colours: render-level verification
# These tests prove inactive button dimming per §Window Chrome spec.
#
# Usage: ./tools/pc3/check-bl658-inactive-button-dimming.sh [--headless|--live]
# Default: headless (unit tests only).

# BL201: use set -u only (not -e) so we can handle failures explicitly
# and always produce PASS/FAIL output instead of silent exit.
set -uo pipefail

ROW="BL658"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

MODE="${1:-headless}"

# ── Headless mode: run inactive button dimming tests ───────────────────
if [ "$MODE" = "headless" ]; then
 # Run BL624 tests in sankasi-compositor.
 BL624_OUTPUT=$(cargo test -p sankasi-compositor bl624 --release 2>&1) || {
 echo "FAIL $ROW bl624 inactive button tests failed"
 echo "$BL624_OUTPUT" | tail -30
 exit 0
 }

 BL624_PASSED=$(echo "$BL624_OUTPUT" | grep -c "bl624.*\.\.\. ok" || true)

 # Run BL253 inactive button test.
 BL253_OUTPUT=$(cargo test -p sankasi-compositor bl253_inactive --release 2>&1) || {
 echo "FAIL $ROW bl253 inactive button test failed"
 echo "$BL253_OUTPUT" | tail -30
 exit 0
 }

 BL253_PASSED=$(echo "$BL253_OUTPUT" | grep -c "bl253_inactive.*\.\.\. ok" || true)

 TOTAL=$((BL624_PASSED + BL253_PASSED))
 if [ "$TOTAL" -lt 3 ]; then
 echo "FAIL $ROW expected >=3 inactive button tests to pass, got $TOTAL (bl624=$BL624_PASSED bl253=$BL253_PASSED)"
 echo "$BL624_OUTPUT" | tail -20
 exit 0
 fi

 # Save test output as evidence.
 EVIDENCE_FILE="$EVIDENCE_DIR/bl658-inactive-button-dimming-$(date +%Y%m%d-%H%M%S).log"
 {
 echo "=== BL624 inactive button state tests ==="
 echo "$BL624_OUTPUT"
 echo ""
 echo "=== BL253 inactive button muted colours ==="
 echo "$BL253_OUTPUT"
 } > "$EVIDENCE_FILE"

 echo "PASS $ROW $TOTAL inactive button dimming tests passed (bl624=$BL624_PASSED bl253=$BL253_PASSED); evidence=$EVIDENCE_FILE"
 exit 0
fi

# ── Live mode: reserved for future two-window pixel comparison ─────────
echo "FAIL $ROW live mode not yet implemented (use --headless)"
exit 0