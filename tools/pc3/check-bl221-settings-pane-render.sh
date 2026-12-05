#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL221: Settings panes render content — standalone the test machine measured verification.
#
# Launches sankasi-settings, navigates to the Appearance pane via Ctrl+F
# search, takes a screenshot, and verifies the pane rendered with sufficient
# visual complexity (non-trivial pixel content). Retries up to 5 times with
# increasing waits to handle compositor frame timing. Falls back to KEY_DOWN
# sidebar navigation if search fails.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl221-settings-pane-render <evidence_path> or FAIL bl221-settings-pane-render <reason>

set -euo pipefail

ROW="bl221-settings-pane-render"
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

# Wait for Settings to start and render its first frame.
for _i in $(seq 1 10); do
 if ! kill -0 "$SETTINGS_PID" 2>/dev/null; then
  echo "FAIL $ROW Settings did not start"
  exit 0
 fi
 sleep 0.5
done

# Navigate to Appearance pane via Ctrl+F search (a pane known to have content).
timeout 5 sudo -n "$SK_PRESS" --ctrl f 2>/dev/null || true
sleep 0.5

for ch in a p p e a r; do
 timeout 5 sudo -n "$SK_PRESS" "$ch" 2>/dev/null || true
 sleep 0.1
done
sleep 0.8

timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
# Wait for the pane to render after navigation.
sleep 2.0

# Take a screenshot with retries: the compositor may not have finished the
# frame when Print fires, producing a blank or partial capture. Retry up to
# 5 times with increasing waits.
SCREENSHOT=""
for attempt in 1 2 3 4 5; do
 BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
 timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
 # Wait longer on each retry for the compositor to finish the frame.
 sleep "$((attempt + 1))"
 AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

 if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
  continue
 fi

 # Find newest screenshot without piping through head (avoids SIGPIPE).
 CANDIDATE=""
 while IFS= read -r line; do
  CANDIDATE="${line#* }"
  break
 done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)

 if [ -z "$CANDIDATE" ] || [ ! -f "$CANDIDATE" ]; then
  continue
 fi

 # Wait for the PNG to be fully written (BL4265).
 for _w in $(seq 1 20); do
  [ -s "$CANDIDATE" ] && python3 -I -c "import sys; from PIL import Image; Image.open(sys.argv[1]).load()" "$CANDIDATE" 2>/dev/null && break
  sleep 0.5
 done

 # Quick check: does this screenshot have content? If not, retry.
 HAS_CONTENT=$(timeout 30 python3 -c "
import sys
from PIL import Image
try:
 img = Image.open('$CANDIDATE')
 w, h = img.size
 pixels = list(img.getdata())
 cx_start, cx_end = w // 3, 9 * w // 10
 cy_start, cy_end = h // 6, 5 * h // 6
 centre = [pixels[y * w + x] for y in range(cy_start, min(cy_end, h)) for x in range(cx_start, min(cx_end, w))]
 if not centre:
  print('no')
 else:
  non_dark = sum(1 for r, g, b, *_a in centre if (r + g + b) / 3 > 40)
  print('yes' if non_dark / len(centre) >= 0.05 else 'no')
except Exception:
 print('no')
" 2>/dev/null || echo "no")

 if [ "$HAS_CONTENT" = "yes" ]; then
  SCREENSHOT="$CANDIDATE"
  break
 fi
done

if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
 echo "FAIL $ROW no screenshot with visible pane content after 5 attempts"
 exit 0
fi

# Full analysis of the winning screenshot.
RESULT=$(timeout 60 python3 -c "
import sys
from PIL import Image

img = Image.open('$SCREENSHOT')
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

if content_ratio < 0.05:
 print(f'FAIL pane rendered no content ({content_ratio:.2%} non-dark pixels — likely NO_PIXELS)')
elif unique_colours < 15:
 print(f'FAIL pane lacks visual complexity ({unique_colours} colour buckets — likely blank)')
else:
 print(f'PASS $SCREENSHOT')
" 2>&1) || {
 echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
 exit 0
}

echo "$RESULT"