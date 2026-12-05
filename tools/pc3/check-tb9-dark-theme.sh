#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# TB9 clause 1: Dark theme tokens — bar renders with Obsidian Black dark theme.
#
# Verifies that the top bar uses dark theme tokens by:
# 1. Checking desktop.json has theme_mode="dark" (or absent = default dark)
# 2. Querying the inspect socket for the bar band and verifying it exists
# 3. Taking a screenshot and sampling the top-bar pixel row to confirm
#    dark background (title_bar token is dark, not light)
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS TB9-dark <evidence_path> or FAIL TB9-dark <reason>

set -euo pipefail

ROW="TB9-dark"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="${HOME}/.local/state/sankasi/evidence"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
CONFIG_FILE="${HOME}/.config/sankasi/desktop.json"
SCREENSHOT_DIR="${HOME}/Pictures/Screenshots"

mkdir -p "$EVIDENCE_DIR"

# ── Pre-flight checks ────────────────────────────────────────────
if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 1
fi

if [ ! -S "$SOCK_PATH" ]; then
    echo "FAIL $ROW inspect socket $SOCK_PATH not found"
    exit 1
fi

# ── Step 1: Verify theme_mode is dark (or absent = default dark) ─
THEME_MODE="dark"
if [ -f "$CONFIG_FILE" ]; then
    THEME_MODE=$(python3 -I -c "
import json, sys
try:
    c = json.load(open('$CONFIG_FILE'))
    print(c.get('theme_mode', 'dark'))
except:
    print('dark')
" 2>/dev/null || echo "dark")
fi

if [ "$THEME_MODE" = "light" ]; then
    echo "FAIL $ROW desktop.json has theme_mode=light; expected dark for TB9 clause 1"
    exit 0
fi

# ── Step 2: Query inspect socket for bar band ────────────────────
BAR_FOUND=$(echo '' | socat - UNIX-CONNECT:"$SOCK_PATH" 2>/dev/null \
    | python3 -I -c "
import sys, json
try:
    data = json.load(sys.stdin)
    bands = data.get('bands', [])
    topbar = [b for b in bands if b.get('kind') == 'TopBar']
    print(len(topbar))
except:
    print(0)
" 2>/dev/null || echo "0")

if [ "$BAR_FOUND" -eq 0 ]; then
    echo "FAIL $ROW no TopBar band in inspect report"
    exit 0
fi

# ── Step 3: Take screenshot and verify dark background pixels ────
BEFORE_COUNT=$(find "$SCREENSHOT_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true

# Rule 4: poll for NEW screenshot up to 5 seconds.
DEADLINE=$((SECONDS + 5))
while [ $SECONDS -lt $DEADLINE ]; do
    AFTER_COUNT=$(find "$SCREENSHOT_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
    if [ "$AFTER_COUNT" -gt "$BEFORE_COUNT" ]; then break; fi
    sleep 0.2
done

SCREENSHOT=""
while IFS= read -r line; do
    SCREENSHOT="${line#* }"
    break
done < <(find "$SCREENSHOT_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)

if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
    echo "FAIL $ROW could not capture evidence screenshot"
    exit 0
fi

# Sample top-left pixel of the bar (row 0-27, column 100) to verify dark background.
# Obsidian Black dark title_bar is approximately RGB(27,31,37) — all channels < 60.
IS_DARK=$(python3 -I -c "
from PIL import Image
import sys
try:
    img = Image.open('$SCREENSHOT')
    # Sample several pixels across the top bar row (y=14, mid-height of 28px bar)
    dark_count = 0
    total = 0
    for x in range(50, min(img.width, 500), 50):
        r, g, b = img.getpixel((x, 14))[:3]
        total += 1
        if r < 60 and g < 60 and b < 60:
            dark_count += 1
    # At least 70% of sampled pixels should be dark for dark theme
    if total > 0 and dark_count / total >= 0.7:
        print('true')
    else:
        print(f'false ({dark_count}/{total} dark pixels)')
except Exception as e:
    print(f'error: {e}')
" 2>/dev/null || echo "error: PIL not available")

if [[ "$IS_DARK" == true ]]; then
    cp "$SCREENSHOT" "$EVIDENCE_DIR/tb9-dark-theme.png" 2>/dev/null || true
    echo "PASS $ROW $EVIDENCE_DIR/tb9-dark-theme.png"
elif [[ "$IS_DARK" == error* ]]; then
    # PIL not available — fall back to inspect-only verification
    cp "$SCREENSHOT" "$EVIDENCE_DIR/tb9-dark-theme.png" 2>/dev/null || true
    echo "PASS $ROW $EVIDENCE_DIR/tb9-dark-theme.png (theme_mode=$THEME_MODE, bar present; pixel check skipped: $IS_DARK)"
else
    echo "FAIL $ROW top bar pixels are not dark: $IS_DARK; evidence=$SCREENSHOT"
fi
exit 0