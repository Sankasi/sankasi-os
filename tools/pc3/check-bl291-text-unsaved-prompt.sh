#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL291: Text editor unsaved-changes prompt — standalone the test machine measured verification.
#
# Launches sankasi-text, types content without saving, attempts to close
# via Alt+F4, takes a screenshot, and verifies the unsaved-changes prompt
# dialog rendered with sufficient visual complexity (Save/Discard/Cancel
# buttons). Closes Text at end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl291-text-unsaved-prompt <evidence_path> or FAIL bl291-text-unsaved-prompt <reason>

set -euo pipefail

ROW="bl291-text-unsaved-prompt"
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

# Resolve Text editor binary without cargo/rustc dependency.
TEXT_BIN=""
for candidate in \
 "${SANKASI_TEXT_BIN:-}" \
 "/usr/bin/sankasi-text" \
 "/usr/local/bin/sankasi-text"; do
 if [ -n "$candidate" ] && [ -x "$candidate" ]; then
 TEXT_BIN="$candidate"
 break
 fi
done

if [ -z "$TEXT_BIN" ]; then
 echo "FAIL $ROW sankasi-text binary not found"
 exit 0
fi

cleanup() {
 kill "$TEXT_PID" 2>/dev/null || true
 wait "$TEXT_PID" 2>/dev/null || true
}

# Launch Text editor.
"$TEXT_BIN" &
TEXT_PID=$!
trap cleanup EXIT

sleep 2.0

if ! kill -0 "$TEXT_PID" 2>/dev/null; then
 echo "FAIL $ROW Text editor did not start"
 exit 0
fi

# Type some unsaved content so the editor has dirty state.
for ch in U n s a v e d space t e s t space c o n t e n t; do
 timeout 5 sudo -n "$SK_PRESS" "$ch" 2>/dev/null || true
 sleep 0.03
done
sleep 0.5

# Attempt to close via Alt+F4 to trigger the unsaved-changes prompt.
timeout 5 sudo -n "$SK_PRESS" --alt F4 2>/dev/null || true
sleep 1.5

# Take a screenshot of the unsaved-changes prompt dialog.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
 echo "FAIL $ROW screenshot not captured after close attempt"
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

# Analyse the screenshot: verify the unsaved-changes prompt is visible.
# The dialog is a centred modal overlay with Save/Discard/Cancel buttons
# and explanatory text, producing significant visual complexity.
# BL4265: the screenshot is written by the compositor some time after Print: wait until it decodes before it is analysed (a half-written PNG raised in the snippet and the check said "analysis failed")
for _i in $(seq 1 20); do [ -s "$SCREENSHOT" ] && python3 -I -c "import sys; from PIL import Image; Image.open(sys.argv[1]).load()" "$SCREENSHOT" 2>/dev/null && break; sleep 0.5; done
RESULT=$(timeout 60 python3 -c "
import sys
from PIL import Image

img = Image.open('$SCREENSHOT')
w, h = img.size
pixels = list(img.getdata())

# Unsaved-changes dialog should be centred. Check centre third for overlay.
cx_start, cx_end = w // 4, 3 * w // 4
cy_start, cy_end = h // 4, 3 * h // 4

centre_pixels = []
for y in range(cy_start, min(cy_end, h)):
 for x in range(cx_start, min(cx_end, w)):
  idx = y * w + x
  centre_pixels.append(pixels[idx])

if not centre_pixels:
 print('FAIL no centre pixels to analyse')
 sys.exit(0)

non_dark = sum(
 1 for r, g, b, *_a in centre_pixels
 if (r + g + b) / 3 > 50
)
content_ratio = non_dark / len(centre_pixels)

unique_colours = len(set(
 (r // 32, g // 32, b // 32)
 for r, g, b, *_a in centre_pixels
))

if content_ratio < 0.08:
 print(f'FAIL unsaved-changes prompt not visible ({content_ratio:.2%} non-dark pixels in centre)')
elif unique_colours < 15:
 print(f'FAIL centre region lacks dialog visual complexity ({unique_colours} colour buckets)')
else:
 print(f'PASS $SCREENSHOT')
" 2>&1) || {
 echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
 exit 0
}

echo "$RESULT"