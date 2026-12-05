#!/bin/bash
# BL1018: CA5 installer partition preview — visual disk map renders proportional
# bars for existing partitions before confirmation; headless test asserts bar
# segments match fixture disk layout.
#
# Runs the headless unit tests in sankasi-installer that verify:
# - disk_picture_draws_one_segment_per_partition_in_the_danger_colour_when_erasing
# - erase_screen_shows_the_danger_bar_and_the_disk_picture
# These tests prove the partition preview renders correct proportional bars.
#
# Usage: ./tools/pc3/check-bl1018-installer-partition-preview.sh [--headless|--live]
# Default: headless (unit tests only).

set -uo pipefail

ROW="BL1018"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

MODE="${1:-headless}"

# ── Headless mode: run partition preview render tests ─────────────────
if [ "$MODE" = "headless" ]; then
 TEST_OUTPUT=$(cargo test -p sankasi-installer --release -- disk_picture erase_screen 2>&1) || {
 echo "FAIL $ROW partition preview tests failed"
 echo "$TEST_OUTPUT" | tail -30
 exit 0
 }

 PASSED=$(echo "$TEST_OUTPUT" | grep -cE "(disk_picture|erase_screen).*\.\.\. ok" || true)
 if [ "$PASSED" -lt 2 ]; then
 echo "FAIL $ROW expected >=2 BL1018 partition preview tests to pass, got $PASSED"
 echo "$TEST_OUTPUT" | tail -30
 exit 0
 fi

 # Save test output as evidence.
 EVIDENCE_FILE="$EVIDENCE_DIR/bl1018-installer-partition-preview-$(date +%Y%m%d-%H%M%S).log"
 echo "$TEST_OUTPUT" > "$EVIDENCE_FILE"

 echo "PASS $ROW $PASSED partition preview test(s) passed; evidence=$EVIDENCE_FILE"
 exit 0
fi

# ── Live mode: reserved for future QEMU-based partition preview test ──
echo "FAIL $ROW live mode not yet implemented (use --headless)"
exit 0