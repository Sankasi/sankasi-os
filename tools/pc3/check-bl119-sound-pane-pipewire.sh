#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL119: Settings > Sound pane (PipeWire) — standalone the test machine measured verification.
#
# Launches sankasi-settings, navigates to the Sound pane via Ctrl+F search,
# takes a screenshot, and verifies the pane rendered with sufficient visual
# complexity (device list entries, volume controls from PipeWire/wpctl).
# Closes Settings at end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl119-sound-pane-pipewire <evidence_path> or FAIL bl119-sound-pane-pipewire <reason>

set -euo pipefail

ROW="bl119-sound-pane-pipewire"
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

# Resolve Settings binary without cargo/rustc dependency.
SETTINGS_BIN=""
for candidate in \
    "${SANKASI_SETTINGS_BIN:-}" \
    "/usr/bin/sankasi-settings" \
    "/usr/local/bin/sankasi-settings"; do
    if [ -n "$candidate" ] && [ -x "$candidate" ]; then
        SETTINGS_BIN="$candidate"
        break
    fi
done

if [ -z "$SETTINGS_BIN" ]; then
    echo "FAIL $ROW sankasi-settings binary not found"
    exit 0
fi

cleanup() {
    kill "$SETTINGS_PID" 2>/dev/null || true
    wait "$SETTINGS_PID" 2>/dev/null || true
}

# Launch Settings.
"$SETTINGS_BIN" &
SETTINGS_PID=$!
trap cleanup EXIT

sleep 2.0

if ! kill -0 "$SETTINGS_PID" 2>/dev/null; then
    echo "FAIL $ROW Settings did not start"
    exit 0
fi

# Navigate to Sound pane via Ctrl+F search (more reliable than counting sidebar items).
timeout 5 sudo -n "$SK_PRESS" --ctrl f 2>/dev/null || true
sleep 0.3

# Type "sound" to search for the Sound pane.
for ch in s o u n d; do
    timeout 5 sudo -n "$SK_PRESS" "$ch" 2>/dev/null || true
    sleep 0.05
done
sleep 0.5

# Press Enter to jump to the first search result.
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 1.5

# Take a screenshot of the Sound pane.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
    echo "FAIL $ROW screenshot not captured after Sound pane open"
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

# Analyse the screenshot: verify the Sound pane is visible.
# The Sound pane contains output/input device lists from PipeWire,
# volume sliders, mute toggles and an input level meter, producing
# significant visual complexity.
# BL4265: the screenshot is written by the compositor some time after Print: wait until it decodes before it is analysed (a half-written PNG raised in the snippet and the check said "analysis failed")
for _i in $(seq 1 20); do [ -s "$SCREENSHOT" ] && python3 -I -c "import sys; from PIL import Image; Image.open(sys.argv[1]).load()" "$SCREENSHOT" 2>/dev/null && break; sleep 0.5; done
RESULT=$(timeout 60 python3 -c "
import sys
from PIL import Image

img = Image.open('$SCREENSHOT')
w, h = img.size
pixels = list(img.getdata())

# Check centre-right region for pane content (sidebar is on the left).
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

# Count non-dark pixels indicating pane surface and content.
non_dark = sum(
    1 for r, g, b, *_a in centre_pixels
    if (r + g + b) / 3 > 40
)
content_ratio = non_dark / len(centre_pixels)

# Count distinct colour buckets — device entries, sliders, meters produce variety.
unique_colours = len(set(
    (r // 32, g // 32, b // 32)
    for r, g, b, *_a in centre_pixels
))

if content_ratio < 0.08:
    print(f'FAIL Sound pane not visible ({content_ratio:.2%} non-dark pixels in content area)')
elif unique_colours < 30:
    print(f'FAIL content area lacks Sound pane visual complexity ({unique_colours} colour buckets)')
else:
    print(f'PASS $SCREENSHOT')
" 2>&1) || {
    echo "FAIL $ROW screenshot analysis timed out or failed: $(printf "%s" "${RESULT:-no output}" | tail -2 | tr "\n" " " | cut -c1-240)"
    exit 0
}

echo "$RESULT"