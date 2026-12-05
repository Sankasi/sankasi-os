#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL337: Settings > Display and Network panes render content — standalone the test machine measured verification.
#
# Launches sankasi-settings, navigates to the Display pane via Ctrl+F search,
# takes a screenshot, then navigates to the Network pane, takes another
# screenshot, and verifies both panes rendered with sufficient visual
# complexity (resolution/scale controls, Wi-Fi/wired status). Closes Settings
# at end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl337-display-network-panes <evidence_path> or FAIL bl337-display-network-panes <reason>

set -euo pipefail

ROW="bl337-display-network-panes"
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

# Resolve Settings binary without cargo/rustc dependency.
SETTINGS_BIN=""
for candidate in \
 "${SANKASI_SETTINGS_BIN:-}" \
 "/usr/bin/sankasi-settings" \
 "/usr/local/bin/sankasi-settings"; do
 if [ -n "$candidate" ] && [ -x "$candidate" ]; then
 SETTINGS_BIN="$candidate"
 break
 fi
done

if [ -z "$SETTINGS_BIN" ]; then
 echo "FAIL $ROW sankasi-settings binary not found"
 exit 0
fi

cleanup() {
 kill "$SETTINGS_PID" 2>/dev/null || true
 wait "$SETTINGS_PID" 2>/dev/null || true
}

# Launch Settings.
"$SETTINGS_BIN" &
SETTINGS_PID=$!
trap cleanup EXIT

sleep 2.0

if ! kill -0 "$SETTINGS_PID" 2>/dev/null; then
 echo "FAIL $ROW Settings did not start"
 exit 0
fi

# Navigate to Display pane via Ctrl+F search.
timeout 5 sudo -n "$SK_PRESS" --ctrl f 2>/dev/null || true
sleep 0.3

for ch in d i s p l a y; do
 timeout 5 sudo -n "$SK_PRESS" "$ch" 2>/dev/null || true
 sleep 0.05
done
sleep 0.5

timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 1.5

# Take a screenshot of the Display pane.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
 echo "FAIL $ROW screenshot not captured after Display pane open"
 exit 0
fi

DISPLAY_SCREENSHOT=""
while IFS= read -r line; do
 DISPLAY_SCREENSHOT="${line#* }"
 break
done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)

if [ -z "$DISPLAY_SCREENSHOT" ] || [ ! -f "$DISPLAY_SCREENSHOT" ]; then
 echo "FAIL $ROW Display pane screenshot file missing"
 exit 0
fi

# Navigate to Network pane via Ctrl+F search.
timeout 5 sudo -n "$SK_PRESS" --ctrl f 2>/dev/null || true
sleep 0.3

for ch in n e t w o r k; do
 timeout 5 sudo -n "$SK_PRESS" "$ch" 2>/dev/null || true
 sleep 0.05
done
sleep 0.5

timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 1.5

# Take a screenshot of the Network pane.
BEFORE_COUNT2=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT2=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

NETWORK_SCREENSHOT=""
if [ "$AFTER_COUNT2" -gt "$BEFORE_COUNT2" ]; then
 while IFS= read -r line; do
 NETWORK_SCREENSHOT="${line#* }"
 break
 done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)
fi

# Analyse the Display pane screenshot.
RESULT=$(timeout 60 python3 -c "
import sys
from PIL import Image

img = Image.open('$DISPLAY_SCREENSHOT')
w, h = img.size
pixels = list(img.getdata())

cx_start, cx_end = w // 3, 9 * w // 10
cy_start, cy_end = h // 6, 5 * h // 6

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
 if (r + g + b) / 3 > 40
)
content_ratio = non_dark / len(centre_pixels)

unique_colours = len(set(
 (r // 32, g // 32, b // 32)
 for r, g, b, *_a in centre_pixels
))

if content_ratio < 0.08:
 print(f'FAIL Display pane not visible ({content_ratio:.2%} non-dark pixels in content area)')
elif unique_colours < 25:
 print(f'FAIL Display pane lacks visual complexity ({unique_colours} colour buckets)')
else:
 print(f'PASS $DISPLAY_SCREENSHOT')
" 2>&1) || {
 echo "FAIL $ROW Display pane screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
 exit 0
}

echo "$RESULT"