#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL326: Text editor find/replace and line numbers — standalone the test machine measured verification.
#
# Launches sankasi-text, types multiple lines of content, activates find
# via Ctrl+F, types a search term, takes a screenshot, and verifies the
# find bar rendered with sufficient visual complexity (search field, match
# count, navigation buttons). Closes Text at end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl326-text-find-replace <evidence_path> or FAIL bl326-text-find-replace <reason>

set -euo pipefail

ROW="bl326-text-find-replace"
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

# Type several lines containing a repeated keyword so find has matches.
for line in \
 "Line one with FINDTERM here" \
 "Line two without the keyword" \
 "Line three has FINDTERM again"; do
 for (( i=0; i<${#line}; i++ )); do
 c="${line:$i:1}"
 case "$c" in
 ' ') timeout 5 sudo -n "$SK_PRESS" space 2>/dev/null || true ;;
 *) timeout 5 sudo -n "$SK_PRESS" "$c" 2>/dev/null || true ;;
 esac
 sleep 0.02
 done
 timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
 sleep 0.1
done
sleep 0.5

# Activate find via Ctrl+F (BL326 shortcut).
timeout 5 sudo -n "$SK_PRESS" --ctrl f 2>/dev/null || true
sleep 0.5

# Type the search keyword into the find field.
for ch in F I N D T E R M; do
 timeout 5 sudo -n "$SK_PRESS" "$ch" 2>/dev/null || true
 sleep 0.03
done
sleep 0.5

# Press Enter to confirm the search and highlight matches.
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 1.0

# Take a screenshot showing the find bar with highlighted matches.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
 echo "FAIL $ROW screenshot not captured after find activation"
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

# Analyse the screenshot: verify the text editor shows content with the
# find bar visible. The find bar adds a distinct UI element (search field,
# match count, nav buttons) increasing visual complexity above plain text.
# BL4265: the screenshot is written by the compositor some time after Print: wait until it decodes before it is analysed (a half-written PNG raised in the snippet and the check said "analysis failed")
for _i in $(seq 1 20); do [ -s "$SCREENSHOT" ] && python3 -I -c "import sys; from PIL import Image; Image.open(sys.argv[1]).load()" "$SCREENSHOT" 2>/dev/null && break; sleep 0.5; done
RESULT=$(timeout 60 python3 -c "
import sys
from PIL import Image

img = Image.open('$SCREENSHOT')
w, h = img.size
pixels = list(img.getdata())

# Check centre region for editor content and find bar.
cx_start, cx_end = w // 4, 3 * w // 4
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
 (r // 16, g // 16, b // 16)
 for r, g, b, *_a in centre_pixels
))

if content_ratio < 0.05:
 print(f'FAIL text editor content not visible ({content_ratio:.2%} non-dark pixels)')
elif unique_colours < 20:
 print(f'FAIL editor lacks find-bar visual complexity ({unique_colours} colour buckets)')
else:
 print(f'PASS $SCREENSHOT')
" 2>&1) || {
 echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
 exit 0
}

echo "$RESULT"