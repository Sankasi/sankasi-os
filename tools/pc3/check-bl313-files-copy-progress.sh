#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL313: Files copy/move progress dialog with pause/cancel and conflict
#        resolution — the test machine standalone check.
#
# Launches sankasi-files in a temp source directory containing several test
# files, selects them via Ctrl+A, copies with Ctrl+C, navigates to a
# destination subdirectory, pastes with Ctrl+V, then takes a screenshot to
# verify the progress dialog is visible (per rule 11: centre-region content
# density + colour variety, not overall non-dark share). Cleans up afterwards.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl313-files-copy-progress <evidence_path>
#              or: FAIL bl313-files-copy-progress <reason>

set -euo pipefail

ROW="bl313-files-copy-progress"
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

# Create source and destination directories with test files large enough
# to make the progress dialog visible for at least one frame.
SRC_DIR=$(mktemp -d /tmp/bl313-src.XXXXXX)
DST_DIR="$SRC_DIR/dest"
mkdir -p "$DST_DIR" || {
    echo "FAIL $ROW could not create test directories"
    rm -rf "$SRC_DIR"
    exit 0
}

# Generate several files totalling ~5 MiB so the transfer takes long
# enough for the progress dialog to render and be captured.
for i in $(seq 1 5); do
    dd if=/dev/urandom of="$SRC_DIR/file_${i}.bin" bs=1M count=1 status=none 2>/dev/null || true
done

cleanup() {
    kill "$FILES_PID" 2>/dev/null || true
    wait "$FILES_PID" 2>/dev/null || true
    rm -rf "$SRC_DIR" 2>/dev/null || true
}

# Launch Files pointed at the source directory.
"$FILES_BIN" "$SRC_DIR" &
FILES_PID=$!
trap cleanup EXIT

sleep 2.0

if ! kill -0 "$FILES_PID" 2>/dev/null; then
    echo "FAIL $ROW Files did not start"
    exit 0
fi

# Wait for the Files window to appear in the inspect report (rule 5).
INSPECT_SOCK="${XDG_RUNTIME_DIR}/sankasi/compositor.sock"
FOUND_WINDOW=false
for _attempt in $(seq 1 20); do
    if [ -S "$INSPECT_SOCK" ]; then
        REPORT=$(timeout 2 socat - UNIX-CONNECT:"$INSPECT_SOCK" </dev/null 2>/dev/null || true)
        if echo "$REPORT" | grep -q 'sankasi-files\|files' 2>/dev/null; then
            FOUND_WINDOW=true
            break
        fi
    fi
    sleep 0.5
done

if [ "$FOUND_WINDOW" != "true" ]; then
    echo "FAIL $ROW Files window did not appear in inspect report within 10 s"
    exit 0
fi

# Select all files with Ctrl+A, then copy with Ctrl+C.
"$SK_PRESS" ctrl+a
sleep 0.3
"$SK_PRESS" ctrl+c
sleep 0.5

# Navigate into the destination subdirectory.
"$SK_PRESS" d e s t Return
sleep 1.0

# Paste with Ctrl+V to trigger the copy progress dialog.
"$SK_PRESS" ctrl+v
sleep 1.5

# Take a screenshot via Print key (rule 4: poll for new file).
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' 2>/dev/null | wc -l)
"$SK_PRESS" Print

SCREENSHOT=""
for _wait in $(seq 1 50); do
    AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' 2>/dev/null | wc -l)
    if [ "$AFTER_COUNT" -gt "$BEFORE_COUNT" ]; then
        # Find newest screenshot without piping through head (rule 17).
        while IFS= read -r line; do
            SCREENSHOT="${line#* }"
            break
        done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)
        break
    fi
    sleep 0.1
done

if [ -z "$SCREENSHOT" ] || [ ! -f "$SCREENSHOT" ]; then
    echo "FAIL $ROW screenshot file missing after Print"
    exit 0
fi

# Analyse the screenshot: verify a progress dialog is visible in the centre.
# Per rule 11, we look for a distinct overlay region rather than judging by
# overall non-dark pixel share (Obsidian Black theme makes correct panes
# ~99% dark). A progress dialog has a bar, percentage text, filename and
# buttons — expect meaningful content density and colour variety.
# BL4265: the screenshot is written by the compositor some time after Print: wait until it decodes before it is analysed (a half-written PNG raised in the snippet and the check said "analysis failed")
for _i in $(seq 1 20); do [ -s "$SCREENSHOT" ] && python3 -I -c "import sys; from PIL import Image; Image.open(sys.argv[1]).load()" "$SCREENSHOT" 2>/dev/null && break; sleep 0.5; done
RESULT=$(timeout 60 python3 -c "
import sys
from PIL import Image

img = Image.open('$SCREENSHOT')
w, h = img.size
pixels = list(img.getdata())

# Check centre region for a modal progress dialog overlay.
cx_start, cx_end = w // 4, 3 * w // 4
cy_start, cy_end = h // 4, 3 * h // 4
centre_pixels = []
for y in range(cy_start, min(cy_end, h)):
    for x in range(cx_start, min(cx_end, w)):
        idx = y * w + x
        if idx < len(pixels):
            centre_pixels.append(pixels[idx])

has_dialog = False
content_ratio = 0.0
unique_colours = 0
if centre_pixels:
    non_dark = sum(1 for r, g, b, *_a in centre_pixels if (r + g + b) / 3 > 50)
    content_ratio = non_dark / len(centre_pixels)
    unique_colours = len(set(
        (r // 32, g // 32, b // 32)
        for r, g, b, *_a in centre_pixels
    ))
    # A copy progress dialog has a progress bar, percentage/filename text,
    # and cancel/pause buttons — expect content density and colour variety.
    if content_ratio > 0.06 and unique_colours > 5:
        has_dialog = True

if has_dialog:
    print(f'PASS $SCREENSHOT')
else:
    print(f'FAIL copy progress dialog not visible (centre={len(centre_pixels)} px, content_ratio={content_ratio:.2%}, unique={unique_colours})')
" 2>&1) || {
    echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
    exit 0
}

echo "$RESULT"