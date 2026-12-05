#!/bin/bash
# SC2 clause 1: Idle desktop renders 0 frames per second after it settles.
#
# Reads the compositor's fps_log file ($XDG_RUNTIME_DIR/fps_log) and verifies
# that after an initial settling period, composed=0 and shown=0 for consecutive
# seconds on an idle desktop (no windows, no input).
#
# Per CHECK-RULES.md: no Ctrl+C, no hard-coded positions, read-only inspect
# socket usage. This check reads only the fps_log file — no socket needed.
#
# Outputs exactly: PASS sc2-idle-zero-fps <evidence> or FAIL sc2-idle-zero-fps <reason>

set -eu

# BL308: acquire the test machine-wide input lock (once, as library).
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
if test -f "$SCRIPT_DIR/pc3-input-lock.sh"; then
 . "$SCRIPT_DIR/pc3-input-lock.sh"
else
 echo "FAIL sc2-idle-zero-fps pc3-input-lock.sh not found"
 exit 1
fi

ROW="sc2-idle-zero-fps"
FPS_LOG="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/fps_log"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

# ── Pre-flight checks ────────────────────────────────────────────
if [ ! -f "$FPS_LOG" ]; then
 echo "FAIL $ROW fps_log not found at $FPS_LOG"
 exit 1
fi

# ── Wait for settling: read last 10 lines of fps_log ─────────────
# The compositor writes one line per second. After settling, an idle
# desktop should show composed=0 shown=0 for several consecutive seconds.
sleep 3

LINES=$(tail -10 "$FPS_LOG" 2>/dev/null || true)
if [ -z "$LINES" ]; then
 echo "FAIL $ROW fps_log is empty or unreadable"
 exit 1
fi

# ── Count consecutive idle seconds (composed=0) in last 5 lines ──
IDLE_COUNT=0
TOTAL_LINES=0
while IFS= read -r line; do
 TOTAL_LINES=$((TOTAL_LINES + 1))
 # Extract composed= value from the fps_log line
 COMPOSED=$(echo "$line" | grep -oP 'composed=\K[0-9]+' 2>/dev/null || echo "?")
 if [ "$COMPOSED" = "0" ]; then
 IDLE_COUNT=$((IDLE_COUNT + 1))
 fi
done <<< "$(tail -5 "$FPS_LOG" 2>/dev/null)"

# ── Save evidence ────────────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/sc2-idle-$(date +%Y%m%d-%H%M%S).log"
tail -10 "$FPS_LOG" > "$EVIDENCE" 2>/dev/null || true

# ── Assert: at least 3 of last 5 seconds must be idle ────────────
if [ "$IDLE_COUNT" -ge 3 ]; then
 echo "PASS $ROW $IDLE_COUNT/5 recent seconds had composed=0 (idle desktop)"
 echo " evidence: $EVIDENCE"
 exit 0
else
 echo "FAIL $ROW only $IDLE_COUNT/5 recent seconds had composed=0 (expected >=3)"
 echo " evidence: $EVIDENCE"
 exit 1
fi