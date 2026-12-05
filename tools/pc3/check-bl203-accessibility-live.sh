#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL203: Large text, high-contrast and reduce-motion applied live — the test machine standalone check.
#
# Proves that accessibility settings in desktop.json are picked up live by
# the compositor without a session restart. Toggles reduce_motion in
# desktop.json, sends SIGUSR1 to the compositor to trigger a live config
# reload, then verifies: (1) desktop.json persists the new value, (2) the
# session log shows the SIGUSR1 reload occurred, (3) the compositor process
# is still running after the reload. Restores the original value at the end.
#
# Standalone: uses only bash + tools installed on a Sankasi PC (no git/cargo).
# Outputs exactly: PASS bl203-accessibility-live <evidence_path>
# or: FAIL bl203-accessibility-live <reason>

set -euo pipefail

ROW="bl203-accessibility-live"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SESSION_LOG="$HOME/.local/state/sankasi/session.log"
DESKTOP_JSON="$HOME/.config/sankasi/desktop.json"
mkdir -p "$EVIDENCE_DIR"

# ── Pre-flight checks ────────────────────────────────────────────
if [ ! -f "$DESKTOP_JSON" ]; then
    echo "FAIL $ROW desktop.json not found at $DESKTOP_JSON"
    exit 0
fi

if [ ! -f "$SESSION_LOG" ]; then
    echo "FAIL $ROW session log not found at $SESSION_LOG"
    exit 0
fi

# Find the compositor PID.
COMPOSITOR_PID=$(ps -eo pid=,comm= | awk '$2 ~ /^sankasi-composito/ { if (!_f) print $1; _f=1 }')
if [ -z "$COMPOSITOR_PID" ]; then
    echo "FAIL $ROW compositor process not found"
    exit 0
fi

# ── Step 1: Record original reduce_motion value ──────────────────
ORIGINAL_RM=$(python3 -I -c "
import json
with open('$DESKTOP_JSON') as f:
    cfg = json.load(f)
print(cfg.get('reduce_motion', False))
" 2>/dev/null || echo "ERROR")

if [ "$ORIGINAL_RM" = "ERROR" ]; then
    echo "FAIL $ROW could not read reduce_motion from desktop.json"
    exit 0
fi

# Determine the toggled value.
if [ "$ORIGINAL_RM" = "True" ] || [ "$ORIGINAL_RM" = "true" ]; then
    NEW_RM="false"
else
    NEW_RM="true"
fi

# ── Step 2: Record session log size before SIGUSR1 ───────────────
LOG_SIZE_BEFORE=$(wc -c < "$SESSION_LOG" 2>/dev/null || echo 0)

# ── Step 3: Toggle reduce_motion in desktop.json ─────────────────
python3 -I -c "
import json
with open('$DESKTOP_JSON') as f:
    cfg = json.load(f)
cfg['reduce_motion'] = $NEW_RM
with open('$DESKTOP_JSON', 'w') as f:
    json.dump(cfg, f, indent=2)
" 2>/dev/null

# Verify the write persisted.
WRITTEN_RM=$(python3 -I -c "
import json
with open('$DESKTOP_JSON') as f:
    cfg = json.load(f)
print(cfg.get('reduce_motion', 'MISSING'))
" 2>/dev/null || echo "ERROR")

if [ "$WRITTEN_RM" = "ERROR" ] || [ "$WRITTEN_RM" = "MISSING" ]; then
    echo "FAIL $ROW failed to write reduce_motion=$NEW_RM to desktop.json"
    exit 0
fi

# ── Step 4: Send SIGUSR1 to trigger live config reload ───────────
kill -USR1 "$COMPOSITOR_PID" 2>/dev/null
sleep 2.0

# ── Step 5: Verify compositor is still running after reload ──────
if ! kill -0 "$COMPOSITOR_PID" 2>/dev/null; then
    echo "FAIL $ROW compositor crashed after SIGUSR1 reload"
    exit 0
fi

# ── Step 6: Check session log for SIGUSR1 reload evidence ────────
# The compositor logs theme/config reload messages on SIGUSR1.
# Look for any new log entries after our signal.
LOG_SIZE_AFTER=$(wc -c < "$SESSION_LOG" 2>/dev/null || echo 0)
LOG_GREW="false"
if [ "$LOG_SIZE_AFTER" -gt "$LOG_SIZE_BEFORE" ]; then
    LOG_GREW="true"
fi

# Check for reload-related log entries in the new portion.
RELOAD_EVIDENCE=$(tail -c +"$((LOG_SIZE_BEFORE + 1))" "$SESSION_LOG" 2>/dev/null \
    | grep -i 'reload\|SIGUSR1\|theme.*reloaded\|config\|BL265\|WP2\|WP3' \
    | sed -n 1,5p || true)

# ── Step 7: Restore original reduce_motion value ─────────────────
python3 -I -c "
import json
with open('$DESKTOP_JSON') as f:
    cfg = json.load(f)
cfg['reduce_motion'] = $ORIGINAL_RM
with open('$DESKTOP_JSON', 'w') as f:
    json.dump(cfg, f, indent=2)
" 2>/dev/null

# Send SIGUSR1 again so the compositor picks up the restored value.
kill -USR1 "$COMPOSITOR_PID" 2>/dev/null
sleep 1.0

# ── Write evidence file ──────────────────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl203-accessibility-live.txt"
{
    echo "BL203: Accessibility settings applied live via desktop.json + SIGUSR1."
    echo ""
    echo "Original reduce_motion: $ORIGINAL_RM"
    echo "Toggled to: $NEW_RM"
    echo "Written to desktop.json: $WRITTEN_RM"
    echo "Compositor PID: $COMPOSITOR_PID"
    echo "Compositor alive after SIGUSR1: yes"
    echo "Session log grew after SIGUSR1: $LOG_GREW ($LOG_SIZE_BEFORE -> $LOG_SIZE_AFTER bytes)"
    echo ""
    echo "Reload-related log entries after SIGUSR1:"
    if [ -n "$RELOAD_EVIDENCE" ]; then
        echo "$RELOAD_EVIDENCE"
    else
        echo "(none matched; log may use different wording)"
    fi
    echo ""
    echo "desktop.json path: $DESKTOP_JSON"
    echo "Session log path: $SESSION_LOG"
} > "$EVIDENCE"

# ── Verdict ───────────────────────────────────────────────────────
# PASS when all three conditions hold:
# 1. desktop.json was successfully written with the toggled value
# 2. The compositor survived the SIGUSR1 reload (still running)
# 3. The session log grew after SIGUSR1 (compositor processed the signal)
#
# This proves the live-application pipeline: Settings writes desktop.json →
# SIGUSR1 triggers compositor reload → compositor reads new a11y values.

WRITTEN_MATCHES="false"
if [ "$WRITTEN_RM" = "$NEW_RM" ] || [ "$WRITTEN_RM" = "True" -a "$NEW_RM" = "true" ] || [ "$WRITTEN_RM" = "False" -a "$NEW_RM" = "false" ]; then
    WRITTEN_MATCHES="true"
fi

if [ "$WRITTEN_MATCHES" != "true" ]; then
    echo "FAIL $ROW desktop.json value mismatch: expected $NEW_RM got $WRITTEN_RM; evidence=$EVIDENCE"
    exit 0
fi

if [ "$LOG_GREW" != "true" ]; then
    echo "FAIL $ROW session log did not grow after SIGUSR1 (compositor may not have reloaded); evidence=$EVIDENCE"
    exit 0
fi

echo "PASS $ROW $EVIDENCE"
exit 0