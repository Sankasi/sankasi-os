#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/bar-layout.sh"

# BL12: Keyboard layout indicator in the status area — the test machine standalone check.
#
# Verifies that when more than one keyboard layout is configured, the bar
# shows a layout indicator element and clicking it opens the keyboard
# switcher popover (sankasi-keyboard-switcher namespace).
#
# Geometry comes from bar-layout.sh (bx) and the compositor inspect socket
# (bar_popup_ns). No Ctrl+C presses until BL410 is fixed.
#
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS bl12-keyboard-layout <evidence> or FAIL bl12-keyboard-layout <reason>

set -euo pipefail

ROW="bl12-keyboard-layout"
SK_CLICK="${SCRIPT_DIR}/pc3-click.py"

if [ ! -x "$SK_CLICK" ]; then
    echo "FAIL $ROW sk-click.py not found at $SK_CLICK"
    exit 0
fi

if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "FAIL $ROW WAYLAND_DISPLAY not set"
    exit 0
fi

# ── Step 1: verify the bar layout contains a keyboard/layout element ──
LAYOUT_X=$(bx "KeyboardLayout" 2>/dev/null || bx "Layout" 2>/dev/null || echo "")
if [ -z "$LAYOUT_X" ]; then
    # The element kind may be named differently; check raw layout JSON.
    ELEMENT_KIND=$(python3 -I -c "
import json, sys, os
path = os.environ.get('XDG_RUNTIME_DIR', '/run/user/%d' % os.getuid()) + '/sankasi/top-bar-layout.json'
try:
    elems = json.load(open(path))
except Exception:
    sys.exit(1)
for e in elems:
    k = e.get('kind', '')
    if 'keyb' in k.lower() or 'layout' in k.lower():
        print(k); break
else:
    sys.exit(1)
" 2>/dev/null || echo "")
    if [ -z "$ELEMENT_KIND" ]; then
        echo "FAIL $ROW no keyboard layout element in bar layout (only one layout configured or element missing)"
        exit 0
    fi
    LAYOUT_X=$(bx "$ELEMENT_KIND")
fi

# ── Step 2: click the layout indicator to open the switcher popover ──
BAR_Y=14  # centre of 28px bar (look-and-feel.md §1)
sudo -n "$SK_CLICK" "$LAYOUT_X" "$BAR_Y"
sleep 1.0

# ── Step 3: verify the keyboard switcher popover opened ──
POPOVER_NS=$(bar_popup_ns | grep -i "keyboard\|switcher" || true)
if [ -z "$POPOVER_NS" ]; then
    echo "FAIL $ROW keyboard switcher popover did not open after clicking layout indicator at x=$LAYOUT_X"
    exit 0
fi

# ── Step 4: close the popover by pressing Escape ──
sudo -n /usr/local/bin/sk-press Escape 2>/dev/null || true
sleep 0.5

echo "PASS $ROW layout indicator at x=$LAYOUT_X opened popover: $POPOVER_NS"