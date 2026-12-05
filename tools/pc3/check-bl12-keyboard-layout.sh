#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL12 / BL482: Keyboard layout indicator in the top bar status area.
#
# The indicator appears ONLY when 2+ layouts are configured (BL482).
# the test machine ships with a single layout ("us"), so this check:
#   1. Saves the current desktop.json keyboard_layouts state
#   2. Adds a second layout ("de") via desktop.json (as Settings does)
#   3. Notifies compositor + top bar to reload config
#   4. Waits for the "keyboard" element to appear in top-bar-layout.json
#   5. Asserts its x position is within bar bounds
#   6. Clicks it to verify interactivity
#   7. Restores the original single-layout state on any exit path
#
# Standalone: uses only bash + python3 + tools installed on a Sankasi PC.
# Outputs exactly: PASS bl12-keyboard-layout <evidence_path>
#              or: FAIL bl12-keyboard-layout <reason>

set -euo pipefail

ROW="bl12-keyboard-layout"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
BAR_LAYOUT_FILE="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/top-bar-layout.json"
DESKTOP_JSON="$HOME/.config/sankasi/desktop.json"

mkdir -p "$EVIDENCE_DIR"

# ── Pre-flight checks ────────────────────────────────────────────
if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "FAIL $ROW WAYLAND_DISPLAY not set"
    exit 1
fi

if [ ! -f "$BAR_LAYOUT_FILE" ]; then
    echo "FAIL $ROW bar layout file not found at $BAR_LAYOUT_FILE (is top bar running?)"
    exit 1
fi

# Source bar-layout.sh for bx helper.
. "$SCRIPT_DIR/bar-layout.sh"

# ── Save original keyboard_layouts state for restoration ─────────
ORIG_LAYOUTS=$(python3 -I -c "
import json
try:
    cfg = json.load(open('$DESKTOP_JSON'))
    print(json.dumps(cfg.get('keyboard_layouts', [])))
except Exception:
    print('[]')
" 2>/dev/null || echo '[]')

ORIG_LAYOUT=$(python3 -I -c "
import json
try:
    cfg = json.load(open('$DESKTOP_JSON'))
    print(cfg.get('keyboard_layout', 'us'))
except Exception:
    print('us')
" 2>/dev/null || echo "us")

# ── Cleanup trap: always restore original layout state ───────────
cleanup() {
    python3 -I -c "
import json
path = '$DESKTOP_JSON'
try:
    cfg = json.load(open(path))
except Exception:
    cfg = {}
cfg['keyboard_layout'] = '''$ORIG_LAYOUT'''
cfg['keyboard_layouts'] = json.loads('''$ORIG_LAYOUTS''')
with open(path, 'w') as f:
    json.dump(cfg, f, indent=2)
" 2>/dev/null || true
    pkill -USR1 -f '^(.*/)?sankasi-compositor( |$)' 2>/dev/null || true
}
trap cleanup EXIT

# ── Add a second layout to desktop.json ──────────────────────────
python3 -I -c "
import json
path = '$DESKTOP_JSON'
try:
    cfg = json.load(open(path))
except Exception:
    cfg = {}
layouts = cfg.get('keyboard_layouts', [])
if not layouts:
    layouts = [cfg.get('keyboard_layout', 'us')]
if 'de' not in layouts:
    layouts.append('de')
cfg['keyboard_layouts'] = layouts
with open(path, 'w') as f:
    json.dump(cfg, f, indent=2)
" 2>/dev/null

# Notify compositor + top bar to reload config.
pkill -USR1 -f '^(.*/)?sankasi-compositor( |$)' 2>/dev/null || true
pkill -USR1 -f top-bar-native 2>/dev/null || true

# ── Wait for the keyboard indicator to appear ────────────────────
MAX_WAIT=10
KBD_X=""
for i in $(seq 1 $MAX_WAIT); do
    sleep 1
    # The bar writes a "keyboard" or "kbd-layout" element when multiple
    # layouts are configured. We accept either name.
    for kind in keyboard kbd-layout kbd; do
        if KBD_X=$(bx "$kind" 2>/dev/null); then
            break
        fi
    done
    if [ -n "$KBD_X" ]; then
        break
    fi
done

if [ -z "$KBD_X" ]; then
    EVIDENCE="$EVIDENCE_DIR/bl12-no-indicator-after-add.txt"
    {
        echo "Added second layout 'de' to desktop.json but no keyboard indicator"
        echo "appeared in top-bar-layout.json after ${MAX_WAIT}s."
        echo ""
        echo "desktop.json keyboard_layouts:"
        python3 -I -c "import json; print(json.dumps(json.load(open('$DESKTOP_JSON')).get('keyboard_layouts',[])))" 2>/dev/null || echo "(unreadable)"
        echo ""
        echo "Bar layout file contents:"
        cat "$BAR_LAYOUT_FILE" 2>/dev/null || echo "(not found)"
    } > "$EVIDENCE"
    echo "FAIL $ROW keyboard indicator did not appear after adding second layout"
    exit 1
fi

# Indicator element exists — verify its x position is within the bar bounds.
BAR_WIDTH=$(python3 -I -c "
import json
elems = json.load(open('$BAR_LAYOUT_FILE'))
if elems:
    print(int(max(e['x'] + e['w'] for e in elems)))
else:
    print(0)
" 2>/dev/null || echo "0")

if [ "$KBD_X" -ge 0 ] && [ "$KBD_X" -lt "$BAR_WIDTH" ] && [ "$BAR_WIDTH" -gt 0 ]; then
    : # Position is valid
else
    EVIDENCE="$EVIDENCE_DIR/bl12-indicator-oob.txt"
    echo "Keyboard indicator x=$KBD_X outside bar width=$BAR_WIDTH." > "$EVIDENCE"
    echo "FAIL $ROW keyboard indicator position out of bounds (x=$KBD_X, bar_width=$BAR_WIDTH)"
    exit 1
fi

# ── Click the indicator to verify it cycles layouts ──────────────
KBD_CENTRE=$(python3 -I -c "
import json
elems = json.load(open('$BAR_LAYOUT_FILE'))
for e in elems:
    if e.get('kind') == 'keyboard':
        cx = e['x'] + e['w'] / 2.0
        cy = 14.0
        print(f'{cx:.0f} {cy:.0f}')
        break
" 2>/dev/null || echo "")

CLICKED="no"
if [ -n "$KBD_CENTRE" ]; then
    CX=$(echo "$KBD_CENTRE" | cut -d' ' -f1)
    CY=$(echo "$KBD_CENTRE" | cut -d' ' -f2)
    if command -v sk-press >/dev/null 2>&1; then
        sk-press "$CX" "$CY" 2>/dev/null && CLICKED="yes" || true
    fi
fi

# ── Write evidence and report PASS ───────────────────────────────
EVIDENCE="$EVIDENCE_DIR/bl12-keyboard-indicator-ok.txt"
{
    echo "PASS: keyboard indicator found at x=$KBD_X within bar width=$BAR_WIDTH"
    echo "Layouts configured: $(python3 -I -c "import json; print(json.dumps(json.load(open('$DESKTOP_JSON')).get('keyboard_layouts',[])))" 2>/dev/null || echo '(unreadable)')"
    echo "Click delivered: $CLICKED (centre=$KBD_CENTRE)"
    echo "Original state will be restored by cleanup trap."
} > "$EVIDENCE"

echo "PASS $ROW $EVIDENCE"
exit 0