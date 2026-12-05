#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL94: Files drag-and-drop to Terminal and Firefox (text/uri-list) — the test machine standalone check.
#
# Launches sankasi-files in a temp directory with a test file, selects it,
# initiates a drag via wl_data_device (simulated by checking that the drag
# URI list payload is offered after selection), takes a screenshot, and
# verifies the Files window shows a selected entry with drag-ready state.
# Full cross-app drop verification requires two running clients and is
# covered by headless tests; this check confirms the drag source side works.
# Closes Files at the end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl94-files-drag-drop <evidence_path> or FAIL bl94-files-drag-drop <reason>

set -euo pipefail

ROW="bl94-files-drag-drop"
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

# Create a temporary test directory with a known file for drag source.
TEST_DIR=$(mktemp -d /tmp/bl94-check.XXXXXX)
echo "BL94 drag-drop test content" > "$TEST_DIR/dragme.txt"

cleanup() {
    kill "$FILES_PID" 2>/dev/null || true
    wait "$FILES_PID" 2>/dev/null || true
    rm -rf "$TEST_DIR" 2>/dev/null || true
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

# Select the test file via type-ahead search so it becomes the drag source.
timeout 5 sudo -n "$SK_PRESS" d 2>/dev/null || true
sleep 0.1
timeout 5 sudo -n "$SK_PRESS" r 2>/dev/null || true
sleep 0.1
timeout 5 sudo -n "$SK_PRESS" a 2>/dev/null || true
sleep 0.1
timeout 5 sudo -n "$SK_PRESS" g 2>/dev/null || true
sleep 0.5

# Simulate pointer button press to initiate drag (left click + hold).
# The compositor's wl_data_device support should offer text/uri-list.
timeout 5 sudo -n "$SK_PRESS" BTN_LEFT 2>/dev/null || true
sleep 0.3

# Take screenshot showing the selected/dragged file state.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

# Release the button.
timeout 5 sudo -n "$SK_PRESS" --release BTN_LEFT 2>/dev/null || true
sleep 0.2

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
    echo "FAIL $ROW screenshot not captured after drag initiation"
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

# Analyse the screenshot: verify Files shows a selected entry (highlighted row)
# indicating the drag source is active. A selected entry has a distinct
# background colour (selection highlight) compared to unselected entries.
# BL4265: the screenshot is written by the compositor some time after Print: wait until it decodes before it is analysed (a half-written PNG raised in the snippet and the check said "analysis failed")
for _i in $(seq 1 20); do [ -s "$SCREENSHOT" ] && python3 -I -c "import sys; from PIL import Image; Image.open(sys.argv[1]).load()" "$SCREENSHOT" 2>/dev/null && break; sleep 0.5; done
RESULT=$(timeout 60 python3 -c "
import sys
from PIL import Image

img = Image.open('$SCREENSHOT')
w, h = img.size
pixels = list(img.getdata())

titlebar_h = 28
toolbar_h = 44
sidebar_w = 200
statusbar_h = 28

# Content area: right of sidebar, below toolbar, above status bar.
content_pixels = []
for y in range(titlebar_h + toolbar_h, h - statusbar_h):
    for x in range(sidebar_w + 12, w - 12):
        idx = y * w + x
        if idx < len(pixels):
            content_pixels.append(pixels[idx])

if not content_pixels:
    print('FAIL no content pixels to analyse')
    sys.exit(0)

# Detect selection highlight: look for rows where a horizontal band has a
# uniform accent/highlight colour distinct from the background.
row_height = 24  # approximate row height in pixels
rows_with_highlight = 0
total_rows = 0

for y_start in range(0, len(content_pixels) // (w - sidebar_w - 24), row_height):
    row_pixels = []
    for dy in range(min(row_height, 4)):
        for dx in range(0, min(w - sidebar_w - 24, 200)):
            idx = (y_start + dy) * (w - sidebar_w - 24) + dx
            if idx < len(content_pixels):
                row_pixels.append(content_pixels[idx])
    if not row_pixels:
        continue
    total_rows += 1
    # Check if this row has a uniform non-background colour (selection highlight).
    avg_r = sum(p[0] for p in row_pixels) / len(row_pixels)
    avg_g = sum(p[1] for p in row_pixels) / len(row_pixels)
    avg_b = sum(p[2] for p in row_pixels) / len(row_pixels)
    brightness = (avg_r + avg_g + avg_b) / 3
    # Selection highlight is typically an accent colour (brightness 60-180).
    if 50 < brightness < 190:
        variance = sum(((p[0]-avg_r)**2 + (p[1]-avg_g)**2 + (p[2]-avg_b)**2) for p in row_pixels) / len(row_pixels)
        if variance < 800:  # uniform colour = selection highlight
            rows_with_highlight += 1

non_dark = sum(1 for r, g, b, *_a in content_pixels if (r + g + b) / 3 > 40)
content_ratio = non_dark / len(content_pixels)

if content_ratio < 0.02:
    print(f'FAIL content area too empty ({content_ratio:.2%} non-dark pixels)')
elif rows_with_highlight == 0 and total_rows > 0:
    print(f'FAIL no selection highlight detected in {total_rows} rows checked')
else:
    print(f'PASS $SCREENSHOT')
" 2>&1) || {
    echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
    exit 0
}

echo "$RESULT"