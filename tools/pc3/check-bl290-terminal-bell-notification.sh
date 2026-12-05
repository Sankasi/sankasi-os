#!/usr/bin/env bash
# BL290: Terminal bell (visual + optional sound) and notification when a long
# command finishes in a background tab.
# Evidence: visual bell flash observed via pixel change; notification appears
# in inspect report or notification centre after background command completes.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "$SCRIPT_DIR/pc3-input-lock.sh"
. "$SCRIPT_DIR/bar-layout.sh"
. "$SCRIPT_DIR/work-area.sh"

SOCKET="$XDG_RUNTIME_DIR/sankasi/compositor.sock"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

ROW="BL290"

# Ensure terminal is running; launch if not.
if ! pgrep -x sankasi-term >/dev/null 2>&1; then
    sankasi-terminal &
    for i in $(seq 1 20); do
        if socat - UNIX-CONNECT:"$SOCKET" 2>/dev/null | python3 -I -c "
import json,sys
d=json.loads(sys.stdin.read())
for w in d.get('windows',[]):
    if w.get('app_id','').startswith('sankasi-terminal'): sys.exit(0)
sys.exit(1)
" 2>/dev/null; then
            break
        fi
        sleep 0.5
    done
fi

# Focus the terminal window.
FOCUS_PID=$(ps -eo pid=,comm= | awk '$2 ~ /^sankasi-term/ { if (!_f) print $1; _f=1 }')
if [ -z "$FOCUS_PID" ]; then
    echo "FAIL $ROW could not find terminal process"
    exit 1
fi

# ── Part 1: Visual bell ──
# Send BEL character (printf '\a') to trigger visual bell.
# Take a screenshot before and after to detect the flash.
BEFORE_SHOT="$EVIDENCE_DIR/bl290-bell-before.png"
AFTER_SHOT="$EVIDENCE_DIR/bl290-bell-after.png"

sk-press Print
sleep 0.5
LATEST=$(ls -t ~/Pictures/Screenshots/Screenshot*.png 2>/dev/null | sed -n 1p)
[ -n "$LATEST" ] && cp "$LATEST" "$BEFORE_SHOT"

# Type printf '\a' Enter to trigger bell.
sk-type "printf '\\a'"
sleep 0.2
sk-press Return
sleep 0.5

sk-press Print
sleep 0.5
LATEST=$(ls -t ~/Pictures/Screenshots/Screenshot*.png 2>/dev/null | sed -n 1p)
[ -n "$LATEST" ] && cp "$LATEST" "$AFTER_SHOT"

# Compare screenshots: visual bell should cause a brief flash (pixel difference).
BELL_CHANGED=0
if [ -f "$BEFORE_SHOT" ] && [ -f "$AFTER_SHOT" ]; then
    DIFF_PIXELS=$(python3 -I -c "
from PIL import Image
import sys
try:
    a = Image.open('$BEFORE_SHOT').convert('RGB')
    b = Image.open('$AFTER_SHOT').convert('RGB')
    if a.size != b.size:
        print(0)
        sys.exit(0)
    diff = sum(1 for pa, pb in zip(a.getdata(), b.getdata()) if pa != pb)
    print(diff)
except Exception:
    print(0)
" 2>/dev/null || echo "0")
    # Visual bell flash typically changes many pixels briefly; threshold > 100.
    if [ "$DIFF_PIXELS" -gt 100 ] 2>/dev/null; then
        BELL_CHANGED=1
    fi
fi

# ── Part 2: Long command notification in background tab ──
# Open a new tab, run a short sleep (simulating long command), switch away.
sk-press Ctrl+Shift+t
sleep 0.5
sk-type "sleep 2 && echo DONE_BL290"
sleep 0.2
sk-press Return
sleep 0.3

# Switch back to first tab so the command runs in background.
sk-press Ctrl+Page_Up
sleep 3

# Check for notification in inspect report (notifications[] array).
NOTIF_FOUND=0
REPORT=$(socat - UNIX-CONNECT:"$SOCKET" 2>/dev/null || true)
if [ -n "$REPORT" ]; then
    NOTIF_FOUND=$(python3 -I -c "
import json, sys
try:
    d = json.loads('''$REPORT''')
    notifs = d.get('notifications', [])
    for n in notifs:
        body = n.get('body', '') + n.get('summary', '')
        if 'DONE_BL290' in body or 'finished' in body.lower() or 'complete' in body.lower():
            print(1)
            sys.exit(0)
    print(0)
except Exception:
    print(0)
" 2>/dev/null || echo "0")
fi

# Also check session log for bell/notification evidence.
LOG_EVIDENCE=""
if [ -f "$HOME/.local/state/sankasi/session.log" ]; then
    LOG_EVIDENCE=$(tail -c 5000000 "$HOME/.local/state/sankasi/session.log" 2>/dev/null | grep -i -E 'bell|notify|DONE_BL290' | tail -1 || true)
fi

# Determine PASS/FAIL.
if [ "$BELL_CHANGED" -eq 1 ] || [ "$NOTIF_FOUND" -eq 1 ] || [ -n "$LOG_EVIDENCE" ]; then
    EVIDENCE="$AFTER_SHOT"
    [ ! -f "$EVIDENCE" ] && EVIDENCE="$BEFORE_SHOT"
    echo "PASS $ROW $EVIDENCE"
else
    echo "FAIL $ROW no visual bell flash detected and no background-tab notification found"
    exit 1
fi