#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL214: Files Properties dialog (recursive size, permissions edit, open-with) — the test machine standalone check.
#
# Launches sankasi-files in a temp directory containing a subdirectory with
# nested files, selects the subdirectory, opens Properties via Alt+Enter,
# takes a screenshot, and verifies the properties dialog is visible with
# sufficient visual complexity indicating metadata fields (size, permissions,
# type). Closes Files at the end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl214-files-properties-dialog <evidence_path> or FAIL bl214-files-properties-dialog <reason>

set -euo pipefail

ROW="bl214-files-properties-dialog"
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

# Create a temporary test directory with a subdirectory containing nested files
# so recursive size calculation is exercised.
TEST_DIR=$(mktemp -d /tmp/bl214-check.XXXXXX)
mkdir -p "$TEST_DIR/testdir/subdir"
echo "file1 content for recursive size" > "$TEST_DIR/testdir/file1.txt"
echo "file2 content for recursive size" > "$TEST_DIR/testdir/subdir/file2.txt"
dd if=/dev/urandom of="$TEST_DIR/testdir/subdir/binary.bin" bs=1024 count=64 2>/dev/null || true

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

# Select the testdir folder via type-ahead search.
timeout 5 sudo -n "$SK_PRESS" t 2>/dev/null || true
sleep 0.1
timeout 5 sudo -n "$SK_PRESS" e 2>/dev/null || true
sleep 0.1
timeout 5 sudo -n "$SK_PRESS" s 2>/dev/null || true
sleep 0.1
timeout 5 sudo -n "$SK_PRESS" t 2>/dev/null || true
sleep 0.5

# Open Properties dialog via Alt+Enter.
timeout 5 sudo -n "$SK_PRESS" Alt_L 2>/dev/null || true
sleep 0.1
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 0.1
timeout 5 sudo -n "$SK_PRESS" --release Alt_L 2>/dev/null || true
sleep 1.5

# Take screenshot of the properties dialog.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
    echo "FAIL $ROW screenshot not captured after Properties dialog open"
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

# Analyse the screenshot: verify a properties dialog with rich metadata is visible.
# A properties dialog for a directory shows recursive size, item count,
# permissions fields, type label, dates, and possibly an icon. This produces
# significantly more visual complexity than a simple file listing.
# BL4265: the screenshot is written by the compositor some time after Print: wait until it decodes before it is analysed (a half-written PNG raised in the snippet and the check said "analysis failed")
for _i in $(seq 1 20); do [ -s "$SCREENSHOT" ] && python3 -I -c "import sys; from PIL import Image; Image.open(sys.argv[1]).load()" "$SCREENSHOT" 2>/dev/null && break; sleep 0.5; done
RESULT=$(timeout 60 python3 -c "
import sys
from PIL import Image

img = Image.open('$SCREENSHOT')
w, h = img.size
pixels = list(img.getdata())

# Properties dialog should be centred. Check centre third for overlay content.
cx_start, cx_end = w // 4, 3 * w // 4
cy_start, cy_end = h // 5, 4 * h // 5

centre_pixels = []
for y in range(cy_start, min(cy_end, h)):
    for x in range(cx_start, min(cx_end, w)):
        idx = y * w + x
        centre_pixels.append(pixels[idx])

if not centre_pixels:
    print('FAIL no centre pixels to analyse')
    sys.exit(0)

# Count non-dark pixels indicating dialog surface and text content.
non_dark = sum(
    1 for r, g, b, *_a in centre_pixels
    if (r + g + b) / 3 > 50
)
content_ratio = non_dark / len(centre_pixels)

# Count distinct colour buckets — a properties dialog has many distinct
# colours from labels, values, borders, icons, permission checkboxes.
unique_colours = len(set(
    (r // 32, g // 32, b // 32)
    for r, g, b, *_a in centre_pixels
))

# Count text-like rows: horizontal bands with alternating dark/light pixels
# indicating label-value pairs typical of a properties dialog.
row_height = 20
text_rows = 0
total_rows = 0
for y_off in range(0, len(centre_pixels) // (w // 2), row_height):
    row_px = centre_pixels[y_off:y_off + row_height * (w // 2)]
    if len(row_px) < 10:
        continue
    total_rows += 1
    bright = sum(1 for r, g, b, *_a in row_px if (r + g + b) / 3 > 80)
    dark = sum(1 for r, g, b, *_a in row_px if (r + g + b) / 3 < 60)
    if bright > 3 and dark > 3:
        text_rows += 1

if content_ratio < 0.10:
    print(f'FAIL properties dialog not visible ({content_ratio:.2%} non-dark pixels in centre)')
elif unique_colours < 8:
    print(f'FAIL centre region lacks dialog visual complexity ({unique_colours} colour buckets)')
elif total_rows > 0 and text_rows < 2:
    print(f'FAIL insufficient label-value rows detected ({text_rows}/{total_rows})')
else:
    print(f'PASS $SCREENSHOT')
" 2>&1) || {
    echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
    exit 0
}

echo "$RESULT"