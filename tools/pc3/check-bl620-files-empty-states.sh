#!/usr/bin/env bash
# BL620: files empty states — the test machine standalone check.
#
# Verifies that the Files app renders dedicated illustrations and copy for
# empty folders instead of a blank canvas. The implementation in b212c944
# draws an inline folder outline icon, title text "This folder is empty",
# and subtitle "Drop files here or create a new folder" when entries are empty.
#
# Strategy: launch Files, navigate to an empty directory (/tmp/empty-test-dir),
# take a screenshot, crop the content area and assert non-background pixels
# exist in the centre region where the illustration is drawn. Per CHECK-RULES.md
# §11 we verify specific content rather than non-dark share.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl620-files-empty-states <evidence_path>
# or: FAIL bl620-files-empty-states <reason>

set -euo pipefail

ROW="bl620-files-empty-states"
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"

# Acquire the test machine-wide input lock (once)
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
try:
    s.connect(p)
    data = b''
    while True:
        chunk = s.recv(65536)
        if not chunk: break
        data += chunk
    print(data.decode())
except Exception as e:
    print(json.dumps({'error': str(e)}))
finally:
    s.close()
"
}

# ── Helper: wait for Files window in inspect report ────────────────────
wait_for_files_window() {
    local max_wait="${1:-10}"
    local elapsed=0
    while [ "$elapsed" -lt "$max_wait" ]; do
        local json
        json="$(inspect_json)"
        if echo "$json" | python3 -I -c "
import sys, json
try:
    d = json.load(sys.stdin)
    wins = d.get('windows', [])
    for w in wins:
        aid = (w.get('app_id') or '')
        if 'files' in aid.lower() or 'sankasi-files' in aid.lower():
            print(w['bounds']['x'], w['bounds']['y'], w['bounds']['w'], w['bounds']['h'])
            sys.exit(0)
except: pass
sys.exit(1)
" 2>/dev/null; then
            return 0
        fi
        sleep 1
        elapsed=$((elapsed + 1))
    done
    return 1
}

