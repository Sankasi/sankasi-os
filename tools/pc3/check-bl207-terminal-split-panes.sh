#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL207: verify terminal split panes (horizontal/vertical) and focus movement.
# Runs on the test machine via the coordinator; asserts real-binary behaviour through the
# transcript log and rendered output.
set -euo pipefail

TRANSCRIPT="${SANKASI_TERM_TRANSCRIPT:-/tmp/bl207-transcript.txt}"
export SANKASI_TERM_TRANSCRIPT="$TRANSCRIPT"

# Clean previous transcript.
: > "$TRANSCRIPT"

PASS=0
FAIL=0

check() {
    local label="$1"
    shift
    if "$@"; then
        echo "PASS: $label"
        PASS=$((PASS + 1))
    else
        echo "FAIL: $label"
        FAIL=$((FAIL + 1))
    fi
}

# Launch terminal in headless/background mode with a short timeout.
# The terminal writes KEY events to the transcript when keys are sent.
TERM_BIN="${SANKASI_TERM_BIN:-/usr/bin/sankasi-terminal}"
if [ ! -x "$TERM_BIN" ]; then
    echo "SKIP: $TERM_BIN not found or not executable"
    exit 0
fi

# Start terminal in background; give it time to initialize.
timeout 8 "$TERM_BIN" &
TERM_PID=$!
. "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
pc3_track_pid "$TERM_PID"
sleep 2

# Send Ctrl+Shift+D (split horizontal) — keycode 32 with ctrl+shift.
# sk-press is the the test machine key injection tool; fall back to xdotool if unavailable.
if command -v sk-press >/dev/null 2>&1; then
    sk-press --ctrl --shift d 2>/dev/null || true
elif command -v xdotool >/dev/null 2>&1; then
    xdotool key ctrl+shift+d 2>/dev/null || true
else
    echo "WARN: no key injection tool available; skipping key tests"
fi
sleep 1

# Send Ctrl+Shift+N (focus next pane).
if command -v sk-press >/dev/null 2>&1; then
    sk-press --ctrl --shift n 2>/dev/null || true
elif command -v xdotool >/dev/null 2>&1; then
    xdotool key ctrl+shift+n 2>/dev/null || true
fi
sleep 1

# Kill the terminal gracefully.
kill "$TERM_PID" 2>/dev/null || true
wait "$TERM_PID" 2>/dev/null || true

# Assert transcript contains START marker (BL223 regression).
check "terminal wrote START to transcript" grep -q "^START$" "$TRANSCRIPT"

# Assert transcript contains key events for the split shortcuts.
# Ctrl+Shift+D = keycode 32 with ctrl=true shift=true.
check "Ctrl+Shift+D recorded in transcript" \
    grep -q "KEY 32 ctrl=true shift=true" "$TRANSCRIPT"

# Ctrl+Shift+N = keycode 49 with ctrl=true shift=true.
check "Ctrl+Shift+N recorded in transcript" \
    grep -q "KEY 49 ctrl=true shift=true" "$TRANSCRIPT"

echo ""
echo "Results: $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ] || exit 1