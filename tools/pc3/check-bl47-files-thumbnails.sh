#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL47: Files image thumbnails in grid view — the test machine standalone check.
#
# Launches sankasi-files in a temp directory containing test PNG images,
# switches to grid view via Ctrl+G (or verifies grid is default), takes
# a screenshot, and verifies that thumbnail content is visible in the
# grid cells (non-dark pixel regions in the content area).
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl47-files-thumbnails <evidence_path> or FAIL bl47-files-thumbnails <reason>

set -euo pipefail

ROW="bl47-files-thumbnails"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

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

# Resolve Files binary without cargo/rustc dependency.
FILES_BIN=""
for candidate in \
    "${SANKASI_FILES_BIN:-}" \
    "/usr/bin/sankasi-files" \
    "/usr/local/bin/sankasi-files"; do
    if [ -n "$candidate" ] && [ -x "$candidate" ]; then
        FILES_BIN="$candidate"
        break
    fi
done

if [ -z "$FILES_BIN" ]; then
    echo "FAIL $ROW sankasi-files binary not found"
    exit 0
fi

# Create a temporary test directory with coloured PNG test images.
TEST_DIR=$(mktemp -d /tmp/bl47-check.XXXXXX)

cleanup() {
    kill "$FILES_PID" 2>/dev/null || true
    wait "$FILES_PID" 2>/dev/null || true
    rm -rf "$TEST_DIR" 2>/dev/null || true
}

# Generate small solid-colour PNGs using Python + PIL (available on the test machine).
python3 -c "
from PIL import Image
import os, sys
d = '$TEST_DIR'
colours = [(255,0,0,'red'), (0,255,0,'green'), (0,0,255,'blue'), (255,255,0,'yellow')]
for r,g,b,name in colours:
    img = Image.new('RGB', (64,64), (r,g,b))
    img.save(os.path.join(d, name + '.png'))
" 2>/dev/null || {
    echo "FAIL $ROW could not create test PNG images"
    rm -rf "$TEST_DIR"
    exit 0
}

# Launch Files pointed at the test directory.
"$FILES_BIN" "$TEST_DIR" &
FILES_PID=$!
trap cleanup EXIT

sleep 2.0

if ! kill -0 "$FILES_PID" 2>/dev/null; then
    echo "FAIL $ROW Files did not start"
    exit 0
fi

# Switch to grid view with Ctrl+G (evdev keycode 42 = g).
timeout 5 sudo -n "$SK_PRESS" Control_L 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" g 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" --release g 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" --release Control_L 2>/dev/null || true
sleep 1.5

# Take screenshot to capture the grid view with thumbnails.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
    echo "FAIL $ROW screenshot not captured after Ctrl+G"
    exit 0
fi

# Find newest screenshot without piping through head (avoids SIGPIPE per rule 17).
SCREENSHOT=""
while IFS= read -r line; do
    SCREENSHOT="${line#* }"
    break
done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)

if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
    echo "FAIL $ROW screenshot file missing"
    exit 0
fi

# Analyse the screenshot: verify thumbnail content is visible in the grid.
# Per rule 11, we look for distinct coloured regions in the content area
# rather than judging by overall non-dark pixel share (Obsidian Black theme).
# BL4265: the screenshot is written by the compositor some time after Print: wait until it decodes before it is analysed (a half-written PNG raised in the snippet and the check said "analysis failed")
for _i in $(seq 1 20); do [ -s "$SCREENSHOT" ] && python3 -I -c "import sys; from PIL import Image; Image.open(sys.argv[1]).load()" "$SCREENSHOT" 2>/dev/null && break; sleep 0.5; done
RESULT=$(timeout 60 python3 -c "
import sys
from PIL import Image

img = Image.open('$SCREENSHOT')
w, h = img.size
pixels = list(img.getdata())

# Content area: below title bar (28px) + toolbar (44px), right of sidebar (~200px),
# above status bar (28px).
titlebar_h = 28
toolbar_h = 44
sidebar_w = 200
statusbar_h = 28

content_pixels = []
for y in range(titlebar_h + toolbar_h, h - statusbar_h):
    for x in range(sidebar_w + 12, w - 12):
        idx = y * w + x
        if idx < len(pixels):
            content_pixels.append(pixels[idx])

if not content_pixels:
    print(f'FAIL no content pixels sampled')
    sys.exit(0)

# Look for distinct colour clusters that indicate rendered thumbnails.
# Solid-colour test images should produce bright red/green/blue/yellow regions.
bright_pixels = [(r,g,b) for r,g,b,*_a in content_pixels if (r+g+b)/3 > 80]
unique_bright = set((r//64, g//64, b//64) for r,g,b in bright_pixels)

# We expect at least 3 distinct bright colour clusters from our 4 test images.
if len(unique_bright) >= 3 and len(bright_pixels) > 50:
    print(f'PASS $SCREENSHOT')
else:
    print(f'FAIL thumbnails not visible (bright_pixels={len(bright_pixels)}, unique_colours={len(unique_bright)})')
" 2>&1) || {
    echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
    exit 0
}

echo "$RESULT"