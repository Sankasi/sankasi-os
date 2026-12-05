#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL316: Files archive browser (open zip/tar as folder, extract selection) — the test machine standalone check.
#
# Launches sankasi-files in a temp directory containing a test zip archive,
# opens the archive by selecting it and pressing Enter (which should browse
# its contents as a virtual folder), takes a screenshot, and verifies the
# content area shows archive entries rather than the parent directory listing.
# Closes Files at the end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl316-files-archive-browser <evidence_path> or FAIL bl316-files-archive-browser <reason>

set -euo pipefail

ROW="bl316-files-archive-browser"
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

# Check that zip/unzip are available.
if ! command -v zip >/dev/null 2>&1; then
 echo "FAIL $ROW zip not installed on system"
 exit 0
fi

# Create a temporary test directory with a known file, then zip it.
TEST_DIR=$(mktemp -d /tmp/bl316-check.XXXXXX)
echo "BL316 archive browser test content" > "$TEST_DIR/inside.txt"
echo "another file in archive" > "$TEST_DIR/nested.log"
(cd "$TEST_DIR" && zip -q testarchive.zip inside.txt nested.log) || {
 echo "FAIL $ROW could not create test archive"
 rm -rf "$TEST_DIR"
 exit 0
}

# Remove the original files so only the archive remains in the directory.
rm -f "$TEST_DIR/inside.txt" "$TEST_DIR/nested.log"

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

# Select the archive via type-ahead search.
timeout 5 sudo -n "$SK_PRESS" t 2>/dev/null || true
sleep 0.1
timeout 5 sudo -n "$SK_PRESS" e 2>/dev/null || true
sleep 0.1
timeout 5 sudo -n "$SK_PRESS" s 2>/dev/null || true
sleep 0.5

# Open the archive as a virtual folder by pressing Enter.
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 2.0

# Take screenshot of the archive browser view.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
 echo "FAIL $ROW screenshot not captured after opening archive"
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

# Analyse the screenshot: verify the content area shows archive entries.
# When browsing an archive, the content area should list the archive's
# internal entries (inside.txt, nested.log) rather than showing just the
# single .zip file from the parent directory. We check for multiple rows
# of non-background content indicating more than one entry is listed.
# BL4265: the screenshot is written by the compositor some time after Print: wait until it decodes before it is analysed (a half-written PNG raised in the snippet and the check said "analysis failed")
for _i in $(seq 1 20); do [ -s "$SCREENSHOT" ] && python3 -I -c "import sys; from PIL import Image; Image.open(sys.argv[1]).load()" "$SCREENSHOT" 2>/dev/null && break; sleep 0.5; done
RESULT=$(timeout 60 python3 -c "
import sys
from PIL import Image

img = Image.open('$SCREENSHOT')
w, h = img.size
pixels = list(img.getdata())

titlebar_h = 28
toolbar_h = 44
sidebar_w = 200
statusbar_h = 28

# Content area: right of sidebar, below toolbar, above status bar.
content_pixels = []
for y in range(titlebar_h + toolbar_h, h - statusbar_h):
 for x in range(sidebar_w + 12, w - 12):
  idx = y * w + x
  if idx < len(pixels):
   content_pixels.append(pixels[idx])

if not content_pixels:
 print('FAIL no content pixels to analyse')
 sys.exit(0)

non_dark = sum(
 1 for r, g, b, *_a in content_pixels
 if (r + g + b) / 3 > 40
)
content_ratio = non_dark / len(content_pixels)

# Count distinct horizontal bands with content — each entry row should be
# a separate band. Archive with 2 files should show at least 2 rows.
row_height = 24
rows_with_content = 0
total_rows = 0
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
     total_rows += 1
     bright = sum(1 for r, g, b, *_a in row_px if (r + g + b) / 3 > 50)
     if bright > 5:
      rows_with_content += 1

if content_ratio < 0.02:
 print(f'FAIL content area empty ({content_ratio:.2%} non-dark)')
elif rows_with_content < 2:
 print(f'FAIL archive browser shows fewer than 2 entry rows ({rows_with_content}/{total_rows}) — may not have opened archive')
else:
 print(f'PASS $SCREENSHOT')
" 2>&1) || {
 echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
 exit 0
}

echo "$RESULT"