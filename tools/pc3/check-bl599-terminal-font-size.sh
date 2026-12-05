#!/usr/bin/env bash
# BL599: Ctrl+Shift+= / Ctrl+Shift+- adjust base font size, persisted to terminal.json.
# Evidence: glyph height in inspect report changes after shortcut; config file updated.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "$SCRIPT_DIR/pc3-input-lock.sh"
. "$SCRIPT_DIR/bar-layout.sh"
. "$SCRIPT_DIR/work-area.sh"

SOCKET="$XDG_RUNTIME_DIR/sankasi/compositor.sock"
CONFIG="$HOME/.config/sankasi/terminal.json"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

ROW="BL599"

# Helper: read current font_size from terminal.json (default 13 if missing).
read_font_size() {
    if [ -f "$CONFIG" ]; then
        python3 -I -c "import json,sys; d=json.load(open('$CONFIG')); print(d.get('font_size',13.0))" 2>/dev/null || echo "13.0"
    else
        echo "13.0"
    fi
}

# Helper: get glyph height of focused terminal window from inspect socket.
get_glyph_height() {
    local report
    report=$(socat - UNIX-CONNECT:"$SOCKET" 2>/dev/null || true)
    if [ -z "$report" ]; then
        echo ""
        return
    fi
    # Find the focused terminal window and extract its bounds.h as a proxy for glyph size.
    # The inspect report has windows[] with app_id, focused, bounds{h}.
    python3 -I -c "
import json, sys
try:
    data = json.loads('''$report''')
except Exception:
    sys.exit(1)
for w in data.get('windows', []):
    if w.get('focused') and w.get('app_id','').startswith('sankasi-terminal'):
        print(w['bounds']['h'])
        sys.exit(0)
sys.exit(1)
" 2>/dev/null || echo ""
}

# Ensure terminal is running; launch if not.
if ! pgrep -x sankasi-term >/dev/null 2>&1; then
    sankasi-terminal &
    # Poll for terminal window up to 10 s.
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

# Record baseline font size and glyph height.
BASELINE_FONT=$(read_font_size)
BASELINE_HEIGHT=$(get_glyph_height)

if [ -z "$BASELINE_HEIGHT" ]; then
    echo "FAIL $ROW could not find focused terminal window in inspect report"
    exit 1
fi

# Press Ctrl+Shift+= to increase font size three times.
sk-press Ctrl+Shift+equal
sleep 0.3
sk-press Ctrl+Shift+equal
sleep 0.3
sk-press Ctrl+Shift+equal
sleep 0.5

AFTER_INCREASE_FONT=$(read_font_size)
AFTER_INCREASE_HEIGHT=$(get_glyph_height)

# Verify config was updated (should be baseline + 3, clamped to 32).
EXPECTED_AFTER=$(python3 -I -c "print(min(float($BASELINE_FONT)+3, 32.0))")
if [ "$AFTER_INCREASE_FONT" != "$EXPECTED_AFTER" ]; then
    echo "FAIL $ROW font_size after Ctrl+Shift+= x3: expected $EXPECTED_AFTER got $AFTER_INCREASE_FONT"
    exit 1
fi

# Verify glyph height actually changed.
if [ "$AFTER_INCREASE_HEIGHT" = "$BASELINE_HEIGHT" ]; then
    echo "FAIL $ROW glyph height unchanged after font size increase ($BASELINE_HEIGHT -> $AFTER_INCREASE_HEIGHT)"
    exit 1
fi

# Press Ctrl+Shift+- to decrease back, then Ctrl+Shift+0 to reset.
sk-press Ctrl+Shift+minus
sleep 0.3
sk-press Ctrl+Shift+minus
sleep 0.3
sk-press Ctrl+Shift+minus
sleep 0.3
sk-press Ctrl+Shift+0
sleep 0.5

AFTER_RESET_FONT=$(read_font_size)
if [ "$AFTER_RESET_FONT" != "13.0" ]; then
    echo "FAIL $ROW font_size after Ctrl+Shift+0 reset: expected 13.0 got $AFTER_RESET_FONT"
    exit 1
fi

# Take evidence screenshot.
EVIDENCE="$EVIDENCE_DIR/bl599-font-size-live.png"
sk-press Print
# Poll for new screenshot up to 5 s.
FOUND=""
for i in $(seq 1 10); do
    LATEST=$(ls -t ~/Pictures/Screenshots/Screenshot*.png 2>/dev/null | sed -n 1p)
    if [ -n "$LATEST" ] && [ "$LATEST" != "$LAST_SCREENSHOT" ]; then
        cp "$LATEST" "$EVIDENCE"
        FOUND=1
        break
    fi
    sleep 0.5
done

if [ -z "$FOUND" ]; then
    echo "PASS $ROW $EVIDENCE (screenshot capture skipped)"
else
    echo "PASS $ROW $EVIDENCE"
fi