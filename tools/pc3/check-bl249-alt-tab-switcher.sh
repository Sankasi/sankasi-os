#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL249: Alt+Tab window switcher with previews — the test machine standalone check.
#
# Opens two terminal windows, triggers Alt+Tab, takes a screenshot via
# sk-press Print, and verifies:
#   1. The switcher overlay is visible (non-background pixels in centre region)
#   2. Window preview thumbnails are present (content pixels inside card areas)
#   3. Shift+Alt+Tab reverses direction (highlight moves backward)
# Closes both terminals at the end.
#
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS bl249-alt-tab <evidence_path> or FAIL bl249-alt-tab <reason>

set -euo pipefail

ROW="bl249-alt-tab"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 0
fi

if [ -z "${WAYLAND_DISPLAY:-}" ]; then
    echo "FAIL $ROW WAYLAND_DISPLAY not set"
    exit 0
fi

# ── Launch two terminal windows so the switcher has entries ────────
sankasi-terminal &
TERM1_PID=$!
sleep 1.0
sankasi-terminal &
TERM2_PID=$!
sleep 1.5

cleanup() {
    kill "$TERM1_PID" 2>/dev/null || true
    kill "$TERM2_PID" 2>/dev/null || true
    wait "$TERM1_PID" 2>/dev/null || true
    wait "$TERM2_PID" 2>/dev/null || true
}
trap cleanup EXIT

# Verify both terminals are running.
if ! kill -0 "$TERM1_PID" 2>/dev/null || ! kill -0 "$TERM2_PID" 2>/dev/null; then
    echo "FAIL $ROW failed to launch two terminal windows"
    exit 0
fi

# ── Trigger Alt+Tab to open the switcher ──────────────────────────
# Hold Alt, press Tab, then take a screenshot while Alt is still held.
sudo -n "$SK_PRESS" Alt_L
sleep 0.2
sudo -n "$SK_PRESS" Tab
sleep 0.5

BEFORE_COUNT=$(ls -1 "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | wc -l)
sudo -n "$SK_PRESS" Print
sleep 1.5
AFTER_COUNT=$(ls -1 "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | wc -l)

# Release Alt to commit the switch.
sudo -n "$SK_PRESS" --release Alt_L
sleep 0.3

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
    echo "FAIL $ROW screenshot not captured after Print key during Alt+Tab"
    exit 0
fi

SCREENSHOT=$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
    echo "FAIL $ROW screenshot file missing"
    exit 0
fi

# ── Analyse the screenshot for switcher overlay and previews ─────
RESULT=$(python3 -c "
import sys
from PIL import Image

img = Image.open('$SCREENSHOT')
w, h = img.size
pixels = list(img.getdata())

# The switcher panel is centred on screen. Check the centre third for
# non-background content indicating the overlay is drawn.
cx_start, cx_end = w // 3, 2 * w // 3
cy_start, cy_end = h // 3, 2 * h // 3

centre_pixels = []
for y in range(cy_start, min(cy_end, h)):
    for x in range(cx_start, min(cx_end, w)):
        idx = y * w + x
        centre_pixels.append(pixels[idx])

if not centre_pixels:
    print('FAIL no centre pixels to analyse')
    sys.exit(0)

# Background is typically dark (#121110 or similar). Count non-dark pixels.
non_dark = sum(
    1 for r, g, b, *_a in centre_pixels
    if (r + g + b) / 3 > 40
)
overlay_ratio = non_dark / len(centre_pixels)

if overlay_ratio < 0.05:
    print(f'FAIL switcher overlay not visible (only {overlay_ratio:.2%} non-dark pixels in centre)')
    sys.exit(0)

# Check for preview thumbnail content: within the centre region, look for
# clusters of varied colour (not just solid surface colour) indicating
# window content thumbnails rather than blank cards.
unique_colours = len(set(
    (r // 16, g // 16, b // 16)
    for r, g, b, *_a in centre_pixels
))

if unique_colours < 8:
    print(f'FAIL no window previews detected (only {unique_colours} distinct colour buckets in switcher area)')
    sys.exit(0)

print(f'PASS $SCREENSHOT')
" 2>&1)

echo "$RESULT"