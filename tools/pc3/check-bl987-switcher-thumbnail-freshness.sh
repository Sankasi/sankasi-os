#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine BL987: Switcher thumbnail freshness — thumbnails update when window
# content changes while switcher is open; headless test modifies window
# content mid-switch and asserts thumbnail reflects change.
#
# Runs the headless unit tests in sankasi-compositor that verify:
# - bl987_thumbnail_updates_when_window_content_changes_mid_switch
# - bl987_multiple_windows_all_thumbnails_update_independently
# These tests prove switcher thumbnail freshness per §Switcher spec.
#
# Usage: ./tools/pc3/check-bl987-switcher-thumbnail-freshness.sh [--headless|--live]
# Default: headless (unit tests only).

# BL201: use set -u only (not -e) so we can handle failures explicitly
# and always produce PASS/FAIL output instead of silent exit.
set -uo pipefail

ROW="BL987"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

MODE="${1:-headless}"

# ── Headless mode: run switcher thumbnail tests ────────────────────────
if [ "$MODE" = "headless" ]; then
 TEST_OUTPUT=$(cargo test -p sankasi-compositor --release -- bl987 2>&1) || {
 echo "FAIL $ROW switcher thumbnail tests failed"
 echo "$TEST_OUTPUT" | tail -30
 exit 0
 }

 PASSED=$(echo "$TEST_OUTPUT" | grep -cE "bl987.*\.\.\. ok" || true)
 if [ "$PASSED" -lt 2 ]; then
 echo "FAIL $ROW expected >=2 BL987 thumbnail tests to pass, got $PASSED"
 echo "$TEST_OUTPUT" | tail -30
 exit 0
 fi

 # Save test output as evidence.
 EVIDENCE_FILE="$EVIDENCE_DIR/bl987-switcher-thumbnail-freshness-$(date +%Y%m%d-%H%M%S).log"
 echo "$TEST_OUTPUT" > "$EVIDENCE_FILE"

 echo "PASS $ROW $PASSED switcher thumbnail tests passed; evidence=$EVIDENCE_FILE"
 exit 0
fi

# ── Live mode: reserved for future mid-switch content modification test ─
echo "FAIL $ROW live mode not yet implemented (use --headless)"
exit 0