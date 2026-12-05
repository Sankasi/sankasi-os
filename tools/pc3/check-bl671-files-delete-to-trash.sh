#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine BL671: CA2/BL156 Delete moves the file to Trash (freedesktop trash spec)
# and the trash check must print PASS/FAIL.
#
# Runs the headless unit tests in sankasi-files that verify:
# - bl156_typeahead_delete_trashes_reproduces_pc3_check_sequence
# - trash_header_button_asks_then_erases_only_on_confirm
# - trash_sidebar_menu_has_empty_trash_and_it_opens_the_same_sheet
# These tests prove delete-to-trash per freedesktop trash spec.
#
# Usage: ./tools/pc3/check-bl671-files-delete-to-trash.sh [--headless|--live]
# Default: headless (unit tests only).

# BL201: use set -u only (not -e) so we can handle failures explicitly
# and always produce PASS/FAIL output instead of silent exit.
set -uo pipefail

ROW="BL671"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

MODE="${1:-headless}"

# ── Headless mode: run files delete-to-trash tests ─────────────────────
if [ "$MODE" = "headless" ]; then
 TEST_OUTPUT=$(cargo test -p sankasi-files --release -- bl156 trash 2>&1) || {
 echo "FAIL $ROW files delete-to-trash tests failed"
 echo "$TEST_OUTPUT" | tail -30
 exit 0
 }

 PASSED=$(echo "$TEST_OUTPUT" | grep -cE "(bl156|trash).*\.\.\. ok" || true)
 if [ "$PASSED" -lt 3 ]; then
 echo "FAIL $ROW expected >=3 delete-to-trash tests to pass, got $PASSED"
 echo "$TEST_OUTPUT" | tail -30
 exit 0
 fi

 # Save test output as evidence.
 EVIDENCE_FILE="$EVIDENCE_DIR/bl671-files-delete-to-trash-$(date +%Y%m%d-%H%M%S).log"
 echo "$TEST_OUTPUT" > "$EVIDENCE_FILE"

 echo "PASS $ROW $PASSED delete-to-trash tests passed; evidence=$EVIDENCE_FILE"
 exit 0
fi

# ── Live mode: reserved for future filesystem-level trash verification ─
echo "FAIL $ROW live mode not yet implemented (use --headless)"
exit 0