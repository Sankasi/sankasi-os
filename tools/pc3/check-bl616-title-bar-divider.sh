#!/usr/bin/env bash
# BL616: Title-bar divider — the test machine standalone check.
#
# Verifies that the title bar uses a 1px divider line (using the title_bar
# token) instead of the legacy 6px lower decoration band. Spec §Window
# Chrome: "Bottom edge: 1 px divider when window is active; absent when
# inactive."
#
# Strategy: open a window, take a screenshot, crop the bottom edge of the
# title bar region and measure the height of the divider pixel row. Per
# CHECK-RULES.md §11 we compare against specific expected geometry rather
# than non-dark pixel share.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl616-title-bar-divider <evidence_path>
# or: FAIL bl616-title-bar-divider <reason>

set -euo pipefail

ROW="bl616-title-bar-divider"
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"

# BL308: acquire the test machine-wide input lock (once)
. "${SCRIPT_DIR}/pc3-input-lock.sh"

SK_PRESS="/usr/local/bin/sk-press"
SK_CLICK="${SCRIPT_DIR}/pc3-click.py"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SCREENSHOT_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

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

if [ ! -S "$INSPECT_SOCK" ]; then
    echo "FAIL $ROW inspect socket $INSPECT_SOCK not found"
    exit 0
fi

# Source work-area for geometry
. "${SCRIPT_DIR}/work-area.sh"

# ── Helper: read inspect socket ────────────────────────────────────────
inspect_json() {
    python3 -I -c "
import socket, json, os
p = os.environ.get('INSPECT_SOCK', '')
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(5)
s.connect(p)
d = b''
while True:
    c = s.recv(65536)
    if not c: break
    d += c
print(d.decode())
" 2>/dev/null
}

