#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL223: Terminal transcript START marker — standalone the test machine measured verification.
#
# Launches sankasi-terminal with SANKASI_TERM_TRANSCRIPT set to a temp file,
# types a command, exits the terminal, and verifies the transcript file
# contains the START marker. Cleans up at end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl223-terminal-transcript <evidence_path> or FAIL bl223-terminal-transcript <reason>

set -euo pipefail

ROW="bl223-terminal-transcript"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
TRANSCRIPT_FILE="$HOME/bl223-transcript-test.log"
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
for ch in e c h o space h e l l o; do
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

# Close the terminal gracefully via Ctrl+D (EOF) or Alt+F4.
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
 echo "FAIL $ROW transcript file exists but does not contain START marker $SCREENSHOT"
 else
 echo "FAIL $ROW transcript file exists but does not contain START marker"
 fi
fi