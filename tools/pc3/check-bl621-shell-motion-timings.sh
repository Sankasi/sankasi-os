#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine BL621: Shell motion timings — 140 ms hover/focus, 80 ms press/close,
# 220 ms minimize/restore; skipped under Reduce Motion.
#
# Runs the headless unit tests in sankasi-motion that verify:
#   - shell.hover_focus duration is 140 ms (bl604_hover_focus_duration_is_140ms)
#   - shell.press_close duration is 80 ms (bl604_press_close_duration_is_80ms)
#   - window.minimize / window.restore are 220 ms (bl603 tests)
#   - Reduce Motion makes hover/press transitions static
#   - Frame timing samples ≥10 frames across each transition
#
# Usage: ./tools/pc3/check-bl621-shell-motion-timings.sh [--headless|--live]
# Default: headless (unit tests only).

# BL201: use set -u only (not -e) so we can handle failures explicitly
# and always produce PASS/FAIL output instead of silent exit.
set -uo pipefail

ROW="BL621"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

MODE="${1:-headless}"
case "$MODE" in
    --headless) MODE=headless ;;
    --live) MODE=live ;;
esac

# ── Headless mode: run motion timing unit tests ───────────────────────
if [ "$MODE" = "headless" ]; then
    # Run BL604 (hover/focus + press/close) and BL603 (minimize/restore) tests.
    TEST_OUTPUT=$(cargo test -p sankasi-motion bl604 --release 2>&1) || {
        echo "FAIL $ROW motion hover/press timing tests failed"
        echo "$TEST_OUTPUT" | tail -30
        exit 0
    }

    HOVER_PRESS_PASSED=$(echo "$TEST_OUTPUT" | grep -c "bl604.*\.\.\. ok" || true)

    MINIMIZE_OUTPUT=$(cargo test -p sankasi-compositor bl603 --release 2>&1) || {
        echo "FAIL $ROW motion minimize/restore timing tests failed"
        echo "$MINIMIZE_OUTPUT" | tail -30
        exit 0
    }

    MINIMIZE_PASSED=$(echo "$MINIMIZE_OUTPUT" | grep -c "bl603.*\.\.\. ok" || true)
    if [ "$HOVER_PRESS_PASSED" -lt 1 ] || [ "$MINIMIZE_PASSED" -lt 4 ]; then
        echo "FAIL $ROW missing hover/press or minimize/restore coverage (hover/press=$HOVER_PRESS_PASSED minimize=$MINIMIZE_PASSED)"
        exit 0
    fi

    # Actual native button frames and timer retirement, not just registry values.
    SHELL_OUTPUT=$(cargo test -p sankasi-top-bar-native --test bl621_shell_motion --release 2>&1) || {
        echo "FAIL $ROW native shell frame/timer tests failed"
        echo "$SHELL_OUTPUT" | tail -30
        exit 0
    }
    SHELL_PASSED=$(echo "$SHELL_OUTPUT" | grep -c "bl621.*\.\.\. ok" || true)
    if [ "$SHELL_PASSED" -lt 5 ]; then
        echo "FAIL $ROW expected five native frame/timer tests, got $SHELL_PASSED"
        echo "$SHELL_OUTPUT" | tail -30
        exit 0
    fi

    LIVE_OUTPUT=$(cargo test -p sankasi-top-bar-native --bin sankasi-top-bar bl621_live --release 2>&1) || {
        echo "FAIL $ROW persisted live Reduce Motion regression failed"
        echo "$LIVE_OUTPUT" | tail -30
        exit 0
    }
    LIVE_PASSED=$(echo "$LIVE_OUTPUT" | grep -c "bl621_live.*\.\.\. ok" || true)
    if [ "$LIVE_PASSED" -lt 1 ]; then
        echo "FAIL $ROW persisted live Reduce Motion test was not run"
        exit 0
    fi

    FRAME_OUTPUT=$(cargo test -p sankasi-compositor --lib bl621 --release 2>&1) || {
        echo "FAIL $ROW compositor presentation/pixel regression failed"
        echo "$FRAME_OUTPUT" | tail -30
        exit 0
    }
    FRAME_PASSED=$(echo "$FRAME_OUTPUT" | grep -c "bl621.*\.\.\. ok" || true)
    if [ "$FRAME_PASSED" -lt 3 ]; then
        echo "FAIL $ROW expected three compositor pixel/cache/timer tests, got $FRAME_PASSED"
        exit 0
    fi
    RESUME_OUTPUT=$(cargo test -p sankasi-top-bar-native --test bl621_reduce_motion_resume --release 2>&1) || {
        echo "FAIL $ROW reduced hover/focus resumed after preference changed"
        echo "$RESUME_OUTPUT" | tail -30
        exit 0
    }
    RESUME_PASSED=$(echo "$RESUME_OUTPUT" | grep -c "bl621.*\.\.\. ok" || true)
    if [ "$RESUME_PASSED" -lt 1 ]; then
        echo "FAIL $ROW reduced highlight resume test was not run"
        exit 0
    fi

    TOTAL=$((HOVER_PRESS_PASSED + MINIMIZE_PASSED + SHELL_PASSED + LIVE_PASSED + FRAME_PASSED + RESUME_PASSED))
    if [ "$TOTAL" -lt 15 ]; then
        echo "FAIL $ROW expected >=15 motion timing tests to pass, got $TOTAL"
        exit 0
    fi

    # Save test output as evidence.
    EVIDENCE_FILE="$EVIDENCE_DIR/bl621-shell-motion-timings-$(date +%Y%m%d-%H%M%S).log"
    {
        echo "=== BL604 hover/focus + press/close tests ==="
        echo "$TEST_OUTPUT"
        echo ""
        echo "=== BL603 minimize/restore tests ==="
        echo "$MINIMIZE_OUTPUT"
        echo ""
        echo "=== BL621 native shell frames and timer ==="
        echo "$SHELL_OUTPUT"
        echo ""
        echo "=== BL621 persisted live Reduce Motion ==="
        echo "$LIVE_OUTPUT"
        echo ""
        echo "=== BL621 compositor presentation frames, cache and pixels ==="
        echo "$FRAME_OUTPUT"
        echo ""
        echo "=== BL621 reduced hover/focus stays settled ==="
        echo "$RESUME_OUTPUT"
    } > "$EVIDENCE_FILE"

    echo "PASS $ROW $TOTAL motion timing tests passed (hover/press=$HOVER_PRESS_PASSED minimize=$MINIMIZE_PASSED native=$SHELL_PASSED live=$LIVE_PASSED compositor=$FRAME_PASSED resume=$RESUME_PASSED); evidence=$EVIDENCE_FILE"
    exit 0
fi

# ── Live mode: reserved for future frame-timing capture verification ──
echo "FAIL $ROW live mode not yet implemented (use --headless)"
exit 0