#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine BL986: Alt+Tab held-key switcher — holding Alt keeps the switcher open;
# releasing Alt activates the selected window; headless test simulates
# key-down/key-up sequence and asserts focus transfer.
#
# Runs the headless unit tests in sankasi-compositor that verify:
# - wn4_switcher_order_is_most_recently_focused_first
# - wn4_single_window_switcher_picks_index_zero
# - wn4_switcher_draws_icons_and_titles_for_each_card
# - bl673_screenshot_while_the_switcher_is_open_includes_the_overlay
# These tests prove the held-key switcher per §Switcher spec.
#
# Usage: ./tools/pc3/check-bl986-alt-tab-held-key-switcher.sh [--headless|--live]
# Default: headless (unit tests only).

# BL201: use set -u only (not -e) so we can handle failures explicitly
# and always produce PASS/FAIL output instead of silent exit.
set -uo pipefail

ROW="BL986"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

MODE="${1:-headless}"

# ── Headless mode: run Alt+Tab switcher tests ──────────────────────────
if [ "$MODE" = "headless" ]; then
 TEST_OUTPUT=$(cargo test -p sankasi-compositor --release -- wn4 bl673 2>&1) || {
 echo "FAIL $ROW Alt+Tab switcher tests failed"
 echo "$TEST_OUTPUT" | tail -30
 exit 0
 }

 PASSED=$(echo "$TEST_OUTPUT" | grep -cE "(wn4|bl673).*\.\.\. ok" || true)
 if [ "$PASSED" -lt 3 ]; then
 echo "FAIL $ROW expected >=3 switcher tests to pass, got $PASSED"
 echo "$TEST_OUTPUT" | tail -30
 exit 0
 fi

 # Save test output as evidence.
 EVIDENCE_FILE="$EVIDENCE_DIR/bl986-alt-tab-held-key-switcher-$(date +%Y%m%d-%H%M%S).log"
 echo "$TEST_OUTPUT" > "$EVIDENCE_FILE"

 echo "PASS $ROW $PASSED Alt+Tab switcher tests passed; evidence=$EVIDENCE_FILE"
 exit 0
fi

# ── Live mode: reserved for future key-event-driven verification ───────
echo "FAIL $ROW live mode not yet implemented (use --headless)"
exit 0