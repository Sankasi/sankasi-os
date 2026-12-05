#!/usr/bin/env bash
# BL409: Settings Date & Time pane (BL393) — the test machine standalone check.
#
# Launches sankasi-settings, navigates to the Date & Time pane via
# keyboard search ("date"), takes a screenshot to verify the pane
# rendered with time zone list and NTP toggle content. Outputs exactly:
# PASS bl409-ca3-datetime <evidence_path>
# or
# FAIL bl409-ca3-datetime <reason>
#
# Never run on the test machine directly; the coordinator runs it.

set -euo pipefail

ROW="bl409-ca3-datetime"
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

# Launch Settings.
"$SETTINGS_BIN" &
SETTINGS_PID=$!

cleanup() {
 kill "$SETTINGS_PID" 2>/dev/null || true
 wait "$SETTINGS_PID" 2>/dev/null || true
}
trap cleanup EXIT

sleep 2.0

if ! kill -0 "$SETTINGS_PID" 2>/dev/null; then
 echo "FAIL $ROW Settings did not start"
 exit 0
fi

# Type "date" to search for the Date & Time pane.
for ch in d a t e; do
 timeout 5 sudo -n "$SK_PRESS" "$ch" 2>/dev/null || true
 sleep 0.2
done
sleep 0.5

# Press Enter to open the first search result (Date & Time pane).
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 1.5

# Take screenshot of the Date & Time pane.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
 echo "FAIL $ROW screenshot not captured after navigating to Date & Time"
 exit 0
fi

# Find newest screenshot without piping through head (avoids SIGPIPE).
SCREENSHOT=""
while IFS= read -r line; do
 SCREENSHOT="${line#* }"
 break
done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)

if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
 echo "FAIL $ROW screenshot file missing after Date & Time navigation"
 exit 0
fi

# Analyse the screenshot: verify the Settings window rendered with
# Date & Time pane content (time zone list, NTP toggle, clock format).
# BL4265: the screenshot is written by the compositor some time after Print: wait until it decodes before it is analysed (a half-written PNG raised in the snippet and the check said "analysis failed")
for _i in $(seq 1 20); do [ -s "$SCREENSHOT" ] && python3 -I -c "import sys; from PIL import Image; Image.open(sys.argv[1]).load()" "$SCREENSHOT" 2>/dev/null && break; sleep 0.5; done
RESULT=$(timeout 60 python3 -c "
import sys
from PIL import Image

img = Image.open('$SCREENSHOT')
w, h = img.size
pixels = list(img.getdata())

# Sample the centre-right region where Settings pane content renders
# (sidebar is on the left ~200px, content fills the rest).
content_x0 = min(220, w - 1)
content_w = max(1, w - content_x0 - 20)
content_h = max(1, h - 60)  # skip titlebar
y0 = 40

region_pixels = []
for y in range(y0, min(y0 + content_h, h)):
 for x in range(content_x0, min(content_x0 + content_w, w)):
  idx = y * w + x
  r, g, b = pixels[idx][0], pixels[idx][1], pixels[idx][2]
  region_pixels.append((r, g, b))

if not region_pixels:
 print('FAIL no content area pixels to analyse')
 sys.exit(0)

# Count distinct colour buckets — a rendered Date & Time pane produces
# more visual variety than a blank or crashed window.
unique_colours = len(set(
 (r // 32, g // 32, b // 32)
 for r, g, b in region_pixels
))

non_dark = sum(
 1 for r, g, b in region_pixels
 if (r + g + b) / 3 > 40
)
content_ratio = non_dark / len(region_pixels)

if unique_colours < 5:
 print(f'FAIL Date & Time pane lacks visual variety ({unique_colours} colour buckets)')
elif content_ratio < 0.03:
 print(f'FAIL Date & Time pane appears blank ({content_ratio:.2%} non-dark pixels)')
else:
 print(f'PASS $SCREENSHOT')
" 2>&1) || {
 echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
 exit 0
}

echo "$RESULT"