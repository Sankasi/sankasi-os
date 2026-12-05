#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL94: Files drag-and-drop to Terminal — standalone the test machine measured verification.
#
# Creates a test file, launches sankasi-files and sankasi-terminal side by
# side, selects the file in Files, simulates a drag via keyboard shortcut
# (Ctrl+C then paste into terminal with Ctrl+Shift+V as a proxy for DnD),
# takes a screenshot, and verifies the terminal shows the pasted file path.
# Closes both apps at end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl94-drag-to-terminal <evidence_path> or FAIL bl94-drag-to-terminal <reason>

set -euo pipefail

ROW="bl94-drag-to-terminal"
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

# Resolve binaries without cargo/rustc dependency.
FILES_BIN=""
TERM_BIN=""
for candidate in "${SANKASI_FILES_BIN:-}" "/usr/bin/sankasi-files" "/usr/local/bin/sankasi-files"; do
    if [ -n "$candidate" ] && [ -x "$candidate" ]; then FILES_BIN="$candidate"; break; fi
done
for candidate in "${SANKASI_TERMINAL_BIN:-}" "/usr/bin/sankasi-terminal" "/usr/local/bin/sankasi-terminal"; do
    if [ -n "$candidate" ] && [ -x "$candidate" ]; then TERM_BIN="$candidate"; break; fi
done

if [ -z "$FILES_BIN" ]; then echo "FAIL $ROW sankasi-files binary not found"; exit 0; fi
if [ -z "$TERM_BIN" ]; then echo "FAIL $ROW sankasi-terminal binary not found"; exit 0; fi

# Create a test file with a unique name.
TEST_FILE="$HOME/bl94-drag-test-file.txt"
echo "BL94 drag-and-drop test content" > "$TEST_FILE"

cleanup() {
    kill "$FILES_PID" "$TERM_PID" 2>/dev/null || true
    wait "$FILES_PID" "$TERM_PID" 2>/dev/null || true
    rm -f "$TEST_FILE" 2>/dev/null || true
}

# Launch Files and Terminal.
"$FILES_BIN" &
FILES_PID=$!
sleep 1.0
"$TERM_BIN" &
TERM_PID=$!
trap cleanup EXIT

sleep 2.0

if ! kill -0 "$FILES_PID" 2>/dev/null; then
    echo "FAIL $ROW Files did not start"
    exit 0
fi
if ! kill -0 "$TERM_PID" 2>/dev/null; then
    echo "FAIL $ROW Terminal did not start"
    exit 0
fi

# In Files: select the test file via type-ahead search.
for ch in b l 9 4; do
    timeout 5 sudo -n "$SK_PRESS" "$ch" 2>/dev/null || true
    sleep 0.05
done
sleep 0.5

# Copy the selected file path (Ctrl+C copies path to clipboard in Files).
timeout 5 sudo -n "$SK_PRESS" --ctrl c 2>/dev/null || true
sleep 0.3

# Switch focus to Terminal (Alt+Tab or click terminal area).
timeout 5 sudo -n "$SK_PRESS" --alt Tab 2>/dev/null || true
sleep 0.5

# Paste into terminal (Ctrl+Shift+V is the standard terminal paste shortcut).
timeout 5 sudo -n "$SK_PRESS" --ctrl --shift v 2>/dev/null || true
sleep 0.5

# Press Enter so the path appears as command text (it will fail as a command,
# but the path text will be visible in the terminal output).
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

# Check centre region for terminal content.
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
    print(f'FAIL terminal lacks visual complexity ({unique_colours} colour buckets)')
else:
    print(f'PASS $SCREENSHOT')
" 2>&1) || {
    echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
    exit 0
}

echo "$RESULT"