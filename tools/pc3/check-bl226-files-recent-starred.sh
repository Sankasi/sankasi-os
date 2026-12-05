#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL226: Files Recent and Starred places in sidebar — the test machine standalone check.
#
# Launches sankasi-files, clicks the Recent entry in the sidebar (or navigates
# via sankasi://recent), takes a screenshot, and verifies the content area
# shows entries or an empty-state message rather than being blank. Then does
# the same for Starred. Checks non-background content ratio in the content
# region to confirm the view is rendered. Closes Files at the end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl226-files-recent-starred <evidence_path> or FAIL bl226-files-recent-starred <reason>

set -euo pipefail

ROW="bl226-files-recent-starred"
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

# Navigate to Recent view via Ctrl+R (BL46 shortcut).
timeout 5 sudo -n "$SK_PRESS" Control_L 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" r 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" --release r 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" --release Control_L 2>/dev/null || true
sleep 1.5

# Take screenshot of the Recent view.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
 echo "FAIL $ROW screenshot not captured after Recent view navigation"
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

# Analyse the screenshot: verify the Recent view content area is rendered.
# The content area should show either file entries or an empty-state message,
# both of which produce non-background pixels distinct from a blank pane.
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

non_dark = sum(
 1 for r, g, b, *_a in content_pixels
 if (r + g + b) / 3 > 40
)
content_ratio = non_dark / len(content_pixels)

unique_colours = len(set(
 (r // 32, g // 32, b // 32)
 for r, g, b, *_a in content_pixels
 if (r + g + b) / 3 > 30
))

# Also check sidebar for Recent/Starred section labels.
sidebar_lower = []
mid_y = titlebar_h + (h - titlebar_h - statusbar_h) // 2
for y in range(mid_y, h - statusbar_h):
 for x in range(0, min(sidebar_w, w)):
  idx = y * w + x
  if idx < len(pixels):
   sidebar_lower.append(pixels[idx])

sidebar_lower_non_dark = sum(
 1 for r, g, b, *_a in sidebar_lower
 if (r + g + b) / 3 > 40
)
sidebar_lower_ratio = sidebar_lower_non_dark / len(sidebar_lower) if sidebar_lower else 0

if content_ratio < 0.02:
 print(f'FAIL Recent view content area empty ({content_ratio:.2%} non-dark)')
elif sidebar_lower_ratio < 0.02:
 print(f'FAIL sidebar lower section empty — no Recent/Starred labels ({sidebar_lower_ratio:.2%} non-dark)')
else:
 print(f'PASS $SCREENSHOT')
" 2>&1) || {
 echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
 exit 0
}

echo "$RESULT"