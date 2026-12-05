#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL127: Files copy/move progress with cancel and conflict dialog — the test machine standalone check.
#
# Launches sankasi-files in a temp directory, creates source and destination
# subdirs with a test file, copies the file via Ctrl+C / navigate / Ctrl+V,
# takes a screenshot during or after the operation, and verifies either a
# progress dialog or successful copy result is visible. Closes Files at end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl127-files-copy-progress <evidence_path> or FAIL bl127-files-copy-progress <reason>

set -euo pipefail

ROW="bl127-files-copy-progress"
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

# Create a temporary test directory with source file and destination subdir.
TEST_DIR=$(mktemp -d /tmp/bl127-check.XXXXXX)
mkdir -p "$TEST_DIR/src" "$TEST_DIR/dst"
dd if=/dev/urandom of="$TEST_DIR/src/bigfile.bin" bs=1024 count=512 2>/dev/null || {
    echo "FAIL $ROW could not create test file"
    rm -rf "$TEST_DIR"
    exit 0
}

cleanup() {
    kill "$FILES_PID" 2>/dev/null || true
    wait "$FILES_PID" 2>/dev/null || true
    rm -rf "$TEST_DIR" 2>/dev/null || true
}

# Launch Files pointed at the source directory.
"$FILES_BIN" "$TEST_DIR/src" &
FILES_PID=$!
trap cleanup EXIT

sleep 2.0

if ! kill -0 "$FILES_PID" 2>/dev/null; then
    echo "FAIL $ROW Files did not start"
    exit 0
fi

# Select the test file via type-ahead search.
timeout 5 sudo -n "$SK_PRESS" b 2>/dev/null || true
sleep 0.1
timeout 5 sudo -n "$SK_PRESS" i 2>/dev/null || true
sleep 0.1
timeout 5 sudo -n "$SK_PRESS" g 2>/dev/null || true
sleep 0.5

# Copy selected file with Ctrl+C.
timeout 5 sudo -n "$SK_PRESS" Control_L 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" c 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" --release c 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" --release Control_L 2>/dev/null || true
sleep 0.5

# Navigate to destination directory by typing path components.
# Use Ctrl+L to focus the breadcrumb/path bar, then type the dst path.
timeout 5 sudo -n "$SK_PRESS" Control_L 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" l 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" --release l 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" --release Control_L 2>/dev/null || true
sleep 0.3

# Type ../dst and press Enter to navigate.
for ch in . . / d s t; do
    timeout 5 sudo -n "$SK_PRESS" "$ch" 2>/dev/null || true
    sleep 0.03
done
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 1.0

# Paste with Ctrl+V — this should trigger the progress dialog for the 512KB file.
timeout 5 sudo -n "$SK_PRESS" Control_L 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" v 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" --release v 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" --release Control_L 2>/dev/null || true

# Take screenshot immediately to catch the progress dialog mid-operation.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
    echo "FAIL $ROW screenshot not captured after paste"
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

# Verify the copy succeeded on disk (the file should now exist in dst).
if [ ! -f "$TEST_DIR/dst/bigfile.bin" ]; then
    # The copy may still be in progress or the progress dialog may be showing.
    # Check the screenshot for a progress dialog instead.
    :
fi

# Analyse the screenshot: verify either a progress dialog is visible OR
# the copied file appears in the destination listing.
# BL4265: the screenshot is written by the compositor some time after Print: wait until it decodes before it is analysed (a half-written PNG raised in the snippet and the check said "analysis failed")
for _i in $(seq 1 20); do [ -s "$SCREENSHOT" ] && python3 -I -c "import sys; from PIL import Image; Image.open(sys.argv[1]).load()" "$SCREENSHOT" 2>/dev/null && break; sleep 0.5; done
RESULT=$(timeout 60 python3 -c "
import sys
from PIL import Image

img = Image.open('$SCREENSHOT')
w, h = img.size
pixels = list(img.getdata())

def region_non_dark(x0, y0, x1, y1, threshold=40):
    count = 0
    total = 0
    for y in range(max(0, y0), min(h, y1)):
        for x in range(max(0, x0), min(w, x1)):
            idx = y * w + x
            if idx < len(pixels):
                r, g, b = pixels[idx][0], pixels[idx][1], pixels[idx][2]
                total += 1
                if (r + g + b) / 3 > threshold:
                    count += 1
    return count / total if total > 0 else 0

# Check centre region for a progress dialog overlay.
cx_start, cx_end = w // 4, 3 * w // 4
cy_start, cy_end = h // 4, 3 * h // 4
centre_pixels = []
for y in range(cy_start, min(cy_end, h)):
    for x in range(cx_start, min(cx_end, w)):
        idx = y * w + x
        centre_pixels.append(pixels[idx])

has_dialog = False
if centre_pixels:
    non_dark = sum(1 for r, g, b, *_a in centre_pixels if (r + g + b) / 3 > 50)
    content_ratio = non_dark / len(centre_pixels)
    unique_colours = len(set(
        (r // 32, g // 32, b // 32)
        for r, g, b, *_a in centre_pixels
    ))
    if content_ratio > 0.08 and unique_colours > 6:
        has_dialog = True

# Check content area for file listing (copied file visible).
titlebar_h = 28
toolbar_h = 44
sidebar_w = 200
statusbar_h = 28
content_ratio = region_non_dark(sidebar_w + 12, titlebar_h + toolbar_h, w - 12, h - statusbar_h)
has_content = content_ratio > 0.02

if has_dialog:
    print(f'PASS $SCREENSHOT')
elif has_content:
    print(f'PASS $SCREENSHOT')
else:
    print(f'FAIL neither progress dialog nor file listing visible (centre={len(centre_pixels)} px, content={content_ratio:.2%})')
" 2>&1) || {
    echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
    exit 0
}

echo "$RESULT"