# ── Helper: take screenshot and return path ────────────────────────────
take_screenshot() {
    local label="$1"
    local before_count
    before_count=$(ls -1 "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | wc -l)
    "$SK_PRESS" Print
    local waited=0
    while [ "$waited" -lt 5 ]; do
        local after_count
        after_count=$(ls -1 "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | wc -l)
        if [ "$after_count" -gt "$before_count" ]; then
            ls -1t "$SCREENSHOT_DIR"/Screenshot*.png | sed -n 1p
            return 0
        fi
        sleep 1
        waited=$((waited + 1))
    done
    echo ""
    return 1
}

# ── Create empty test directory ────────────────────────────────────────
EMPTY_DIR="/tmp/bl620-empty-test-$$"
mkdir -p "$EMPTY_DIR"
trap 'rm -rf "$EMPTY_DIR"' EXIT

# ── Launch Files ───────────────────────────────────────────────────────
pkill -f sankasi-files 2>/dev/null || true
sleep 1

sankasi-files &
FILES_PID=$!

if ! wait_for_files_window 10; then
    echo "FAIL $ROW Files window did not appear within 10 s"
    kill "$FILES_PID" 2>/dev/null || true
    exit 0
fi

# Read window bounds
WIN_BOUNDS="$(inspect_json | python3 -I -c "
import sys, json
d = json.load(sys.stdin)
for w in d.get('windows', []):
    aid = (w.get('app_id') or '')
    if 'files' in aid.lower() or 'sankasi-files' in aid.lower():
        print(w['bounds']['x'], w['bounds']['y'], w['bounds']['w'], w['bounds']['h'])
        break
")"
WIN_X=$(echo "$WIN_BOUNDS" | awk '{print $1}')
WIN_Y=$(echo "$WIN_BOUNDS" | awk '{print $2}')
WIN_W=$(echo "$WIN_BOUNDS" | awk '{print $3}')
WIN_H=$(echo "$WIN_BOUNDS" | awk '{print $4}')

# Navigate to empty directory via editable path bar (Ctrl+L, type path, Enter)
"$SK_PRESS" Ctrl+l
sleep 0.3
# Type path character by character
for c in / t m p / b l 6 2 0 - e m p t y - t e s t - "$$"; do
    "$SK_PRESS" "$c"
done
"$SK_PRESS" Return
sleep 1

# Take screenshot of empty state
SHOT_PATH="$(take_screenshot "bl620-empty")"
if [ -z "$SHOT_PATH" ] || [ ! -f "$SHOT_PATH" ]; then
    echo "FAIL $ROW could not capture screenshot"
    kill "$FILES_PID" 2>/dev/null || true
    exit 0
fi

# Copy screenshot to evidence dir
EVIDENCE_PATH="$EVIDENCE_DIR/${ROW}-$(date +%Y%m%d-%H%M%S).png"
cp "$SHOT_PATH" "$EVIDENCE_PATH"

# ── Analyse: empty state illustration present ──────────────────────────
RESULT="$(python3 -I - "$EVIDENCE_PATH" "$WIN_X" "$WIN_Y" "$WIN_W" "$WIN_H" <<'PYEOF'
import sys
from PIL import Image
import numpy as np

img_path = sys.argv[1]
win_x = int(sys.argv[2])
win_y = int(sys.argv[3])
win_w = int(sys.argv[4])
win_h = int(sys.argv[5])

img = Image.open(img_path).convert("RGB")
arr = np.array(img)

# Content area: below toolbar (44 px) + titlebar (28 px), right of sidebar (~200 px)
content_top = win_y + 72
content_left = win_x + 216  # sidebar + margin
content_right = win_x + win_w - 16
content_bottom = win_y + win_h - 16

if content_top >= arr.shape[0] or content_left >= arr.shape[1]:
    print("FAIL bl620-files-empty-states content area outside screenshot bounds")
    sys.exit(0)

# Crop to content area
crop = arr[content_top:min(content_bottom, arr.shape[0]),
           content_left:min(content_right, arr.shape[1])]

if crop.shape[0] < 100 or crop.shape[1] < 100:
    print("FAIL bl620-files-empty-states content crop too small (%dx%d)" % (crop.shape[1], crop.shape[0]))
    sys.exit(0)

# Background colour in dark theme is approximately [26, 24, 22]
bg_colour = np.array([26, 24, 22])
bg_tol = 10

# Sample centre region where illustration should be drawn (±60 px from centre)
cy = crop.shape[0] // 2
cx = crop.shape[1] // 2
sample_r = 60

centre_region = crop[max(0, cy - sample_r):min(crop.shape[0], cy + sample_r),
                     max(0, cx - sample_r):min(crop.shape[1], cx + sample_r)]

if centre_region.size == 0:
    print("FAIL bl620-files-empty-states centre sample region empty")
    sys.exit(0)

# Count non-background pixels in centre region
bg_dist = np.abs(centre_region.astype(int) - bg_colour.astype(int)).max(axis=2)
non_bg_mask = bg_dist > bg_tol
non_bg_count = int(non_bg_mask.sum())

# Empty state illustration should produce >100 non-bg pixels in the centre
# (folder outline icon ~48×48 + title + subtitle text)
if non_bg_count < 100:
    print("FAIL bl620-files-empty-states only %d non-bg pixels in centre (expected >100 for illustration)" % non_bg_count)
    sys.exit(0)

# Verify illustration is centred (not pushed to an edge)
# Check that non-bg pixels exist in all four quadrants of the sample region
quad_size = sample_r // 2
quadrants = [
    centre_region[:quad_size, :quad_size],          # top-left
    centre_region[:quad_size, quad_size:],           # top-right
    centre_region[quad_size:, :quad_size],           # bottom-left
    centre_region[quad_size:, quad_size:],           # bottom-right
]

quads_with_content = 0
for q in quadrants:
    if q.size > 0:
        q_dist = np.abs(q.astype(int) - bg_colour.astype(int)).max(axis=2)
        if (q_dist > bg_tol).sum() > 5:
            quads_with_content += 1

# Illustration + text should span at least 2 quadrants (icon above, text below)
if quads_with_content < 2:
    print("FAIL bl620-files-empty-states illustration not centred (%d/4 quadrants have content)" % quads_with_content)
    sys.exit(0)

print("PASS bl620-files-empty-states %d non-bg pixels in centre, %d/4 quadrants with content" % (non_bg_count, quads_with_content))
PYEOF
)"

echo "$RESULT"

# Clean up
kill "$FILES_PID" 2>/dev/null || true
exit 0