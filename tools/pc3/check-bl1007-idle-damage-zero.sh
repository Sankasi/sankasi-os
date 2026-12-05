#!/bin/bash
# BL1007: SC2 damage tracking validation — idle desktop with no windows renders
# exactly 0 composed frames per second for 5 consecutive seconds; headless test
# asserts fps_log shown=0 composed=0.
#
# Runs the headless unit tests in sankasi-compositor that verify:
# - bl1007_idle_desktop_records_zero_composed_frames
# - bl1007_five_consecutive_idle_seconds_all_report_zero
# - bl1007_idle_fps_log_line_format_has_zero_counters
# These tests prove SC2 damage tracking correctly reports zero composition when idle.
#
# Usage: ./tools/pc3/check-bl1007-idle-damage-zero.sh [--headless|--live]
# Default: headless (unit tests only).

set -uo pipefail

ROW="BL1007"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

MODE="${1:-headless}"

# ── Headless mode: run damage stats idle tests ────────────────────────
if [ "$MODE" = "headless" ]; then
    TEST_OUTPUT=$(cargo test -p sankasi-compositor --release -- bl1007 2>&1) || {
        echo "FAIL $ROW idle damage tests failed"
        echo "$TEST_OUTPUT" | tail -30
        exit 0
    }

    PASSED=$(echo "$TEST_OUTPUT" | grep -cE "bl1007.*\.\.\. ok" || true)
    if [ "$PASSED" -lt 3 ]; then
        echo "FAIL $ROW expected >=3 BL1007 tests to pass, got $PASSED"
        echo "$TEST_OUTPUT" | tail -30
        exit 0
    fi

    # Save test output as evidence.
    EVIDENCE_FILE="$EVIDENCE_DIR/bl1007-idle-damage-zero-$(date +%Y%m%d-%H%M%S).log"
    echo "$TEST_OUTPUT" > "$EVIDENCE_FILE"

    echo "PASS $ROW $PASSED idle damage tests passed; evidence=$EVIDENCE_FILE"
    exit 0
fi

# ── Live mode: reserved for future real-compositor idle measurement ───
echo "FAIL $ROW live mode not yet implemented (use --headless)"
exit 0