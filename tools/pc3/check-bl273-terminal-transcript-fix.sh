#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL273: Terminal transcript START marker fix — standalone the test machine measured verification.
#
# Verifies that the BL273 fix resolved the issue where sankasi-terminal
# did not write START to the transcript file. Launches the terminal with
# SANKASI_TERM_TRANSCRIPT set, types a command, exits, and checks the
# transcript contains "START". Cleans up at end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl273-terminal-transcript-fix <evidence_path> or FAIL bl273-terminal-transcript-fix <reason>

set -euo pipefail

ROW="bl273-terminal-transcript-fix"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
TRANSCRIPT_FILE="$HOME/bl273-transcript-test.log"
mkdir -p "$EVIDENCE_DIR"

# ── Set Wayland session environment for plain-ssh execution ────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
    echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
    exit 0
fi

if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 0
fi

# Resolve Terminal binary without cargo/rustc dependency.
TERM_BIN=""
for candidate in \
    "${SANKASI_TERMINAL_BIN:-}" \
    "/usr/bin/sankasi-terminal" \
    "/usr/local/bin/sankasi-terminal"; do
    if [ -n "$candidate" ] && [ -x "$candidate" ]; then
        TERM_BIN="$candidate"
        break
    fi
done

if [ -z "$TERM_BIN" ]; then
    echo "FAIL $ROW sankasi-terminal binary not found"
    exit 0
fi

cleanup() {
    kill "$TERM_PID" 2>/dev/null || true
    wait "$TERM_PID" 2>/dev/null || true
    rm -f "$TRANSCRIPT_FILE" 2>/dev/null || true
}

# Remove any previous transcript file.
rm -f "$TRANSCRIPT_FILE" 2>/dev/null || true

# Launch Terminal with transcript env var set.
SANKASI_TERM_TRANSCRIPT="$TRANSCRIPT_FILE" "$TERM_BIN" &
TERM_PID=$!
trap cleanup EXIT

sleep 2.0

if ! kill -0 "$TERM_PID" 2>/dev/null; then
    echo "FAIL $ROW Terminal did not start"
    exit 0
fi

# Type a simple command so the terminal has activity to record.
for ch in e c h o space t e s t; do
    timeout 5 sudo -n "$SK_PRESS" "$ch" 2>/dev/null || true
    sleep 0.03
done
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 0.5

# Take a screenshot as evidence of the terminal running.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

SCREENSHOT=""
if [ "$AFTER_COUNT" -gt "$BEFORE_COUNT" ]; then
    while IFS= read -r line; do
        SCREENSHOT="${line#* }"
        break
    done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)
fi

# Close the terminal gracefully via Ctrl+D (EOF).
timeout 5 sudo -n "$SK_PRESS" --ctrl d 2>/dev/null || true
sleep 1.0

# If still running, try Alt+F4.
if kill -0 "$TERM_PID" 2>/dev/null; then
    timeout 5 sudo -n "$SK_PRESS" --alt F4 2>/dev/null || true
    sleep 1.0
fi

# Wait for the terminal process to exit so it flushes the transcript.
wait "$TERM_PID" 2>/dev/null || true
sleep 0.5

# Check if the transcript file exists and contains the START marker.
if [ ! -f "$TRANSCRIPT_FILE" ]; then
    if [ -n "$SCREENSHOT" ] && [ -f "$SCREENSHOT" ]; then
        echo "FAIL $ROW transcript file not created ($TRANSCRIPT_FILE missing) $SCREENSHOT"
    else
        echo "FAIL $ROW transcript file not created ($TRANSCRIPT_FILE missing)"
    fi
    exit 0
fi

if grep -q "START" "$TRANSCRIPT_FILE" 2>/dev/null; then
    if [ -n "$SCREENSHOT" ] && [ -f "$SCREENSHOT" ]; then
        echo "PASS $ROW $SCREENSHOT"
    else
        echo "PASS $ROW $TRANSCRIPT_FILE"
    fi
else
    if [ -n "$SCREENSHOT" ] && [ -f "$SCREENSHOT" ]; then
        echo "FAIL $ROW transcript exists but missing START marker (BL273 not fixed) $SCREENSHOT"
    else
        echo "FAIL $ROW transcript exists but missing START marker (BL273 not fixed)"
    fi
fi