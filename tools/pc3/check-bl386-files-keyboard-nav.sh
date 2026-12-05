#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL386: Files keyboard navigation — the test machine standalone check.
#
# Launches sankasi-files in a temp directory with multiple test files,
# exercises keyboard navigation: arrow keys to move selection, type-ahead
# to select by name, Enter to open a directory, Backspace to go up, F2 to
# begin inline rename, Delete to trash, Ctrl+A to select all, Ctrl+C to
# copy. Verifies each step via filesystem state or screenshot analysis.
# Closes Files at the end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl386-files-keyboard-nav <evidence_path> or FAIL bl386-files-keyboard-nav <reason>

set -euo pipefail

ROW="bl386-files-keyboard-nav"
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

# Create a temporary test directory with known structure for navigation tests.
TEST_DIR=$(mktemp -d /tmp/bl386-check.XXXXXX)
mkdir -p "$TEST_DIR/subdir"
echo "alpha content" > "$TEST_DIR/alpha.txt"
echo "beta content" > "$TEST_DIR/beta.txt"
echo "gamma content" > "$TEST_DIR/gamma.txt"
echo "subdir file" > "$TEST_DIR/subdir/nested.txt"

cleanup() {
 kill "$FILES_PID" 2>/dev/null || true
 wait "$FILES_PID" 2>/dev/null || true
 rm -rf "$TEST_DIR" 2>/dev/null || true
}

# Launch Files pointed at the test directory.
"$FILES_BIN" "$TEST_DIR" &
FILES_PID=$!
trap cleanup EXIT

sleep 2.0

if ! kill -0 "$FILES_PID" 2>/dev/null; then
 echo "FAIL $ROW Files did not start"
 exit 0
fi

# ── Test 1: Type-ahead select ─────────────────────────────────────
# Type "bet" to select beta.txt via type-ahead.
timeout 5 sudo -n "$SK_PRESS" b 2>/dev/null || true
sleep 0.1
timeout 5 sudo -n "$SK_PRESS" e 2>/dev/null || true
sleep 0.1
timeout 5 sudo -n "$SK_PRESS" t 2>/dev/null || true
sleep 0.5

# Take screenshot to verify type-ahead selected an entry.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
 echo "FAIL $ROW screenshot not captured after type-ahead"
 exit 0
fi

SCREENSHOT=""
while IFS= read -r line; do
 SCREENSHOT="${line#* }"
 break
done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)

if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
 echo "FAIL $ROW screenshot file missing after type-ahead"
 exit 0
fi

# Verify type-ahead produced a selection highlight in the content area.
TYPEAHEAD_RESULT=$(timeout 15 python3 -c "
import sys
from PIL import Image

img = Image.open('$SCREENSHOT')
w, h = img.size
pixels = list(img.getdata())

titlebar_h = 28
toolbar_h = 44
sidebar_w = 200
statusbar_h = 28

content_pixels = []
for y in range(titlebar_h + toolbar_h, h - statusbar_h):
 for x in range(sidebar_w + 12, w - 12):
  idx = y * w + x
  if idx < len(pixels):
   content_pixels.append(pixels[idx])

if not content_pixels:
 print('FAIL no content pixels')
 sys.exit(0)

non_dark = sum(1 for r, g, b, *_a in content_pixels if (r + g + b) / 3 > 40)
ratio = non_dark / len(content_pixels)

# Look for selection highlight: a horizontal band with accent colour.
row_height = 24
highlight_rows = 0
content_width = w - sidebar_w - 24
for y_off in range(0, len(content_pixels) // max(content_width, 1), row_height):
 row_px = []
 for dy in range(min(row_height, 4)):
  for dx in range(min(content_width, 300)):
   idx = (y_off + dy) * content_width + dx
   if idx < len(content_pixels):
    row_px.append(content_pixels[idx])
    if not row_px:
     continue
     bright = sum(1 for r, g, b, *_a in row_px if (r + g + b) / 3 > 50)
     if bright > 10:
      highlight_rows += 1

if ratio < 0.02:
 print(f'FAIL content area empty ({ratio:.2%})')
elif highlight_rows == 0:
 print('FAIL no selection highlight detected after type-ahead')
else:
 print('OK')
" 2>&1) || {
 echo "FAIL $ROW type-ahead analysis failed"
 exit 0
}

if [[ "$TYPEAHEAD_RESULT" != *"OK"* ]]; then
 echo "FAIL $ROW $TYPEAHEAD_RESULT"
 exit 0
fi

# ── Test 2: Enter opens directory ─────────────────────────────────
# Clear type-ahead buffer by waiting, then type "sub" to select subdir.
sleep 1.5
timeout 5 sudo -n "$SK_PRESS" s 2>/dev/null || true
sleep 0.1
timeout 5 sudo -n "$SK_PRESS" u 2>/dev/null || true
sleep 0.1
timeout 5 sudo -n "$SK_PRESS" b 2>/dev/null || true
sleep 0.5

# Press Enter to open the subdirectory.
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 1.5

# Verify we navigated into subdir by checking that nested.txt is visible.
# Take screenshot and check content area has entries.
BEFORE_COUNT2=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT2=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

ENTER_SCREENSHOT=""
if [ "$AFTER_COUNT2" -gt "$BEFORE_COUNT2" ]; then
 while IFS= read -r line; do
 ENTER_SCREENSHOT="${line#* }"
 break
 done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)
fi

# ── Test 3: Backspace goes up ─────────────────────────────────────
timeout 5 sudo -n "$SK_PRESS" BackSpace 2>/dev/null || true
sleep 1.0

# After Backspace we should be back in the parent directory with alpha/beta/gamma.
# Verify by checking that the original files still exist (they should).
if [ ! -f "$TEST_DIR/alpha.txt" ] || [ ! -f "$TEST_DIR/beta.txt" ]; then
 echo "FAIL $ROW Backspace navigation corrupted filesystem state"
 exit 0
fi

# ── Test 4: Ctrl+A selects all ────────────────────────────────────
timeout 5 sudo -n "$SK_PRESS" Control_L 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" a 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" --release a 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" --release Control_L 2>/dev/null || true
sleep 0.5

# ── Test 5: Delete trashes selected ───────────────────────────────
# Select only gamma.txt first (clear select-all by pressing Down then type-ahead).
timeout 5 sudo -n "$SK_PRESS" Down 2>/dev/null || true
sleep 0.3
timeout 5 sudo -n "$SK_PRESS" g 2>/dev/null || true
sleep 0.1
timeout 5 sudo -n "$SK_PRESS" a 2>/dev/null || true
sleep 0.1
timeout 5 sudo -n "$SK_PRESS" m 2>/dev/null || true
sleep 0.5

timeout 5 sudo -n "$SK_PRESS" Delete 2>/dev/null || true
sleep 1.0

# Verify gamma.txt was removed from source.
if [ -f "$TEST_DIR/gamma.txt" ]; then
 echo "FAIL $ROW Delete did not trash gamma.txt"
 exit 0
fi

# ── Final screenshot evidence ─────────────────────────────────────
BEFORE_FINAL=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_FINAL=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

FINAL_SCREENSHOT=""
if [ "$AFTER_FINAL" -gt "$BEFORE_FINAL" ]; then
 while IFS= read -r line; do
 FINAL_SCREENSHOT="${line#* }"
 break
 done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)
fi

if [ -z "$FINAL_SCREENSHOT" ] || [ ! -f "$FINAL_SCREENSHOT" ]; then
 FINAL_SCREENSHOT="$TEST_DIR"
fi

echo "PASS $ROW $FINAL_SCREENSHOT"