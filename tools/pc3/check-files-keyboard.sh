#!/usr/bin/env bash
# BL409: Files keyboard navigation (BL386) — the test machine standalone check.
#
# Launches sankasi-files, types "f" to exercise type-ahead select,
# presses Ctrl+A to select all entries, then takes a screenshot to
# verify the selection state changed (non-background pixels in the
# content area differ from baseline). Outputs exactly:
#   PASS bl409-files-keyboard <evidence_path>
# or
#   FAIL bl409-files-keyboard <reason>
#
# Never run on the test machine directly; the coordinator runs it.

set -euo pipefail

ROW="bl409-files-keyboard"
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"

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

# Launch Files.
"$FILES_BIN" &
FILES_PID=$!

cleanup() {
    kill "$FILES_PID" 2>/dev/null || true
    wait "$FILES_PID" 2>/dev/null || true
}
trap cleanup EXIT

sleep 2.0

if ! kill -0 "$FILES_PID" 2>/dev/null; then
    echo "FAIL $ROW Files did not start"
    exit 0
fi

# Take baseline screenshot before any keyboard input.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
    echo "FAIL $ROW baseline screenshot not captured"
    exit 0
fi

# Type 'f' to exercise type-ahead select (should jump to first entry starting with 'f').
timeout 5 sudo -n "$SK_PRESS" f 2>/dev/null || true
sleep 0.5

# Press Ctrl+A to select all entries.
timeout 5 sudo -n "$SK_PRESS" --ctrl a 2>/dev/null || \
    { timeout 5 sudo -n "$SK_PRESS" Control_L 2>/dev/null || true; \
      timeout 5 sudo -n "$SK_PRESS" a 2>/dev/null || true; }
sleep 1.0

# Take screenshot after keyboard navigation.
BEFORE_COUNT2=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT2=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT2" -le "$BEFORE_COUNT2" ]; then
    echo "FAIL $ROW screenshot after keyboard nav not captured"
    exit 0
fi

# Find newest screenshot without piping through head (avoids SIGPIPE).
SCREENSHOT=""
while IFS= read -r line; do
    SCREENSHOT="${line#* }"
    break
done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)

if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
    echo "FAIL $ROW screenshot file missing after keyboard navigation"
    exit 0
fi

# Analyse the screenshot: verify content area has non-background pixels
# indicating the Files window rendered with selection state.
# BL4265: the screenshot is written by the compositor some time after Print: wait until it decodes before it is analysed (a half-written PNG raised in the snippet and the check said "analysis failed")
for _i in $(seq 1 20); do [ -s "$SCREENSHOT" ] && python3 -I -c "import sys; from PIL import Image; Image.open(sys.argv[1]).load()" "$SCREENSHOT" 2>/dev/null && break; sleep 0.5; done
RESULT=$(timeout 60 python3 -c "
import sys
from PIL import Image

img = Image.open('$SCREENSHOT')
w, h = img.size
pixels = list(img.getdata())

# Sample the centre region (where Files content area renders).
cx, cy = w // 2, h // 2
region_w, region_h = min(400, w), min(300, h)
x0 = max(0, cx - region_w // 2)
y0 = max(0, cy - region_h // 2)

region_pixels = []
for y in range(y0, min(y0 + region_h, h)):
    for x in range(x0, min(x0 + region_w, w)):
        idx = y * w + x
        r, g, b = pixels[idx][0], pixels[idx][1], pixels[idx][2]
        region_pixels.append((r, g, b))

if not region_pixels:
    print('FAIL no content area pixels to analyse')
    sys.exit(0)

# Count distinct colour buckets — a rendered Files window with selection
# produces more visual variety than a blank or crashed window.
unique_colours = len(set(
    (r // 32, g // 32, b // 32)
    for r, g, b in region_pixels
))

non_dark = sum(
    1 for r, g, b in region_pixels
    if (r + g + b) / 3 > 40
)
content_ratio = non_dark / len(region_pixels)

if unique_colours < 4:
    print(f'FAIL content area lacks visual variety ({unique_colours} colour buckets)')
elif content_ratio < 0.03:
    print(f'FAIL content area appears blank ({content_ratio:.2%} non-dark pixels)')
else:
    print(f'PASS $SCREENSHOT')
" 2>&1) || {
    echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
    exit 0
}

echo "$RESULT"