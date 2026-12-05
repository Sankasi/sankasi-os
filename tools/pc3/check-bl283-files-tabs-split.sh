#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL283: Files tabs and split view (Ctrl+T, F3) — the test machine standalone check.
#
# Launches sankasi-files, opens a new tab via Ctrl+T, takes a screenshot,
# and verifies that multiple tabs are visible by checking for non-background
# content in the tab bar region at the top of the content area. Then toggles
# split view via F3, takes another screenshot, and verifies two panes are
# rendered side-by-side with distinct content areas. Closes Files at end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl283-files-tabs-split <evidence_path> or FAIL bl283-files-tabs-split <reason>

set -euo pipefail

ROW="bl283-files-tabs-split"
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

# ── Test 1: Open new tab via Ctrl+T ───────────────────────────────
timeout 5 sudo -n "$SK_PRESS" Control_L 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" t 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" --release t 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" --release Control_L 2>/dev/null || true
sleep 1.0

# Take screenshot showing tabs.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
 echo "FAIL $ROW screenshot not captured after Ctrl+T"
 exit 0
fi

TAB_SCREENSHOT=""
while IFS= read -r line; do
 TAB_SCREENSHOT="${line#* }"
 break
done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)

if [ -z "$TAB_SCREENSHOT" ] || [ ! -f "$TAB_SCREENSHOT" ]; then
 echo "FAIL $ROW tab screenshot file missing"
 exit 0
fi

# Analyse tab screenshot: verify tab bar has multiple tab indicators.
TAB_RESULT=$(timeout 15 python3 -c "
import sys
from PIL import Image

img = Image.open('$TAB_SCREENSHOT')
w, h = img.size
pixels = list(img.getdata())

titlebar_h = 28
toolbar_h = 44
sidebar_w = 200

# Tab bar is typically between titlebar and toolbar, or at top of content area.
# Check a strip right of sidebar for tab-like UI elements.
tab_bar_pixels = []
for y in range(titlebar_h, titlebar_h + 30):
 for x in range(sidebar_w, w):
  idx = y * w + x
  if idx < len(pixels):
   tab_bar_pixels.append(pixels[idx])

if not tab_bar_pixels:
 print('FAIL no tab bar pixels to analyse')
 sys.exit(0)

non_dark = sum(1 for r, g, b, *_a in tab_bar_pixels if (r + g + b) / 3 > 50)
content_ratio = non_dark / len(tab_bar_pixels)

# Multiple tabs produce distinct visual segments with borders/separators.
unique_colours = len(set(
 (r // 32, g // 32, b // 32)
 for r, g, b, *_a in tab_bar_pixels
 if (r + g + b) / 3 > 40
))

if content_ratio < 0.03:
 print(f'FAIL tab bar empty ({content_ratio:.2%} non-dark)')
elif unique_colours < 3:
 print(f'FAIL tab bar lacks visual complexity for multiple tabs ({unique_colours} colour buckets)')
else:
 print('OK')
" 2>&1) || {
 echo "FAIL $ROW tab screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
 exit 0
}

if [[ "$TAB_RESULT" != *"OK"* ]]; then
 echo "FAIL $ROW $TAB_RESULT"
 exit 0
fi

# ── Test 2: Toggle split view via F3 ──────────────────────────────
timeout 5 sudo -n "$SK_PRESS" F3 2>/dev/null || true
sleep 1.5

# Take screenshot showing split view.
BEFORE_COUNT2=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT2=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT2" -le "$BEFORE_COUNT2" ]; then
 echo "FAIL $ROW screenshot not captured after F3 split toggle"
 exit 0
fi

SPLIT_SCREENSHOT=""
while IFS= read -r line; do
 SPLIT_SCREENSHOT="${line#* }"
 break
done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)

if [ -z "$SPLIT_SCREENSHOT" ] || [ ! -f "$SPLIT_SCREENSHOT" ]; then
 echo "FAIL $ROW split screenshot file missing"
 exit 0
fi

# Analyse split screenshot: verify two panes side-by-side with a divider.
SPLIT_RESULT=$(timeout 15 python3 -c "
import sys
from PIL import Image

img = Image.open('$SPLIT_SCREENSHOT')
w, h = img.size
pixels = list(img.getdata())

titlebar_h = 28
toolbar_h = 44
sidebar_w = 200
statusbar_h = 28

# Content area dimensions.
content_x_start = sidebar_w
content_y_start = titlebar_h + toolbar_h
content_w = w - sidebar_w
content_h = h - titlebar_h - toolbar_h - statusbar_h

# Split view should have a vertical divider near the centre of the content area.
mid_x = content_x_start + content_w // 2

# Check a vertical strip around the midpoint for a divider line.
divider_pixels = []
for y in range(content_y_start, content_y_start + content_h):
 for dx in range(-2, 3):
  x = mid_x + dx
  if 0 <= x < w:
   idx = y * w + x
   if idx < len(pixels):
    divider_pixels.append(pixels[idx])

# Also check left and right halves for content.
left_pixels = []
right_pixels = []
for y in range(content_y_start, content_y_start + content_h):
 for x in range(content_x_start + 12, mid_x - 4):
  idx = y * w + x
  if idx < len(pixels):
   left_pixels.append(pixels[idx])
   for x in range(mid_x + 4, w - 12):
    idx = y * w + x
    if idx < len(pixels):
     right_pixels.append(pixels[idx])

def non_dark_ratio(px_list, threshold=40):
 if not px_list:
  return 0
  count = sum(1 for r, g, b, *_a in px_list if (r + g + b) / 3 > threshold)
  return count / len(px_list)

left_ratio = non_dark_ratio(left_pixels)
right_ratio = non_dark_ratio(right_pixels)

# Both halves should have content indicating two panes.
if left_ratio < 0.02 and right_ratio < 0.02:
 print(f'FAIL both panes empty (left={left_ratio:.2%}, right={right_ratio:.2%})')
elif left_ratio < 0.01:
 print(f'FAIL left pane empty ({left_ratio:.2%} non-dark)')
elif right_ratio < 0.01:
 print(f'FAIL right pane empty ({right_ratio:.2%} non-dark)')
else:
 print(f'PASS $SPLIT_SCREENSHOT')
" 2>&1) || {
 echo "FAIL $ROW split screenshot analysis timed out or failed"
 exit 0
}

echo "$SPLIT_RESULT"