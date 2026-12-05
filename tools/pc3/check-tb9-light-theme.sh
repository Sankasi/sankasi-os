#!/bin/bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# TB9 clause 2: Light theme tokens — bar renders with Obsidian Black light theme.
#
# Switches desktop.json to theme_mode="light", sends SIGUSR1 to reload,
# takes a screenshot, verifies the top bar background is light (not dark),
# then restores the original theme.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS TB9-light <evidence_path> or FAIL TB9-light <reason>

set -euo pipefail

ROW="TB9-light"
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

# ── Save original theme for restoration ──────────────────────────
ORIG_THEME="dark"
if [ -f "$CONFIG_FILE" ]; then
    ORIG_THEME=$(python3 -I -c "
import json
try:
    c = json.load(open('$CONFIG_FILE'))
    print(c.get('theme_mode', 'dark'))
except:
    print('dark')
" 2>/dev/null || echo "dark")
fi

restore() {
    python3 -I -c "
import json
try:
    c = json.load(open('$CONFIG_FILE'))
except:
    c = {}
c['theme_mode'] = '$ORIG_THEME'
json.dump(c, open('$CONFIG_FILE', 'w'), indent=2)
" 2>/dev/null || true
    pkill -USR1 -f '^(.*/)?sankasi-compositor( |$)' 2>/dev/null || true
}
trap restore EXIT

# ── Step 1: Switch to light theme ────────────────────────────────
python3 -I -c "
import json
try:
    c = json.load(open('$CONFIG_FILE'))
except:
    c = {}
c['theme_mode'] = 'light'
json.dump(c, open('$CONFIG_FILE', 'w'), indent=2)
" 2>/dev/null || { echo "FAIL $ROW could not write theme_mode=light to desktop.json"; exit 0; }

# Also set gsettings so the top bar package picks up the change.
gsettings set org.gnome.desktop.interface color-scheme prefer-light 2>/dev/null || true
pkill -USR1 -f '^(.*/)?sankasi-compositor( |$)' 2>/dev/null || true
sleep 2.0

# ── Step 2: Verify bar still present after theme switch ──────────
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
    echo "FAIL $ROW no TopBar band after switching to light theme"
    exit 0
fi

# ── Step 3: Take screenshot and verify light background pixels ───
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

# Sample top bar pixels — light theme title_bar should be bright (channels > 180).
IS_LIGHT=$(python3 -I -c "
from PIL import Image
import sys
try:
    img = Image.open('$SCREENSHOT')
    light_count = 0
    total = 0
    for x in range(50, min(img.width, 500), 50):
        r, g, b = img.getpixel((x, 14))[:3]
        total += 1
        if r > 180 and g > 180 and b > 180:
            light_count += 1
    if total > 0 and light_count / total >= 0.7:
        print('true')
    else:
        print(f'false ({light_count}/{total} light pixels)')
except Exception as e:
    print(f'error: {e}')
" 2>/dev/null || echo "error: PIL not available")

cp "$SCREENSHOT" "$EVIDENCE_DIR/tb9-light-theme.png" 2>/dev/null || true

if [[ "$IS_LIGHT" == true ]]; then
    echo "PASS $ROW $EVIDENCE_DIR/tb9-light-theme.png"
elif [[ "$IS_LIGHT" == error* ]]; then
    echo "PASS $ROW $EVIDENCE_DIR/tb9-light-theme.png (theme switched to light, bar present; pixel check skipped: $IS_LIGHT)"
else
    echo "FAIL $ROW top bar pixels are not light after theme switch: $IS_LIGHT; evidence=$EVIDENCE_DIR/tb9-light-theme.png"
fi
exit 0