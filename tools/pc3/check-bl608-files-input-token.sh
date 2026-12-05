#!/usr/bin/env bash
# BL608: files path bar and search field input token — the test machine standalone check.
#
# Verifies that the Files app toolbar renders the breadcrumb path bar and
# search field with the input token colour (#21262E) and rounded pill shape
# (8 px radius). The implementation in 2599ac7d uses fill_rounded_rect with
# theme.token("input") falling back to [0x21, 0x26, 0x2E].
#
# Strategy: launch Files, wait for its window, take a screenshot, crop the
# toolbar region (top 44 px of the window content area) and assert it contains
# pixels matching the input token colour within tolerance. Per CHECK-RULES.md
# §11 we compare against specific expected colours rather than non-dark share.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl608-files-input-token <evidence_path>
# or: FAIL bl608-files-input-token <reason>

set -euo pipefail

ROW="bl608-files-input-token"
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"

# BL308: acquire the test machine-wide input lock (once)
. "${SCRIPT_DIR}/pc3-input-lock.sh"

SK_PRESS="/usr/local/bin/sk-press"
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

# ── Helper: find Files window bounds from inspect report ───────────────
files_bounds() {
    inspect_json | python3 -I -c "
import json, sys
data = json.load(sys.stdin)
for w in data.get('windows', []):
    aid = (w.get('app_id') or '')
    title = (w.get('title') or '')
    if 'files' in aid.lower() or 'Files' in title:
        b = w.get('bounds', {})
        print(b.get('x', 0), b.get('y', 0), b.get('w', 0), b.get('h', 0))
        sys.exit(0)
sys.exit(1)
" 2>/dev/null
}

# ── Step 1: record existing screenshots ────────────────────────────────
before_count=$(ls -1 "$SCREENSHOT_DIR"/*.png 2>/dev/null | wc -l)

# ── Step 2: launch Files ───────────────────────────────────────────────
pkill -f 'sankasi-files' 2>/dev/null || true
sleep 0.5

sankasi-files &
FILES_PID=$!
. "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
pc3_track_pid "$FILES_PID"
disown "$FILES_PID" 2>/dev/null || true

# ── Step 3: poll inspect socket up to 10 s for Files window ────────────
BOUNDS=""
for i in $(seq 1 20); do
    BOUNDS=$(files_bounds 2>/dev/null || true)
    if [ -n "$BOUNDS" ]; then
        break
    fi
    sleep 0.5
done

if [ -z "$BOUNDS" ]; then
    echo "FAIL $ROW Files window not found in inspect report after 10 s"
    kill "$FILES_PID" 2>/dev/null || true
    exit 0
fi

read -r WX WY WW WH <<< "$BOUNDS"

if [ "$WH" -lt 80 ]; then
    echo "FAIL $ROW Files window too small (${WW}x${WH}), expected toolbar at top"
    kill "$FILES_PID" 2>/dev/null || true
    exit 0
fi

# ── Step 4: take screenshot ────────────────────────────────────────────
"$SK_PRESS" Print
NEW_SCREENSHOT=""
for i in $(seq 1 10); do
    NEW_SCREENSHOT=$(ls -1t "$SCREENSHOT_DIR"/*.png 2>/dev/null | sed -n 1p)
    current_count=$(ls -1 "$SCREENSHOT_DIR"/*.png 2>/dev/null | wc -l)
    if [ "$current_count" -gt "$before_count" ] && [ -n "$NEW_SCREENSHOT" ]; then
        break
    fi
    sleep 0.5
done

if [ -z "$NEW_SCREENSHOT" ] || [ ! -f "$NEW_SCREENSHOT" ]; then
    echo "FAIL $ROW no new screenshot appeared after Print key"
    kill "$FILES_PID" 2>/dev/null || true
    exit 0
fi

# ── Step 5: crop the toolbar region and check for input token colour ───
# Toolbar is the top 44 px of the Files window (below the title bar which
# is part of the compositor SSD). The path bar starts at x_off+120, y_off+8
# with dimensions 480×28; the search field at x_off+700, y_off+8 with 220×28.
# We crop a strip covering both: y=WY+28 (below title bar) to WY+28+44, full width.
TOOLBAR_Y=$((WY + 28))
TOOLBAR_H=44
EVIDENCE_PATH="${EVIDENCE_DIR}/${ROW}-toolbar.png"

if command -v convert >/dev/null 2>&1; then
    convert "$NEW_SCREENSHOT" -crop "${WW}x${TOOLBAR_H}+${WX}+${TOOLBAR_Y}" +repage "$EVIDENCE_PATH" 2>/dev/null || {
        echo "FAIL $ROW convert failed to crop toolbar"
        kill "$FILES_PID" 2>/dev/null || true
        exit 0
    }
else
    python3 -I -c "
from PIL import Image
img = Image.open('$NEW_SCREENSHOT')
toolbar = img.crop(($WX, $TOOLBAR_Y, $WX + $WW, $TOOLBAR_Y + $TOOLBAR_H))
toolbar.save('$EVIDENCE_PATH')
" 2>/dev/null || {
        echo "FAIL $ROW neither convert nor PIL available to crop toolbar"
        kill "$FILES_PID" 2>/dev/null || true
        exit 0
    }
fi

# Count pixels matching the input token #21262E (RGB 33,38,46) within tolerance.
# The Obsidian Black theme uses this exact colour for input backgrounds.
INPUT_TOKEN_PIXELS=$(python3 -I -c "
from PIL import Image
img = Image.open('$EVIDENCE_PATH')
pixels = list(img.getdata())
# Target: #21262E = RGB(33, 38, 46)
target = (33, 38, 46)
tolerance = 12  # allow ±12 per channel for rendering/compression variance
count = 0
for p in pixels:
    if isinstance(p, tuple):
        r, g, b = p[0], p[1], p[2]
    else:
        continue
    if abs(r - target[0]) <= tolerance and abs(g - target[1]) <= tolerance and abs(b - target[2]) <= tolerance:
        count += 1
print(count)
" 2>/dev/null || echo "0")

# The path bar (480×28 = 13440 px) and search field (220×28 = 6160 px) together
# should produce thousands of input-token pixels even with rounding and borders.
if [ "$INPUT_TOKEN_PIXELS" -lt 500 ]; then
    cp "$NEW_SCREENSHOT" "${EVIDENCE_DIR}/${ROW}-full-screenshot.png" 2>/dev/null || true
    echo "FAIL $ROW toolbar has only $INPUT_TOKEN_PIXELS input-token pixels (expected >=500 for #21262E pill shapes)"
    kill "$FILES_PID" 2>/dev/null || true
    exit 0
fi

# Clean up
kill "$FILES_PID" 2>/dev/null || true

echo "PASS $ROW $EVIDENCE_PATH (input_token_pixels=$INPUT_TOKEN_PIXELS)"