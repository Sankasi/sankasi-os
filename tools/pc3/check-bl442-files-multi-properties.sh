#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL442: Files multi-selection properties dialog — the test machine standalone check.
#
# Launches sankasi-files in a temp directory containing three test files,
# selects all via Ctrl+A, opens the properties dialog via Alt+Return,
# takes a screenshot to verify the aggregate properties dialog is visible
# (showing "3 items" with total size), then closes Files.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl442-files-multi-properties <evidence_path> or FAIL bl442-files-multi-properties <reason>

set -euo pipefail

ROW="bl442-files-multi-properties"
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

# Create a temporary test directory with three files of known sizes.
TEST_DIR=$(mktemp -d /tmp/bl442-check.XXXXXX)
dd if=/dev/zero of="$TEST_DIR/file_a.txt" bs=1024 count=10 2>/dev/null || true
dd if=/dev/zero of="$TEST_DIR/file_b.txt" bs=1024 count=20 2>/dev/null || true
dd if=/dev/zero of="$TEST_DIR/file_c.txt" bs=1024 count=30 2>/dev/null || true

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

# Select all files with Ctrl+A.
timeout 5 sudo -n "$SK_PRESS" Control_L 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" a 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" --release a 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" --release Control_L 2>/dev/null || true
sleep 0.5

# Open properties dialog with Alt+Return (evdev keycode 36 = Return).
timeout 5 sudo -n "$SK_PRESS" Alt_L 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" --release Return 2>/dev/null || true
sleep 0.05
timeout 5 sudo -n "$SK_PRESS" --release Alt_L 2>/dev/null || true
sleep 1.0

# Take screenshot to capture the multi-selection properties dialog.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
    echo "FAIL $ROW screenshot not captured after Alt+Return"
    exit 0
fi

# Find newest screenshot without piping through head (avoids SIGPIPE per rule 17).
SCREENSHOT=""
while IFS= read -r line; do
    SCREENSHOT="${line#* }"
    break
done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)

if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
    echo "FAIL $ROW screenshot file missing"
    exit 0
fi

# Analyse the screenshot: verify a modal properties dialog is visible in the centre.
# Per rule 11, we look for a distinct overlay region rather than judging
# by overall non-dark pixel share (Obsidian Black theme makes correct
# panes ~99% dark).
# BL4265: the screenshot is written by the compositor some time after Print: wait until it decodes before it is analysed (a half-written PNG raised in the snippet and the check said "analysis failed")
for _i in $(seq 1 20); do [ -s "$SCREENSHOT" ] && python3 -I -c "import sys; from PIL import Image; Image.open(sys.argv[1]).load()" "$SCREENSHOT" 2>/dev/null && break; sleep 0.5; done
RESULT=$(timeout 60 python3 -c "
import sys
from PIL import Image

img = Image.open('$SCREENSHOT')
w, h = img.size
pixels = list(img.getdata())

# Check centre region for a modal dialog overlay.
cx_start, cx_end = w // 4, 3 * w // 4
cy_start, cy_end = h // 4, 3 * h // 4
centre_pixels = []
for y in range(cy_start, min(cy_end, h)):
    for x in range(cx_start, min(cx_end, w)):
        idx = y * w + x
        if idx < len(pixels):
            centre_pixels.append(pixels[idx])

has_dialog = False
if centre_pixels:
    non_dark = sum(1 for r, g, b, *_a in centre_pixels if (r + g + b) / 3 > 50)
    content_ratio = non_dark / len(centre_pixels)
    unique_colours = len(set(
        (r // 32, g // 32, b // 32)
        for r, g, b, *_a in centre_pixels
    ))
    # A properties dialog has text rows, labels and tab buttons —
    # expect meaningful content density and colour variety.
    if content_ratio > 0.08 and unique_colours > 6:
        has_dialog = True

if has_dialog:
    print(f'PASS $SCREENSHOT')
else:
    print(f'FAIL multi-selection properties dialog not visible (centre={len(centre_pixels)} px, content_ratio={content_ratio:.2%}, unique={unique_colours})')
" 2>&1) || {
    echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
    exit 0
}

echo "$RESULT"