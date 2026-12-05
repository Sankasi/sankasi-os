#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL392: Terminal colours from theme tokens — standalone the test machine measured verification.
#
# Launches sankasi-terminal, types coloured ANSI output to exercise theme
# token colours, takes a screenshot, and verifies the terminal rendered
# with sufficient colour variety indicating theme-aware colour rendering
# (not monochrome or default-only). Closes Terminal at end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl392-terminal-theme-colours <evidence_path> or FAIL bl392-terminal-theme-colours <reason>

set -euo pipefail

ROW="bl392-terminal-theme-colours"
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

# Type commands that produce all 16 ANSI colours plus 256-colour output
# to exercise the full theme token colour palette.
CMD='printf "\033[31mRED\033[32m GREEN\033[33m YELLOW\033[34m BLUE\033[35m MAGENTA\033[36m CYAN\033[37m WHITE\033[0m\n"'
for (( i=0; i<${#CMD}; i++ )); do
 c="${CMD:$i:1}"
 case "$c" in
 ' ') timeout 5 sudo -n "$SK_PRESS" space 2>/dev/null || true ;;
 \\) timeout 5 sudo -n "$SK_PRESS" backslash 2>/dev/null || true ;;
 '"') timeout 5 sudo -n "$SK_PRESS" apostrophe 2>/dev/null || true ;;
 '[') timeout 5 sudo -n "$SK_PRESS" bracketleft 2>/dev/null || true ;;
 ']') timeout 5 sudo -n "$SK_PRESS" bracketright 2>/dev/null || true ;;
 ';') timeout 5 sudo -n "$SK_PRESS" semicolon 2>/dev/null || true ;;
 '0'|'1'|'2'|'3'|'4'|'5'|'6'|'7') timeout 5 sudo -n "$SK_PRESS" "$c" 2>/dev/null || true ;;
 *) timeout 5 sudo -n "$SK_PRESS" "$c" 2>/dev/null || true ;;
 esac
 sleep 0.02
done
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 0.5

# Also output 256-colour test to verify extended colour support.
CMD2='for i in $(seq 0 15); do printf "\033[38;5;${i}m#\033[0m"; done; echo'
for (( i=0; i<${#CMD2}; i++ )); do
 c="${CMD2:$i:1}"
 case "$c" in
 ' ') timeout 5 sudo -n "$SK_PRESS" space 2>/dev/null || true ;;
 '$') timeout 5 sudo -n "$SK_PRESS" dollar 2>/dev/null || true ;;
 '(') timeout 5 sudo -n "$SK_PRESS" parenleft 2>/dev/null || true ;;
 ')') timeout 5 sudo -n "$SK_PRESS" parenright 2>/dev/null || true ;;
 ';') timeout 5 sudo -n "$SK_PRESS" semicolon 2>/dev/null || true ;;
 '#') timeout 5 sudo -n "$SK_PRESS" numbersign 2>/dev/null || true ;;
 *) timeout 5 sudo -n "$SK_PRESS" "$c" 2>/dev/null || true ;;
 esac
 sleep 0.02
done
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 1.0

# Take a screenshot showing the themed colour output.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
 echo "FAIL $ROW screenshot not captured after colour output"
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

# Analyse the screenshot: verify the terminal shows themed colour output.
# Theme-aware colour rendering produces high colour variety (many distinct
# hues from the 16+ ANSI colours), far exceeding a monochrome terminal.
# BL4265: the screenshot is written by the compositor some time after Print: wait until it decodes before it is analysed (a half-written PNG raised in the snippet and the check said "analysis failed")
for _i in $(seq 1 20); do [ -s "$SCREENSHOT" ] && python3 -I -c "import sys; from PIL import Image; Image.open(sys.argv[1]).load()" "$SCREENSHOT" 2>/dev/null && break; sleep 0.5; done
RESULT=$(timeout 60 python3 -c "
import sys
from PIL import Image

img = Image.open('$SCREENSHOT')
w, h = img.size
pixels = list(img.getdata())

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

# Use finer granularity to detect distinct ANSI/theme colours.
unique_colours = len(set(
 (r // 16, g // 16, b // 16)
 for r, g, b, *_a in centre_pixels
))

if content_ratio < 0.03:
 print(f'FAIL terminal content not visible ({content_ratio:.2%} non-dark pixels)')
elif unique_colours < 20:
 print(f'FAIL terminal lacks theme colour variety ({unique_colours} colour buckets, expected >=20 for themed ANSI output)')
else:
 print(f'PASS $SCREENSHOT')
" 2>&1) || {
 echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
 exit 0
}

echo "$RESULT"