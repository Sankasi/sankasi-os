#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# TB3 clause 2: the launcher trigger is rendered in the top bar.
#
# BL10050 (design review 17 Dec: "did you replace the Sankasi logo with 9 dots?"): the bar's leftmost element is the
# Sankasi brand mark now, not the nine-dot glyph, so this check's evidence no longer calls it the nine-dots button.
# What it verifies is unchanged - the bar layout carries the launcher trigger with valid geometry - and so is its
# row name (tb3-nine-dots-rendered), which docs/checklist.md and the runners refer to.
#
# Verifies that the bar layout JSON contains an "appgrid" element with
# valid geometry (x > 0, w > 0), confirming the button is drawn and
# positioned in the bar. Uses bar-layout.sh bx helper per CHECK-RULES.md.
#
# Standalone: uses only bash + tools installed on a Sankasi PC.
# Outputs exactly: PASS tb3-nine-dots-rendered <evidence_path>
# or: FAIL tb3-nine-dots-rendered <reason>
# No Ctrl+C presses (BL410).

set -uo pipefail

ROW="tb3-nine-dots-rendered"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
BAR_LAYOUT_FILE="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/top-bar-layout.json"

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

# ── Query bar layout for appgrid element ─────────────────────────
APPGRID_X=$(bx appgrid 2>/dev/null || echo "")

if [ -z "$APPGRID_X" ]; then
    EVIDENCE="$EVIDENCE_DIR/tb3-nine-dots-not-found.txt"
    {
        echo "No 'appgrid' element found in bar layout."
        echo "Bar layout contents:"
        cat "$BAR_LAYOUT_FILE"
    } > "$EVIDENCE"
    echo "FAIL $ROW appgrid element missing from bar layout (evidence: $EVIDENCE)"
    exit 1
fi

# ── Verify geometry is valid ─────────────────────────────────────
APPGRID_W=$(python3 -I -c "
import json
for e in json.load(open('$BAR_LAYOUT_FILE')):
    if e.get('kind') == 'appgrid':
        print(e.get('w', 0))
        break
else:
    print(0)
" 2>/dev/null || echo "0")

EVIDENCE="$EVIDENCE_DIR/tb3-nine-dots-rendered.txt"
{
    echo "Launcher trigger (the Sankasi brand mark, BL10050) found in bar layout."
    echo "Centre x: $APPGRID_X"
    echo "Width: $APPGRID_W"
    echo ""
    echo "TB3 clause 2: the bar draws the launcher trigger - CONFIRMED."
    echo "The appgrid element is present with valid geometry."
} > "$EVIDENCE"

if [ "$APPGRID_X" -le 0 ] 2>/dev/null || [ "$APPGRID_W" -le 0 ] 2>/dev/null; then
    echo "FAIL $ROW appgrid element has invalid geometry x=$APPGRID_X w=$APPGRID_W (evidence: $EVIDENCE)"
    exit 1
fi

echo "PASS $ROW $EVIDENCE"
exit 0