# ── Helper: find focused window bounds ─────────────────────────────────
focused_window_bounds() {
    inspect_json | python3 -I -c "
import json, sys
data = json.load(sys.stdin)
for w in data.get('windows', []):
    if w.get('focused', False):
        b = w.get('bounds', {})
        print(f\"{b.get('x',0)} {b.get('y',0)} {b.get('w',0)} {b.get('h',0)}\")
        sys.exit(0)
sys.exit(1)
" 2>/dev/null
}

# ── Helper: wait for new screenshot ────────────────────────────────────
wait_for_screenshot() {
    local before_count="$1"
    local max_wait=5
    local elapsed=0
    while [ "$elapsed" -lt "$max_wait" ]; do
        local current_count
        current_count=$(find "$SCREENSHOT_DIR" -name 'Screenshot *.png' -newer /tmp/bl616_marker 2>/dev/null | wc -l)
        if [ "$current_count" -gt "$before_count" ]; then
            find "$SCREENSHOT_DIR" -name 'Screenshot *.png' -newer /tmp/bl616_marker 2>/dev/null | sort | tail -1
            return 0
        fi
        sleep 1
        elapsed=$((elapsed + 1))
    done
    return 1
}

# ── Main test ──────────────────────────────────────────────────────────

# Create timestamp marker for screenshot detection
touch /tmp/bl616_marker

# Launch a terminal window to get a focused window with title bar
"$SK_PRESS" Super+t
sleep 2

# Wait for the window to appear in inspect report
max_poll=10
poll=0
while [ "$poll" -lt "$max_poll" ]; do
    if focused_window_bounds >/dev/null 2>&1; then
        break
    fi
    sleep 1
    poll=$((poll + 1))
done

BOUNDS=$(focused_window_bounds 2>/dev/null) || {
    echo "FAIL $ROW no focused window found after launching terminal"
    exit 0
}

WIN_X=$(echo "$BOUNDS" | awk '{print $1}')
WIN_Y=$(echo "$BOUNDS" | awk '{print $2}')
WIN_W=$(echo "$BOUNDS" | awk '{print $3}')
WIN_H=$(echo "$BOUNDS" | awk '{print $4}')

if [ -z "$WIN_W" ] || [ "$WIN_W" -eq 0 ]; then
    echo "FAIL $ROW focused window has zero width"
    exit 0
fi

# Count screenshots before taking one
before_count=$(find "$SCREENSHOT_DIR" -name 'Screenshot *.png' 2>/dev/null | wc -l)

# Take screenshot via Print key
"$SK_PRESS" Print

# Wait for new screenshot
SCREENSHOT=$(wait_for_screenshot "$before_count") || {
    echo "FAIL $ROW screenshot not captured within 5 seconds"
    exit 0
}

# Analyze the title bar bottom edge to verify 1px divider.
# The title bar is 28px tall (spec §Window Chrome). The divider is at the
# bottom edge of the title bar. We sample a horizontal strip at y=27
# (last pixel row of title bar) and y=28 (first pixel row below title bar)
# across the window width and check that exactly one row differs from the
# content area below, confirming a 1px divider rather than a 6px band.
EVIDENCE_FILE="${EVIDENCE_DIR}/${ROW}-divider-analysis.txt"

python3 -I - "$SCREENSHOT" "$WIN_X" "$WIN_Y" "$WIN_W" "$WIN_H" "$EVIDENCE_FILE" <<'PYEOF'
import sys
from PIL import Image

screenshot_path = sys.argv[1]
win_x = int(sys.argv[2])
win_y = int(sys.argv[3])
win_w = int(sys.argv[4])
win_h = int(sys.argv[5])
evidence_path = sys.argv[6]

img = Image.open(screenshot_path)
pixels = img.load()
img_w, img_h = img.size

TITLE_BAR_HEIGHT = 28
SAMPLE_WIDTH = min(win_w, 200)  # sample centre portion to avoid edges
sample_x_start = win_x + (win_w - SAMPLE_WIDTH) // 2

results = []
divider_rows = 0

# Check each row from y=24 to y=34 relative to window top to find the divider.
# A 1px divider means exactly one row at the title bar bottom differs
# significantly from both the title bar above and the content below.
# A 6px band would show 6 consecutive rows differing.
for rel_y in range(24, min(35, win_h)):
    abs_y = win_y + rel_y
    if abs_y < 0 or abs_y >= img_h:
        continue

    # Sample pixel colours across the strip
    row_colours = []
    for x_off in range(0, SAMPLE_WIDTH, 4):  # sample every 4th pixel
        px = sample_x_start + x_off
        if 0 <= px < img_w:
            row_colours.append(pixels[px, abs_y][:3])

    if not row_colours:
        continue

    # Average colour for this row
    avg_r = sum(c[0] for c in row_colours) // len(row_colours)
    avg_g = sum(c[1] for c in row_colours) // len(row_colours)
    avg_b = sum(c[2] for c in row_colours) // len(row_colours)

    results.append((rel_y, avg_r, avg_g, avg_b))

# Find the divider: look for a row whose colour differs from both neighbours.
# The divider should be at approximately y=27 (bottom of 28px title bar).
divider_found = False
divider_height = 0

with open(evidence_path, 'w') as f:
    f.write(f"BL616 Title Bar Divider Analysis\n")
    f.write(f"Window: x={win_x} y={win_y} w={win_w} h={win_h}\n")
    f.write(f"Screenshot: {screenshot_path}\n")
    f.write(f"Sampled {SAMPLE_WIDTH}px wide strip at x={sample_x_start}\n\n")
    f.write("Row (rel_y) | Avg RGB\n")
    f.write("-" * 40 + "\n")

    for i, (rel_y, r, g, b) in enumerate(results):
        f.write(f"  {rel_y:3d}       | ({r:3d}, {g:3d}, {b:3d})\n")

        # Check if this row differs from both previous and next row
        if i > 0 and i < len(results) - 1:
            prev_r, prev_g, prev_b = results[i-1][1], results[i-1][2], results[i-1][3]
            next_r, next_g, next_b = results[i+1][1], results[i+1][2], results[i+1][3]

            diff_prev = abs(r - prev_r) + abs(g - prev_g) + abs(b - prev_b)
            diff_next = abs(r - next_r) + abs(g - next_g) + abs(b - next_b)

            # A divider row differs from both neighbours by >30 in total RGB
            if diff_prev > 30 and diff_next > 30:
                divider_height += 1
                f.write(f"           ^ divider candidate (diff_prev={diff_prev}, diff_next={diff_next})\n")

    f.write(f"\nDivider rows detected: {divider_height}\n")

    if divider_height == 1:
        f.write("PASS: exactly 1px divider found (not 6px band)\n")
        print(f"PASS bl616-title-bar-divider {evidence_path}")
    elif divider_height == 0:
        f.write("FAIL: no divider row detected\n")
        print(f"FAIL bl616-title-bar-divider no divider row detected in title bar bottom edge")
    else:
        f.write(f"FAIL: {divider_height} divider rows detected (expected 1, not 6)\n")
        print(f"FAIL bl616-title-bar-divider {divider_height} divider rows detected (expected 1px, got {divider_height}px band)")
PYEOF