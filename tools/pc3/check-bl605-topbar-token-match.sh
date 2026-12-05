#!/usr/bin/env bash
# BL605: Top bar token match — verify the rendered top bar background
# colour matches the title_bar token from the deployed theme file, not
# a hard-coded legacy value. Complements check-bl605-banned-tokens.sh
# (absence of banned hex) by positively asserting the correct token is used.
# Standalone the test machine check per tools/pc3/CHECK-RULES.md.
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS BL605 <evidence_path> or FAIL BL605 <reason>
set -euo pipefail

SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"

ROW="BL605"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
mkdir -p "$EVIDENCE_DIR"

TOKEN_FILE="/data/sk-design-ref/themes/sankasi-themes.json"
if [ ! -f "$TOKEN_FILE" ]; then
    echo "FAIL $ROW token file not found: $TOKEN_FILE"
    exit 0
fi

# Extract the dark theme's title_bar token (hex string like "#1E1D1B").
EXPECTED_HEX=$(python3 -I -c "
import json, sys
try:
    data = json.load(open('$TOKEN_FILE'))
    # Navigate to dark theme title_bar token
    themes = data if isinstance(data, dict) else {}
    dark = themes.get('dark', themes.get('Obsidian Black', {}))
    tokens = dark.get('tokens', dark.get('color', dark))
    tb = tokens.get('title_bar', tokens.get('panel', ''))
    print(tb.upper().strip() if isinstance(tb, str) else '')
except Exception as e:
    print('', file=sys.stderr)
" 2>/dev/null || true)

if [ -z "$EXPECTED_HEX" ]; then
    echo "FAIL $ROW could not extract title_bar token from $TOKEN_FILE"
    exit 0
fi

# Take a fresh screenshot.
BEFORE_COUNT=$(ls -1 "$HOME/Pictures/Screenshots"/Screenshot*.png 2>/dev/null | wc -l)
/usr/local/bin/sk-press Print

FOUND=""
for i in $(seq 1 50); do
    AFTER_COUNT=$(ls -1 "$HOME/Pictures/Screenshots"/Screenshot*.png 2>/dev/null | wc -l)
    if [ "$AFTER_COUNT" -gt "$BEFORE_COUNT" ]; then
        FOUND=$(ls -1t "$HOME/Pictures/Screenshots"/Screenshot*.png 2>/dev/null | head -1)
        break
    fi
    sleep 0.1
done

if [ -z "$FOUND" ] || [ ! -f "$FOUND" ]; then
    echo "FAIL $ROW screenshot not captured after Print key"
    exit 0
fi

EVIDENCE_PATH="$EVIDENCE_DIR/bl605-topbar-token-match-$(date +%Y%m%d-%H%M%S).txt"

# Sample the top bar region (top 28 px) and compute average RGB, then
# compare against the expected token colour. Allow ±8 per channel for
# anti-aliasing and compression artefacts.
RESULT=$(python3 -I -c "
import sys
try:
    from PIL import Image
except ImportError:
    print('FAIL $ROW python3-pillow not installed')
    sys.exit(0)

img = Image.open('$FOUND').convert('RGB')
w, h = img.size
bar_h = min(28, h // 4)
region = img.crop((0, 0, w, bar_h))
pixels = list(region.getdata())
n = len(pixels)
if n == 0:
    print('FAIL $ROW empty top bar region')
    sys.exit(0)

avg_r = sum(p[0] for p in pixels) // n
avg_g = sum(p[1] for p in pixels) // n
avg_b = sum(p[2] for p in pixels) // n

expected = '$EXPECTED_HEX'.lstrip('#')
if len(expected) != 6:
    print(f'FAIL $ROW invalid token hex: $EXPECTED_HEX')
    sys.exit(0)
exp_r = int(expected[0:2], 16)
exp_g = int(expected[2:4], 16)
exp_b = int(expected[4:6], 16)

tolerance = 8
dr = abs(avg_r - exp_r)
dg = abs(avg_g - exp_g)
db = abs(avg_b - exp_b)

if dr <= tolerance and dg <= tolerance and db <= tolerance:
    print(f'PASS $ROW top bar avg ({avg_r},{avg_g},{avg_b}) matches token $EXPECTED_HEX ({exp_r},{exp_g},{exp_b}) within ±{tolerance}')
else:
    print(f'FAIL $ROW top bar avg ({avg_r},{avg_g},{avg_b}) does not match token $EXPECTED_HEX ({exp_r},{exp_g},{exp_b}); deltas ({dr},{dg},{db}) exceed ±{tolerance}')
" 2>&1)

echo "$RESULT" > "$EVIDENCE_PATH"
echo "$RESULT"
exit 0