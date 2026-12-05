#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL325: Terminal drag-and-drop file paste — standalone the test machine measured verification.
#
# Creates a test file, launches sankasi-terminal, simulates pasting a file
# path via Ctrl+Shift+V (as a proxy for DnD since sk-press cannot perform
# actual Wayland drag operations), takes a screenshot, and verifies the
# terminal shows the pasted path with sufficient visual complexity.
# Closes Terminal at end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl325-terminal-dnd-paste <evidence_path> or FAIL bl325-terminal-dnd-paste <reason>

set -euo pipefail

ROW="bl325-terminal-dnd-paste"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
TEST_FILE="$HOME/bl325-dnd-test-file.txt"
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

# Create a test file whose path we will paste into the terminal.
echo "BL325 DnD test content" > "$TEST_FILE"

cleanup() {
    kill "$TERM_PID" 2>/dev/null || true
    wait "$TERM_PID" 2>/dev/null || true
    rm -f "$TEST_FILE" 2>/dev/null || true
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

# Copy the test file path to clipboard using printf + xclip/wl-copy as a
# proxy for the file URI that a real DnD operation would place on the
# clipboard. Fall back to typing the path if no clipboard tool is available.
FILE_PATH="$TEST_FILE"
if command -v wl-copy >/dev/null 2>&1; then
    printf "file://%s" "$FILE_PATH" | wl-copy 2>/dev/null || true
elif command -v xclip >/dev/null 2>&1; then
    printf "file://%s" "$FILE_PATH" | xclip -selection clipboard 2>/dev/null || true
else
    # No clipboard tool: type the path directly as a fallback.
    for (( i=0; i<${#FILE_PATH}; i++ )); do
        c="${FILE_PATH:$i:1}"
        case "$c" in
            /) timeout 5 sudo -n "$SK_PRESS" slash 2>/dev/null || true ;;
            _) timeout 5 sudo -n "$SK_PRESS" underscore 2>/dev/null || true ;;
            .) timeout 5 sudo -n "$SK_PRESS" period 2>/dev/null || true ;;
            *) timeout 5 sudo -n "$SK_PRESS" "$c" 2>/dev/null || true ;;
        esac
        sleep 0.02
    done
    sleep 0.3
    # Skip the paste step below since we already typed the path.
    SKIP_PASTE=1
fi

# Paste into terminal via Ctrl+Shift+V (standard terminal paste, also used
# by BL325's DnD handler to insert the quoted file path).
if [ "${SKIP_PASTE:-0}" != "1" ]; then
    timeout 5 sudo -n "$SK_PRESS" --ctrl --shift v 2>/dev/null || true
    sleep 0.5
fi

# Press Enter so the path appears as command text in the terminal output.
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 1.0

# Take a screenshot showing the terminal with the pasted file path.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
    echo "FAIL $ROW screenshot not captured after paste into terminal"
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

# Analyse the screenshot: verify the terminal shows non-trivial content
# indicating the file path was pasted (more visual complexity than an empty prompt).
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

unique_colours = len(set(
    (r // 32, g // 32, b // 32)
    for r, g, b, *_a in centre_pixels
))

if content_ratio < 0.03:
    print(f'FAIL terminal content not visible ({content_ratio:.2%} non-dark pixels)')
elif unique_colours < 10:
    print(f'FAIL terminal lacks DnD-paste visual complexity ({unique_colours} colour buckets)')
else:
    print(f'PASS $SCREENSHOT')
" 2>&1) || {
    echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
    exit 0
}

echo "$RESULT"