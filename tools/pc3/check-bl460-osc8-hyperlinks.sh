#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine BL460: OSC 8 hyperlink tracking in terminal state
#
# Verifies that the terminal's OSC 8 hyperlink parsing works correctly by
# running the headless unit tests that exercise start, end, params, initial
# state and OSC 7 isolation. These tests prove the compositor-side state
# machine tracks hyperlink regions without requiring a live Wayland session.
#
# Usage: ./tools/pc3/check-bl460-osc8-hyperlinks.sh [--headless|--live]
# Default: headless (unit tests only; live mode reserved for future
# pixel-level verification of rendered hyperlink underlines).

# BL201: use set -u only (not -e) so we can handle failures explicitly
# and always produce PASS/FAIL output instead of silent exit.
set -uo pipefail

ROW="BL460"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

MODE="${1:-headless}"

# ── Headless mode: run terminal OSC 8 hyperlink unit tests ─────────────
if [ "$MODE" = "headless" ]; then
    TEST_OUTPUT=$(cargo test -p sankasi-terminal bl460 --release 2>&1) || {
        echo "FAIL $ROW terminal OSC 8 hyperlink tests failed"
        echo "$TEST_OUTPUT" | tail -30
        exit 0
    }

    # Count passing tests — expect at least 5 (start, end, params, initial, osc7).
    PASSED=$(echo "$TEST_OUTPUT" | grep -c "bl460.*\.\.\. ok" || true)
    if [ "$PASSED" -lt 5 ]; then
        echo "FAIL $ROW expected >=5 OSC 8 tests to pass, got $PASSED"
        echo "$TEST_OUTPUT" | tail -30
        exit 0
    fi

    # Save test output as evidence.
    EVIDENCE_FILE="$EVIDENCE_DIR/bl460-osc8-hyperlinks-$(date +%Y%m%d-%H%M%S).log"
    echo "$TEST_OUTPUT" > "$EVIDENCE_FILE"

    echo "PASS $ROW $PASSED OSC 8 hyperlink tests passed; evidence=$EVIDENCE_FILE"
    exit 0
fi

# ── Live mode: reserved for future pixel-level hyperlink rendering check ──
echo "FAIL $ROW live mode not yet implemented (use --headless)"
exit 0