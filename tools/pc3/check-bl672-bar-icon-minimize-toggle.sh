#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine BL672: WN5 bar icon minimize toggle — clicking the focused app icon in
# the top bar minimizes it; clicking again restores. Headless tests verify
# click-active-minimizes, click-minimized-restores, and focused-window picking.
#
# Runs the headless unit tests in top-bar-native that verify:
# - wn5_click_active_icon_triggers_minimize
# - wn5_click_minimized_icon_triggers_restore
# - wn5_click_inactive_non_minimized_icon_triggers_activate
# - bl657_click_minimizes_then_restores_then_minimizes_again
# - bl672_icon_picks_the_focused_window_of_the_app
# These tests prove the bar icon minimize/restore toggle per §Top Bar spec.
#
# Usage: ./tools/pc3/check-bl672-bar-icon-minimize-toggle.sh [--headless|--live]
# Default: headless (unit tests only).

# BL201: use set -u only (not -e) so we can handle failures explicitly
# and always produce PASS/FAIL output instead of silent exit.
set -uo pipefail

ROW="BL672"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

MODE="${1:-headless}"

# ── Headless mode: run bar icon minimize toggle tests ──────────────────
if [ "$MODE" = "headless" ]; then
 TEST_OUTPUT=$(cargo test -p top-bar-native --release -- wn5 bl657 bl672 2>&1) || {
 echo "FAIL $ROW bar icon minimize toggle tests failed"
 echo "$TEST_OUTPUT" | tail -30
 exit 0
 }

 PASSED=$(echo "$TEST_OUTPUT" | grep -cE "(wn5|bl657|bl672).*\.\.\. ok" || true)
 if [ "$PASSED" -lt 4 ]; then
 echo "FAIL $ROW expected >=4 minimize toggle tests to pass, got $PASSED"
 echo "$TEST_OUTPUT" | tail -30
 exit 0
 fi

 # Save test output as evidence.
 EVIDENCE_FILE="$EVIDENCE_DIR/bl672-bar-icon-minimize-toggle-$(date +%Y%m%d-%H%M%S).log"
 echo "$TEST_OUTPUT" > "$EVIDENCE_FILE"

 echo "PASS $ROW $PASSED minimize toggle tests passed; evidence=$EVIDENCE_FILE"
 exit 0
fi

# ── Live mode: reserved for future click-event-driven verification ─────
echo "FAIL $ROW live mode not yet implemented (use --headless)"
exit 0