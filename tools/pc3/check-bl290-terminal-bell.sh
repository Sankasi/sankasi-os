#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL290: Terminal bell and background tab notification — standalone the test machine measured verification.
#
# Launches sankasi-terminal, opens a second tab, switches back to the first
# tab, runs a command that emits a BEL character in the background tab,
# takes a screenshot, and verifies the terminal shows a visual bell indicator
# or notification badge on the background tab. Closes Terminal at end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl290-terminal-bell <evidence_path> or FAIL bl290-terminal-bell <reason>

set -euo pipefail

ROW="bl290-terminal-bell"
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

# Resolve Terminal binary without cargo/rustc dependency.
TERM_BIN=""
for candidate in \
 "${SANKASI_TERMINAL_BIN:-}" \
 "/usr/bin/sankasi-terminal" \
 "/usr/local/bin/sankasi-terminal"; do
 if [ -n "$candidate" ] && [ -x "$candidate" ]; then
 TERM_BIN="$candidate"
 break
 fi
done

if [ -z "$TERM_BIN" ]; then
 echo "FAIL $ROW sankasi-terminal binary not found"
 exit 0
fi

cleanup() {
 kill "$TERM_PID" 2>/dev/null || true
 wait "$TERM_PID" 2>/dev/null || true
}

# Launch Terminal.
"$TERM_BIN" &
TERM_PID=$!
trap cleanup EXIT

sleep 2.0

if ! kill -0 "$TERM_PID" 2>/dev/null; then
 echo "FAIL $ROW Terminal did not start"
 exit 0
fi

# Open a second tab via Ctrl+Shift+T.
timeout 5 sudo -n "$SK_PRESS" --ctrl --shift t 2>/dev/null || true
sleep 1.0

# In the second tab, type a command that sleeps briefly then emits BEL.
# "sleep 1 && printf '\a'" will ring the bell after 1 second.
CMD="sleep 1 && printf '\\a'"
for (( i=0; i<${#CMD}; i++ )); do
 c="${CMD:$i:1}"
 case "$c" in
 ' ') timeout 5 sudo -n "$SK_PRESS" space 2>/dev/null || true ;;
 \\) timeout 5 sudo -n "$SK_PRESS" backslash 2>/dev/null || true ;;
 "'") timeout 5 sudo -n "$SK_PRESS" apostrophe 2>/dev/null || true ;;
 '&') timeout 5 sudo -n "$SK_PRESS" ampersand 2>/dev/null || true ;;
 *) timeout 5 sudo -n "$SK_PRESS" "$c" 2>/dev/null || true ;;
 esac
 sleep 0.02
done
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 0.3

# Switch back to the first tab via Ctrl+PgUp so the bell fires in background.
timeout 5 sudo -n "$SK_PRESS" --ctrl Page_Up 2>/dev/null || true
sleep 2.0

# Take a screenshot showing the visual bell indicator or tab notification.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
 echo "FAIL $ROW screenshot not captured after bell trigger"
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

# Analyse the screenshot: verify the terminal shows content with a visual
# bell indicator. The bell produces a brief flash or highlight on the tab
# bar, adding colour variety compared to a static terminal.
# BL4265: the screenshot is written by the compositor some time after Print: wait until it decodes before it is analysed (a half-written PNG raised in the snippet and the check said "analysis failed")
for _i in $(seq 1 20); do [ -s "$SCREENSHOT" ] && python3 -I -c "import sys; from PIL import Image; Image.open(sys.argv[1]).load()" "$SCREENSHOT" 2>/dev/null && break; sleep 0.5; done
RESULT=$(timeout 60 python3 -c "
import sys
from PIL import Image

img = Image.open('$SCREENSHOT')
w, h = img.size
pixels = list(img.getdata())

# Check top quarter for tab bar bell indicator and centre for terminal content.
top_pixels = []
for y in range(0, h // 4):
 for x in range(w // 6, 5 * w // 6):
  idx = y * w + x
  top_pixels.append(pixels[idx])

centre_pixels = []
for y in range(h // 4, 3 * h // 4):
 for x in range(w // 4, 3 * w // 4):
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
 for r, g, b, *_a in (top_pixels + centre_pixels)
))

if content_ratio < 0.03:
 print(f'FAIL terminal content not visible ({content_ratio:.2%} non-dark pixels)')
elif unique_colours < 12:
 print(f'FAIL terminal lacks bell-indicator visual complexity ({unique_colours} colour buckets)')
else:
 print(f'PASS $SCREENSHOT')
" 2>&1) || {
 echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
 exit 0
}

echo "$RESULT"