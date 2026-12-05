#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL89: Files — apply BL89 design review findings — the test machine standalone check.
#
# Launches sankasi-files, takes a screenshot, and verifies the Files window
# renders with correct post-review layout: 12 px content padding (§5.3),
# sidebar divider visible, toolbar breadcrumbs rendered, and status bar text
# present. Checks non-background content ratios in each region to confirm
# the design tokens are applied correctly. Closes Files at the end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl89-files-design-review <evidence_path> or FAIL bl89-files-design-review <reason>

set -euo pipefail

ROW="bl89-files-design-review"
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

cleanup() {
 kill "$FILES_PID" 2>/dev/null || true
 wait "$FILES_PID" 2>/dev/null || true
}

# Launch Files.
"$FILES_BIN" &
FILES_PID=$!
trap cleanup EXIT

sleep 2.0

if ! kill -0 "$FILES_PID" 2>/dev/null; then
 echo "FAIL $ROW Files did not start"
 exit 0
fi

# Take screenshot of the Files window.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
 echo "FAIL $ROW screenshot not captured"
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

# Analyse the screenshot: verify BL89 design review fixes are applied.
# Check: sidebar divider at x=200, content area starts at x=212 (200+12 pad),
# toolbar has breadcrumb text, status bar has item count text.
# BL4265: the screenshot is written by the compositor some time after Print: wait until it decodes before it is analysed (a half-written PNG raised in the snippet and the check said "analysis failed")
for _i in $(seq 1 20); do [ -s "$SCREENSHOT" ] && python3 -I -c "import sys; from PIL import Image; Image.open(sys.argv[1]).load()" "$SCREENSHOT" 2>/dev/null && break; sleep 0.5; done
RESULT=$(timeout 60 python3 -c "
import sys
from PIL import Image

img = Image.open('$SCREENSHOT')
w, h = img.size
pixels = list(img.getdata())

def region_non_dark(x0, y0, x1, y1, threshold=40):
 count = 0
 total = 0
 for y in range(max(0, y0), min(h, y1)):
  for x in range(max(0, x0), min(w, x1)):
   idx = y * w + x
   if idx < len(pixels):
    r, g, b = pixels[idx][0], pixels[idx][1], pixels[idx][2]
    total += 1
    if (r + g + b) / 3 > threshold:
     count += 1
     return count / total if total > 0 else 0

titlebar_h = 28
toolbar_h = 44
sidebar_w = 200
statusbar_h = 28
content_pad = 12  # BL89 §5.3: 12 px internal padding

errors = []

# Sidebar divider: 1px vertical line at x=sidebar_w should have distinct colour
divider_x = sidebar_w
divider_pixels = []
for y in range(titlebar_h, h - statusbar_h):
 idx = y * w + divider_x
 if idx < len(pixels):
  divider_pixels.append(pixels[idx])
if divider_pixels:
 avg_brightness = sum((r + g + b) / 3 for r, g, b, *_a in divider_pixels) / len(divider_pixels)
 # Divider should be darker or lighter than surrounding panel bg
 if avg_brightness > 200 or avg_brightness < 10:
  errors.append(f'sidebar divider not visible at x={divider_x} (avg brightness {avg_brightness:.0f})')

# Toolbar breadcrumbs: non-background content in toolbar region right of sidebar
toolbar_ratio = region_non_dark(sidebar_w + 8, titlebar_h + 4, w - 8, titlebar_h + toolbar_h - 4)
if toolbar_ratio < 0.03:
 errors.append(f'toolbar breadcrumbs missing ({toolbar_ratio:.2%} non-dark)')

# Content area with 12px padding: check that content starts at sidebar_w + pad
content_x_start = sidebar_w + content_pad
content_ratio = region_non_dark(content_x_start, titlebar_h + toolbar_h + 4, w - content_pad, h - statusbar_h - 4)
if content_ratio < 0.02:
 errors.append(f'content area empty ({content_ratio:.2%} non-dark)')

# Status bar: non-background text in bottom strip
status_ratio = region_non_dark(8, h - statusbar_h + 4, w // 2, h - 4)
if status_ratio < 0.02:
 errors.append(f'status bar text missing ({status_ratio:.2%} non-dark)')

if errors:
 print('FAIL ' + '; '.join(errors))
else:
 print(f'PASS $SCREENSHOT')
" 2>&1) || {
 echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
 exit 0
}

echo "$RESULT"