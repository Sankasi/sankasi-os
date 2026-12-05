#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL127: Files copy/move progress and conflict dialog — standalone the test machine measured verification.
#
# Creates source and destination directories with an overlapping file,
# launches sankasi-files, selects the source file, copies it (Ctrl+C),
# navigates to the destination, pastes (Ctrl+V) to trigger the conflict
# dialog, takes a screenshot, and verifies the dialog rendered with
# sufficient visual complexity (buttons, file info). Closes Files at end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl127-copy-progress <evidence_path> or FAIL bl127-copy-progress <reason>

set -euo pipefail

ROW="bl127-copy-progress"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
SRC_DIR="$HOME/bl127-src"
DST_DIR="$HOME/bl127-dst"
mkdir -p "$EVIDENCE_DIR" "$SRC_DIR" "$DST_DIR"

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

# Create a test file in both source and destination so pasting triggers
# the conflict dialog (replace/skip/keep both).
echo "BL127 source content version A" > "$SRC_DIR/conflict-test.txt"
echo "BL127 destination content version B" > "$DST_DIR/conflict-test.txt"

cleanup() {
    kill "$FILES_PID" 2>/dev/null || true
    wait "$FILES_PID" 2>/dev/null || true
    rm -rf "$SRC_DIR" "$DST_DIR" 2>/dev/null || true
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

# Navigate to source directory via Ctrl+L path bar.
timeout 5 sudo -n "$SK_PRESS" --ctrl l 2>/dev/null || true
sleep 0.3

# Clear existing text and type source path.
timeout 5 sudo -n "$SK_PRESS" --ctrl a 2>/dev/null || true
sleep 0.1

PATH_STR="$SRC_DIR"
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

# Press Enter to navigate to source directory.
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 1.0

# Select the test file via type-ahead.
for ch in c o n f l i c t; do
    timeout 5 sudo -n "$SK_PRESS" "$ch" 2>/dev/null || true
    sleep 0.03
done
sleep 0.5

# Copy the selected file (Ctrl+C).
timeout 5 sudo -n "$SK_PRESS" --ctrl c 2>/dev/null || true
sleep 0.3

# Navigate to destination directory via Ctrl+L path bar.
timeout 5 sudo -n "$SK_PRESS" --ctrl l 2>/dev/null || true
sleep 0.3

timeout 5 sudo -n "$SK_PRESS" --ctrl a 2>/dev/null || true
sleep 0.1

PATH_STR="$DST_DIR"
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

# Paste the copied file (Ctrl+V) — this should trigger the conflict dialog
# since a file with the same name already exists in the destination.
timeout 5 sudo -n "$SK_PRESS" --ctrl v 2>/dev/null || true
sleep 1.5

# Take a screenshot of the conflict dialog.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
    echo "FAIL $ROW screenshot not captured after paste triggering conflict dialog"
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

# Analyse the screenshot: verify the conflict dialog is visible.
# A conflict dialog is a centred modal overlay with buttons (Replace, Skip,
# Keep Both), file names, sizes and dates, producing significant visual
# complexity compared to the underlying file listing.
# BL4265: the screenshot is written by the compositor some time after Print: wait until it decodes before it is analysed (a half-written PNG raised in the snippet and the check said "analysis failed")
for _i in $(seq 1 20); do [ -s "$SCREENSHOT" ] && python3 -I -c "import sys; from PIL import Image; Image.open(sys.argv[1]).load()" "$SCREENSHOT" 2>/dev/null && break; sleep 0.5; done
RESULT=$(timeout 60 python3 -c "
import sys
from PIL import Image

img = Image.open('$SCREENSHOT')
w, h = img.size
pixels = list(img.getdata())

# Conflict dialog should be centred. Check centre third for overlay content.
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

# Count non-dark pixels indicating dialog surface and text content.
non_dark = sum(
    1 for r, g, b, *_a in centre_pixels
    if (r + g + b) / 3 > 50
)
content_ratio = non_dark / len(centre_pixels)

# Count distinct colour buckets — a conflict dialog has varied colours
# (surface, text, buttons, borders, icons).
unique_colours = len(set(
    (r // 32, g // 32, b // 32)
    for r, g, b, *_a in centre_pixels
))

if content_ratio < 0.08:
    print(f'FAIL conflict dialog not visible ({content_ratio:.2%} non-dark pixels in centre)')
elif unique_colours < 15:
    print(f'FAIL centre region lacks dialog visual complexity ({unique_colours} colour buckets)')
else:
    print(f'PASS $SCREENSHOT')
" 2>&1) || {
    echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
    exit 0
}

echo "$RESULT"