#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL149: Files recursive search — standalone the test machine measured verification.
#
# Creates a nested directory structure with uniquely named files, launches
# sankasi-files, activates search via Ctrl+F or the toolbar search field,
# types a keyword matching one of the test files, takes a screenshot, and
# verifies the search results rendered with sufficient visual complexity
# (result entries visible). Closes Files at end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl149-files-search <evidence_path> or FAIL bl149-files-search <reason>

set -euo pipefail

ROW="bl149-files-search"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
TEST_DIR="$HOME/bl149-search-test"
mkdir -p "$EVIDENCE_DIR" "$TEST_DIR/subdir1/deep" "$TEST_DIR/subdir2"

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

# Create test files with a unique searchable name across nested directories.
echo "content" > "$TEST_DIR/searchable-alpha.txt"
echo "content" > "$TEST_DIR/subdir1/searchable-beta.txt"
echo "content" > "$TEST_DIR/subdir1/deep/searchable-gamma.txt"
echo "content" > "$TEST_DIR/subdir2/searchable-delta.txt"

cleanup() {
 kill "$FILES_PID" 2>/dev/null || true
 wait "$FILES_PID" 2>/dev/null || true
 rm -rf "$TEST_DIR" 2>/dev/null || true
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

# Navigate to the test directory via Ctrl+L path bar.
timeout 5 sudo -n "$SK_PRESS" --ctrl l 2>/dev/null || true
sleep 0.3

timeout 5 sudo -n "$SK_PRESS" --ctrl a 2>/dev/null || true
sleep 0.1

PATH_STR="$TEST_DIR"
for (( i=0; i<${#PATH_STR}; i++ )); do
 c="${PATH_STR:$i:1}"
 case "$c" in
 /) timeout 5 sudo -n "$SK_PRESS" slash 2>/dev/null || true ;;
 _) timeout 5 sudo -n "$SK_PRESS" underscore 2>/dev/null || true ;;
 *) timeout 5 sudo -n "$SK_PRESS" "$c" 2>/dev/null || true ;;
 esac
 sleep 0.02
done
sleep 0.2

timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 1.0

# Activate search via Ctrl+F (or click the search field area in the toolbar).
timeout 5 sudo -n "$SK_PRESS" --ctrl f 2>/dev/null || true
sleep 0.5

# Type the search keyword that matches our test files.
for ch in s e a r c h a b l e; do
 timeout 5 sudo -n "$SK_PRESS" "$ch" 2>/dev/null || true
 sleep 0.05
done
sleep 1.5

# Take a screenshot showing the search results.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
 echo "FAIL $ROW screenshot not captured after search"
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

# Analyse the screenshot: verify search results are visible.
# Search results show file entries with names and paths, producing
# significant visual complexity compared to an empty view.
# BL4265: the screenshot is written by the compositor some time after Print: wait until it decodes before it is analysed (a half-written PNG raised in the snippet and the check said "analysis failed")
for _i in $(seq 1 20); do [ -s "$SCREENSHOT" ] && python3 -I -c "import sys; from PIL import Image; Image.open(sys.argv[1]).load()" "$SCREENSHOT" 2>/dev/null && break; sleep 0.5; done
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
 print(f'FAIL search results not visible ({content_ratio:.2%} non-dark pixels in content area)')
elif unique_colours < 20:
 print(f'FAIL content area lacks search result visual complexity ({unique_colours} colour buckets)')
else:
 print(f'PASS $SCREENSHOT')
" 2>&1) || {
 echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
 exit 0
}

echo "$RESULT"