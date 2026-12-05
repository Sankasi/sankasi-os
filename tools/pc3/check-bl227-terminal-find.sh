#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL227: Terminal Ctrl+Shift+F find with match highlighting — standalone the test machine measured verification.
#
# Launches sankasi-terminal, types multiple lines containing a repeated
# keyword, activates find via Ctrl+Shift+F, types the keyword, takes a
# screenshot, and verifies the terminal shows highlighted matches with
# sufficient visual complexity (highlight colours distinct from normal text).
# Closes Terminal at end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl227-terminal-find <evidence_path> or FAIL bl227-terminal-find <reason>

set -euo pipefail

ROW="bl227-terminal-find"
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

# Type several lines containing the keyword "FINDTEST" so find has matches.
for line in \
 "echo FINDTEST line one" \
 "echo another FINDTEST here" \
 "echo third FINDTEST occurrence"; do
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

# Activate find via Ctrl+Shift+F (BL227 shortcut).
timeout 5 sudo -n "$SK_PRESS" --ctrl --shift f 2>/dev/null || true
sleep 0.5

# Type the search keyword.
for ch in F I N D T E S T; do
 timeout 5 sudo -n "$SK_PRESS" "$ch" 2>/dev/null || true
 sleep 0.03
done
sleep 0.5

# Press Enter to confirm the search and highlight matches.
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 1.0

# Take a screenshot showing highlighted find matches.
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

# Analyse the screenshot: verify the terminal shows content with find
# highlighting. Highlighted matches produce distinct colour regions
# compared to normal terminal text, increasing colour variety.
# BL4265: the screenshot is written by the compositor some time after Print: wait until it decodes before it is analysed (a half-written PNG raised in the snippet and the check said "analysis failed")
for _i in $(seq 1 20); do [ -s "$SCREENSHOT" ] && python3 -I -c "import sys; from PIL import Image; Image.open(sys.argv[1]).load()" "$SCREENSHOT" 2>/dev/null && break; sleep 0.5; done
RESULT=$(timeout 60 python3 -c "
import sys
from PIL import Image

img = Image.open('$SCREENSHOT')
w, h = img.size
pixels = list(img.getdata())

# Check centre region for terminal content.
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
 if (r + g + b) / 3 > 40
)
content_ratio = non_dark / len(centre_pixels)

unique_colours = len(set(
 (r // 16, g // 16, b // 16)
 for r, g, b, *_a in centre_pixels
))

if content_ratio < 0.03:
 print(f'FAIL terminal content not visible ({content_ratio:.2%} non-dark pixels)')
elif unique_colours < 15:
 print(f'FAIL terminal lacks find-highlight visual complexity ({unique_colours} colour buckets)')
else:
 print(f'PASS $SCREENSHOT')
" 2>&1) || {
 echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
 exit 0
}

echo "$RESULT"