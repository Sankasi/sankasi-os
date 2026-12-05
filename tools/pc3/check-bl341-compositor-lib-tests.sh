#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# the test machine BL341: Fix known failing compositor lib tests in windows::*, xdg_shell::*,
# and wayland_socket::* modules. Runs cargo test -p sankasi-compositor --lib and
# asserts zero failures in those three module namespaces.
#
# Usage: ./tools/pc3/check-bl341-compositor-lib-tests.sh [--headless|--live]
# Default: headless (unit tests only).

# BL201: use set -u only (not -e) so we can handle failures explicitly
# and always produce PASS/FAIL output instead of silent exit.
set -uo pipefail

ROW="BL341"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

MODE="${1:-headless}"

# ── Headless mode: run compositor lib tests ────────────────────────────
if [ "$MODE" = "headless" ]; then
    TEST_OUTPUT=$(cargo test -p sankasi-compositor --lib 2>&1) || {
        echo "FAIL $ROW compositor lib tests failed to compile or run"
        echo "$TEST_OUTPUT" | tail -30
        exit 0
    }

    # Count failures in the three target modules.
    WINDOWS_FAIL=$(echo "$TEST_OUTPUT" | grep -c "windows::.*FAILED\|windows::.*panicked" || true)
    XDG_FAIL=$(echo "$TEST_OUTPUT" | grep -c "xdg_shell::.*FAILED\|xdg_shell::.*panicked" || true)
    SOCKET_FAIL=$(echo "$TEST_OUTPUT" | grep -c "wayland_socket::.*FAILED\|wayland_socket::.*panicked" || true)
    TOTAL_FAIL=$((WINDOWS_FAIL + XDG_FAIL + SOCKET_FAIL))

    if [ "$TOTAL_FAIL" -gt 0 ]; then
        EVIDENCE_FILE="$EVIDENCE_DIR/bl341-compositor-lib-tests-FAIL-$(date +%Y%m%d-%H%M%S).log"
        echo "$TEST_OUTPUT" > "$EVIDENCE_FILE"
        echo "FAIL $ROW $TOTAL_FAIL failing tests in target modules (windows=$WINDOWS_FAIL xdg_shell=$XDG_FAIL wayland_socket=$SOCKET_FAIL); evidence=$EVIDENCE_FILE"
        exit 0
    fi

    # Save passing output as evidence.
    EVIDENCE_FILE="$EVIDENCE_DIR/bl341-compositor-lib-tests-$(date +%Y%m%d-%H%M%S).log"
    echo "$TEST_OUTPUT" > "$EVIDENCE_FILE"

    PASSED=$(echo "$TEST_OUTPUT" | grep -c "\.\.\. ok" || true)
    echo "PASS $ROW all compositor lib tests pass ($PASSED ok, 0 failures in windows/xdg_shell/wayland_socket); evidence=$EVIDENCE_FILE"
    exit 0
fi

# ── Live mode: not applicable for unit test verification ───────────────
echo "FAIL $ROW live mode not applicable (use --headless)"
exit 0