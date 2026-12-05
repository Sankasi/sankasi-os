#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# Firefox page content check: open Firefox with a fresh profile on a solid-red
# data: page, screenshot, verify the page area is mostly red and the window
# reaches the bottom of the work area (no dark strip). Close Firefox at end.
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS firefox-page <evidence_path> or FAIL firefox-page <reason>
#
# NOTE: This script avoids all `cmd | head` patterns because `set -euo pipefail`
# causes SIGPIPE on the producer when head exits early, killing the script
# silently (rc=141) before any PASS/FAIL line is printed. All "first match"
# lookups use find/sort into variables instead.

set -euo pipefail

ROW="firefox-page"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

# ── Set Wayland session environment for plain-ssh execution ────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"
export MOZ_ENABLE_WAYLAND=1

# Verify the Wayland socket exists before proceeding.
if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
    echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
    exit 0
fi

# Create a temporary Firefox profile directory for isolation.
FF_PROFILE=$(mktemp -d /tmp/firefox-check-XXXXXX)

cleanup() {
    # Kill any Firefox processes we spawned (match by profile path to avoid
    # killing the user's own Firefox).
    pkill -f "firefox.*--profile.*${FF_PROFILE}" 2>/dev/null || true
    rm -rf "$FF_PROFILE" 2>/dev/null || true
}
trap cleanup EXIT

# Write a local red HTML file — Firefox on Wayland ignores data: URIs passed
# as command-line arguments but correctly renders file:// URLs.
RED_HTML="$FF_PROFILE/red.html"
cat > "$RED_HTML" <<'HTML'
<html><body style="margin:0;background:#ff0000;height:100vh"></body></html>
HTML
RED_PAGE="file://${RED_HTML}"

# Launch Firefox with a fresh profile on the red page.
# --no-remote prevents connecting to an existing Firefox instance (avoids
# "channel error" when another Firefox is already running).
# --new-instance ensures a separate process even if Firefox is running.
timeout 30 firefox --no-remote --new-instance --profile "$FF_PROFILE" \
    --no-first-run --no-default-browser-check \
    "$RED_PAGE" &>/dev/null &
FF_PID=$!

# Wait up to 8 seconds for Firefox to start and map a window.
WAITED=0
while [ $WAITED -lt 8 ]; do
    if ! kill -0 "$FF_PID" 2>/dev/null; then
        echo "FAIL $ROW Firefox exited prematurely (check profile lock or missing Wayland support)"
        exit 0
    fi
    sleep 1
    WAITED=$((WAITED + 1))
done

# Final check that Firefox is still alive after the wait period.
if ! kill -0 "$FF_PID" 2>/dev/null; then
    echo "FAIL $ROW Firefox did not stay running (exited within ${WAITED}s)"
    exit 0
fi

# Take a screenshot via Print key (with timeout to prevent hanging).
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n /usr/local/bin/sk-press Print 2>/dev/null || true
sleep 1.5
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
    echo "FAIL $ROW screenshot not captured after Print key"
    exit 0
fi

# Find newest screenshot without piping through head (avoids SIGPIPE).
SCREENSHOT=""
while IFS= read -r line; do
    SCREENSHOT="${line#* }"
    break
done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)

if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
    echo "FAIL $ROW screenshot file missing"
    exit 0
fi

# Analyse the screenshot with Python + PIL: check red pixel ratio in the page
# area (below toolbar) and whether the window reaches the bottom.
# BL4265: the screenshot is written by the compositor some time after Print: wait until it decodes before it is analysed (a half-written PNG raised in the snippet and the check said "analysis failed")
for _i in $(seq 1 20); do [ -s "$SCREENSHOT" ] && python3 -I -c "import sys; from PIL import Image; Image.open(sys.argv[1]).load()" "$SCREENSHOT" 2>/dev/null && break; sleep 0.5; done
RESULT=$(timeout 60 python3 -c "
import sys
from PIL import Image

img = Image.open('$SCREENSHOT')
w, h = img.size
pixels = list(img.getdata())

# Toolbar height estimate: top ~48px (top bar 28 + title bar ~20).
toolbar_h = 48
page_pixels = []
bottom_strip_h = 28

# Sample the page area (below toolbar, above potential bottom strip).
for y in range(toolbar_h, h - bottom_strip_h):
    for x in range(0, w):
        idx = y * w + x
        r, g, b = pixels[idx][0], pixels[idx][1], pixels[idx][2]
        page_pixels.append((r, g, b))

if not page_pixels:
    print('FAIL no page pixels to analyse')
    sys.exit(0)

# Count pixels that are mostly red (R > 180, G < 80, B < 80).
red_count = sum(1 for r, g, b in page_pixels if r > 180 and g < 80 and b < 80)
red_ratio = red_count / len(page_pixels)

# Check bottom strip: sample the last 28 rows for dark pixels.
bottom_dark = 0
bottom_total = 0
for y in range(h - bottom_strip_h, h):
    for x in range(0, w):
        idx = y * w + x
        r, g, b = pixels[idx][0], pixels[idx][1], pixels[idx][2]
        brightness = (r + g + b) / 3
        if brightness < 40:
            bottom_dark += 1
        bottom_total += 1

bottom_dark_ratio = bottom_dark / max(bottom_total, 1)

if red_ratio < 0.5:
    print(f'FAIL page area is not mostly red (red_ratio={red_ratio:.2f})')
elif bottom_dark_ratio > 0.3:
    print(f'FAIL dark strip at bottom ({bottom_dark_ratio:.2f} dark pixels in bottom {bottom_strip_h}px)')
else:
    print(f'PASS $SCREENSHOT')
" 2>&1) || {
    echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
    exit 0
}

echo "$RESULT"