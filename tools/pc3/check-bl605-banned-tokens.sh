#!/usr/bin/env bash
# BL605: Obsidian Black token audit — verify banned legacy hex colours
# (#121110, #1A1918, #F05A38, #3C231D) do NOT appear as dominant pixels in
# rendered UI regions (top bar, window title bar, settings panel background).
# Standalone the test machine check per tools/pc3/CHECK-RULES.md.
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS BL605 <evidence_path> or FAIL BL605 <reason>
set -euo pipefail

SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"

ROW="BL605"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

# Take a fresh screenshot to capture current theme state.
BEFORE_COUNT=$(ls -1 "$HOME/Pictures/Screenshots"/Screenshot*.png 2>/dev/null | wc -l)
/usr/local/bin/sk-press Print

# Poll for new screenshot up to 5 s (CHECK-RULES.md rule 4).
FOUND=""
for i in $(seq 1 50); do
    AFTER_COUNT=$(ls -1 "$HOME/Pictures/Screenshots"/Screenshot*.png 2>/dev/null | wc -l)
    if [ "$AFTER_COUNT" -gt "$BEFORE_COUNT" ]; then
        FOUND=$(ls -1t "$HOME/Pictures/Screenshots"/Screenshot*.png 2>/dev/null | sed -n 1p)
        break
    fi
    sleep 0.1
done

if [ -z "$FOUND" ] || [ ! -f "$FOUND" ]; then
    echo "FAIL $ROW screenshot not captured after Print key"
    exit 0
fi

SCREENSHOT="$FOUND"
EVIDENCE_PATH="$EVIDENCE_DIR/bl605-banned-tokens-$(date +%Y%m%d-%H%M%S).txt"

# Analyse screenshot for banned legacy colours. Per CHECK-RULES.md rule 11,
# we do NOT judge by non-dark pixel share (Obsidian Black is ~99% dark).
# Instead we sample specific UI regions and assert none of the four banned
# hex values appear as the dominant colour in any sampled region.
RESULT=$(python3 -I -c "
import sys

try:
    from PIL import Image
except ImportError:
    print('FAIL $ROW python3-pillow not installed')
    sys.exit(0)

screenshot_path = '$SCREENSHOT'

# Banned legacy hex values from BL605 / docs/design/look-and-feel.md.
# These must NOT appear as dominant pixels in any UI region.
BANNED = {
    (0x12, 0x11, 0x10),  # #121110 — old bg, replaced by token 'bg'
    (0x1A, 0x19, 0x18),  # #1A1918 — old panel, replaced by token 'panel'
    (0xF0, 0x5A, 0x38),  # #F05A38 — old accent, replaced by token 'accent'
    (0x3C, 0x23, 0x1D),  # #3C231D — old raised, replaced by token 'raised'
}

def hex_of(rgb):
    return '#{:02X}{:02X}{:02X}'.format(*rgb)

img = Image.open(screenshot_path).convert('RGB')
w, h = img.size

# Regions to sample: (name, x1, y1, x2, y2)
regions = [
    ('top-bar',       0,          0,           w,          max(1, int(h * 0.04))),
    ('title-bar',     int(w*0.1), int(h*0.05), int(w*0.6), int(h*0.09)),
    ('panel-bg',      int(w*0.05),int(h*0.15), int(w*0.4), int(h*0.5)),
]

violations = []
for name, x1, y1, x2, y2 in regions:
    region = img.crop((x1, y1, x2, y2))
    pixels = list(region.getdata())
    n = len(pixels)
    if n == 0:
        continue
    # Count occurrences of each banned colour.
    for banned_rgb in BANNED:
        count = sum(1 for p in pixels if p == banned_rgb)
        pct = count * 100.0 / n
        # A banned colour is a violation if it accounts for >2% of the region.
        # This threshold avoids false positives from anti-aliasing noise while
        # catching any region actually painted with the legacy value.
        if pct > 2.0:
            violations.append(f'{name}: {hex_of(banned_rgb)} at {pct:.1f}% ({count}/{n} px)')

if violations:
    print('FAIL $ROW banned legacy colour found: ' + '; '.join(violations))
else:
    print('PASS $ROW $SCREENSHOT')
" 2>&1)

echo "$RESULT" > "$EVIDENCE_PATH"
echo "$RESULT"
exit 0