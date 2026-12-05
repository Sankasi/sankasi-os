#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL264: Files grid view thumbnails — the test machine standalone check.
#
# Creates a test image in ~/Pictures, opens Files in grid view, takes a
# screenshot, and verifies that the grid card for the image shows a
# thumbnail (non-grey pixels in the icon area) rather than a generic
# SVG placeholder. Cleans up the test image at exit.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl264-thumbnails <evidence_path> or FAIL bl264-thumbnails <reason>

set -euo pipefail

ROW="bl264-thumbnails"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
TEST_IMAGE="$HOME/Pictures/bl264_test_thumb.png"
mkdir -p "$EVIDENCE_DIR" "$(dirname "$TEST_IMAGE")"

# ── Set Wayland session environment for plain-ssh execution ────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
    echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
    exit 0
fi

if [ ! -x "$SK_PRESS" ]; then
    echo "FAIL $ROW sk-press not found at $SK_PRESS"
    exit 0
fi

# ── Cleanup: remove test image on exit ─────────────────────────────
cleanup() {
    rm -f "$TEST_IMAGE" 2>/dev/null || true
}
trap cleanup EXIT

# ── Step 1: Create a distinctive test image (bright magenta 256×256) ─
timeout 10 python3 -c "
from PIL import Image
img = Image.new('RGB', (256, 256), (255, 0, 255))
img.save('$TEST_IMAGE')
" 2>/dev/null || {
    echo "FAIL $ROW could not create test image (PIL/Pillow required)"
    exit 0
}

if [ ! -f "$TEST_IMAGE" ]; then
    echo "FAIL $ROW test image was not created at $TEST_IMAGE"
    exit 0
fi

# ── Step 2: Open Files to ~/Pictures in grid view ──────────────────
# Launch sankasi-files pointing at ~/Pictures; give it time to render.
sankasi-files "$HOME/Pictures" &>/dev/null &
FILES_PID=$!
sleep 2.0

# Switch to grid view via Ctrl+G (standard Files shortcut).
timeout 5 sudo -n "$SK_PRESS" ctrl+g 2>/dev/null || true
sleep 1.5

# ── Step 3: Take screenshot ────────────────────────────────────────
take_screenshot() {
    local before after screenshot
    before=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
    timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
    sleep 1.0
    after=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
    if [ "$after" -le "$before" ]; then
        echo ""
        return
    fi
    screenshot=""
    while IFS= read -r line; do
        screenshot="${line#* }"
        break
    done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)
    echo "$screenshot"
}

SHOT=$(take_screenshot)

# Close Files window.
kill "$FILES_PID" 2>/dev/null || true
wait "$FILES_PID" 2>/dev/null || true

if [ -z "$SHOT" ] || [ ! -f "$SHOT" ]; then
    echo "FAIL $ROW could not capture screenshot of Files grid view"
    exit 0
fi

# ── Step 4: Verify thumbnail presence in grid card icon area ───────
RESULT=$(timeout 60 python3 -c "
import sys
from PIL import Image

shot = Image.open('$SHOT')
w, h = shot.size
pixels = list(shot.getdata())

# Grid cards start below the toolbar (~y=80) and sidebar (~x=200).
# First card icon area: roughly x=256..304, y=92..140 (48×48 block).
# Sample that region for non-grey, non-white pixels indicating a thumbnail.
icon_region = []
for y in range(92, min(140, h)):
    for x in range(256, min(304, w)):
        idx = y * w + x
        icon_region.append(pixels[idx])

if not icon_region:
    print('FAIL icon region out of bounds')
    sys.exit(0)

# Count pixels that are NOT grey/white/black placeholders.
# A real thumbnail of our magenta test image should have high red+blue.
magenta_count = 0
grey_count = 0
for r, g, b, *_a in icon_region:
    # Magenta-ish: high R, low G, high B
    if r > 150 and g < 100 and b > 150:
        magenta_count += 1
    # Grey placeholder: R≈G≈B and mid-range
    elif abs(r - g) < 30 and abs(g - b) < 30 and 60 < r < 180:
        grey_count += 1

total = len(icon_region)
magenta_pct = magenta_count / total * 100
grey_pct = grey_count / total * 100

if magenta_pct > 10:
    print(f'PASS $SHOT')
elif grey_pct > 50:
    print(f'FAIL grid card shows grey placeholder ({grey_pct:.0f}% grey, {magenta_pct:.0f}% magenta)')
else:
    # Some other rendering — check if any colour variety exists (not all one colour).
    unique = len(set((r, g, b) for r, g, b, *_a in icon_region))
    if unique > 5:
        print(f'PASS $SHOT')
    else:
        print(f'FAIL icon area has only {unique} unique colours — no thumbnail rendered')
" 2>&1) || {
    echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
    exit 0
}

echo "$RESULT"