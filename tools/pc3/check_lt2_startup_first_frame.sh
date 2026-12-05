#!/usr/bin/env bash
# LT2 / SC4: startup-to-first-frame from the compositor session log on the test machine.
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Parses the compositor session log for the SC4 first_frame_presented_ms marker.
# Prints PASS or FAIL with evidence path per docs/pc3-checks.md rules.

set -euo pipefail

ROW="LT2"
SESSION_LOG="$HOME/.local/state/sankasi/session.log"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
EVIDENCE="$EVIDENCE_DIR/lt2_startup_first_frame_$(date +%Y%m%d_%H%M%S).txt"
BUDGET_MS=500 # SC4/LT2 budget: launch to first frame must be under this

mkdir -p "$EVIDENCE_DIR"

if [[ ! -f "$SESSION_LOG" ]]; then
 echo "FAIL $ROW session log not found at $SESSION_LOG (compositor may not be running)"
 exit 1
fi

# Look for the SC4 first-frame marker in session log.
# Format: "SC4 first_frame_presented_ms=<N>"
FIRST_FRAME_LINE=$(grep -i 'SC4 first_frame_presented_ms=' "$SESSION_LOG" | tail -1 || true)

if [[ -z "$FIRST_FRAME_LINE" ]]; then
 # Fallback: look for fps_log first entry timestamp vs process start
 FPS_LOG="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/fps_log"
 if [[ -f "$FPS_LOG" ]]; then
 FIRST_FPS_LINE=$(head -1 "$FPS_LOG")
 START_LINE=$(grep -iE 'started|initialized|ready' "$SESSION_LOG" | sed -n 1p || true)
 {
 echo "Row: $ROW"
 echo "Date: $(date -u '+%Y-%m-%d %H:%M UTC')"
 echo "session_log: $SESSION_LOG"
 echo "fps_log: $FPS_LOG"
 echo "first_fps_line: $FIRST_FPS_LINE"
 echo "start_line: $START_LINE"
 echo "Note: no explicit first-frame marker found; manual review of timestamps required"
 } > "$EVIDENCE"
 echo "FAIL $ROW no first-frame marker in session log; evidence at $EVIDENCE for manual review"
 exit 1
 else
 echo "FAIL $ROW no first-frame marker in session log and fps_log not found"
 exit 1
 fi
fi

# Extract the duration in ms from the line.
DURATION_MS=$(echo "$FIRST_FRAME_LINE" | grep -oP 'first_frame_presented_ms=\K[0-9]+' || true)

{
 echo "Row: $ROW"
 echo "Date: $(date -u '+%Y-%m-%d %H:%M UTC')"
 echo "session_log: $SESSION_LOG"
 echo "first_frame_line: $FIRST_FRAME_LINE"
 echo "duration_ms: ${DURATION_MS:-UNKNOWN}"
 echo "budget_ms: $BUDGET_MS"
} > "$EVIDENCE"

if [[ -z "$DURATION_MS" ]]; then
 echo "FAIL $ROW could not parse duration from first-frame line; evidence at $EVIDENCE"
 exit 1
fi

if (( DURATION_MS <= BUDGET_MS )); then
 echo "PASS $ROW $EVIDENCE"
else
 echo "FAIL $ROW startup-to-first-frame=${DURATION_MS}ms exceeds budget ${BUDGET_MS}ms"
fi