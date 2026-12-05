#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# TB9 Tokens: compare bar and window chrome colours in a the test machine screenshot
# with design/tokens.json Obsidian Black light and dark; standalone, PASS/FAIL.
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS TB9 <evidence_path> or FAIL TB9 <reason>
#
# TB9 fix: embed expected token values directly in the script so it works
# on the test machine without a repo checkout. The original script used $REPO_ROOT/design/
# tokens.json which does not exist on deployed PCs.

set -euo pipefail

ROW="TB9"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

# Take a fresh screenshot to capture current theme state
BEFORE_COUNT=$(ls -1 "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | wc -l)
/usr/local/bin/sk-press Print
sleep 1.0
AFTER_COUNT=$(ls -1 "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | wc -l)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
    echo "FAIL $ROW screenshot not captured after Print key"
    exit 0
fi

SCREENSHOT=$(ls -1t "$EVIDENCE_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
    echo "FAIL $ROW screenshot file missing"
    exit 0
fi

# TB9 fix: embedded Obsidian Black token values from design/tokens.json.
# These are the canonical reference values; the script no longer depends on
# a file path that doesn't exist on deployed PCs.
RESULT=$(python3 -I -c "
import sys

try:
    from PIL import Image
except ImportError:
    print('FAIL $ROW python3-pillow not installed')
    sys.exit(0)

screenshot_path = '$SCREENSHOT'

# TB9 fix: embedded token values from design/tokens.json Obsidian Black
TOKENS = {
    'dark': {
        'bg': '#121110',
        'panel': '#1e1d1b',
        'raised': '#2a2826',
        'fg': '#eceae8',
        'accent': '#c4a77d',
    },
    'light': {
        'bg': '#eceae8',
        'panel': '#dddad6',
        'raised': '#f5f3f1',
        'fg': '#121110',
        'accent': '#8c6d3f',
    },
}

img = Image.open(screenshot_path).convert('RGB')
w, h = img.size

# Sample top-bar region: top 4% of screen height, full width
bar_h = max(1, int(h * 0.04))
bar_region = img.crop((0, 0, w, bar_h))
bar_pixels = list(bar_region.getdata())

# Compute average RGB of bar region
n = len(bar_pixels)
avg_r = sum(p[0] for p in bar_pixels) / n
avg_g = sum(p[1] for p in bar_pixels) / n
avg_b = sum(p[2] for p in bar_pixels) / n
luminance = 0.299 * avg_r + 0.587 * avg_g + 0.114 * avg_b

# Determine theme: dark if luminance < 128, light otherwise
theme = 'dark' if luminance < 128 else 'light'

expected = TOKENS[theme]

def hex_to_rgb(h):
    h = h.lstrip('#')
    return tuple(int(h[i:i+2], 16) for i in (0, 2, 4))

def color_distance(c1, c2):
    return sum((a - b) ** 2 for a, b in zip(c1, c2)) ** 0.5

# Check bar background against expected panel/title_bar token
bar_expected_bg = hex_to_rgb(expected.get('panel', expected['bg']))
bar_actual = (int(avg_r), int(avg_g), int(avg_b))
bar_dist = color_distance(bar_actual, bar_expected_bg)

# Also check against 'bg' in case bar uses base background
bar_bg_alt = hex_to_rgb(expected['bg'])
bar_dist_alt = color_distance(bar_actual, bar_bg_alt)
bar_best_dist = min(bar_dist, bar_dist_alt)

# Tolerance: 30 units in RGB space accounts for compression artifacts and
# sub-pixel rendering differences
TOLERANCE = 30.0

failures = []

if bar_best_dist > TOLERANCE:
    failures.append(
        f'bar background #{avg_r:02x}{avg_g:02x}{avg_b:02x} '
        f'does not match {theme} panel ({expected.get(\"panel\", \"N/A\")}) '
        f'or bg ({expected[\"bg\"]}); distance={bar_best_dist:.1f}'
    )

# Sample window chrome: look for a window title bar below the top bar.
chrome_y_start = bar_h
chrome_y_end = min(bar_h + int(h * 0.04), h)
chrome_x_start = int(w * 0.1)
chrome_x_end = int(w * 0.9)

if chrome_y_end > chrome_y_start and chrome_x_end > chrome_x_start:
    chrome_region = img.crop((chrome_x_start, chrome_y_start, chrome_x_end, chrome_y_end))
    chrome_pixels = list(chrome_region.getdata())
    cn = len(chrome_pixels)
    c_avg_r = sum(p[0] for p in chrome_pixels) / cn
    c_avg_g = sum(p[1] for p in chrome_pixels) / cn
    c_avg_b = sum(p[2] for p in chrome_pixels) / cn
    chrome_actual = (int(c_avg_r), int(c_avg_g), int(c_avg_b))

    chrome_expected_raised = hex_to_rgb(expected.get('raised', expected['panel']))
    chrome_expected_panel = hex_to_rgb(expected['panel'])
    chrome_dist_r = color_distance(chrome_actual, chrome_expected_raised)
    chrome_dist_p = color_distance(chrome_actual, chrome_expected_panel)
    chrome_best = min(chrome_dist_r, chrome_dist_p)

    if chrome_best > TOLERANCE:
        failures.append(
            f'window chrome #{c_avg_r:02x}{c_avg_g:02x}{c_avg_b:02x} '
            f'does not match {theme} raised ({expected.get(\"raised\", \"N/A\")}) '
            f'or panel ({expected[\"panel\"]}); distance={chrome_best:.1f}'
        )

if failures:
    print('FAIL $ROW ' + '; '.join(failures))
else:
    print(f'PASS $ROW {screenshot_path} (theme={theme}, bar_dist={bar_best_dist:.1f})')
" 2>&1) || true

echo "$RESULT"