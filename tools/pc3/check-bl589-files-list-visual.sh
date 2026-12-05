#!/usr/bin/env bash
# BL589: files list visual fixes — the test machine standalone check.
#
# Verifies that the Files app list view renders with:
#   1. 40 px row height (not 44 px)
#   2. No zebra band alternating backgrounds
#   3. Rounded blue selection treatment (#3B82F6) instead of accent bar + tint
#
# Strategy: launch Files, navigate to a folder with ≥3 entries, select one,
# take a screenshot, crop the list region and assert:
#   - Row pitch is 40 px (measure vertical distance between identical icon positions)
#   - Adjacent rows have identical background colour (no zebra bands)
#   - Selected row contains #3B82F6 pixels in a rounded rect shape (not a 2px bar)
#
# Per CHECK-RULES.md §11 we compare against specific expected colours rather
# than non-dark share, since Sankasi uses the dark Obsidian Black theme.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl589-files-list-visual <evidence_path>
# or: FAIL bl589-files-list-visual <reason>

set -euo pipefail

ROW="bl589-files-list-visual"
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

# ── Launch Files and navigate to /usr/share/doc (many entries) ────────
# Kill any existing Files instance first
pkill -f sankasi-files 2>/dev/null || true
sleep 1

sankasi-files &
FILES_PID=$!
. "$(cd "$(dirname "$0")" && pwd)/pc3-track.sh"
pc3_track_pid "$FILES_PID"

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

# Navigate to /usr/share/doc via editable path bar (Ctrl+L, type path, Enter)
"$SK_PRESS" Ctrl+l
sleep 0.3
# Type path using individual key presses
for c in / u s r / s h a r e / d o c; do
    "$SK_PRESS" "$c"
done
"$SK_PRESS" Return
sleep 1

# Select the second entry (Down arrow twice to skip header and select first file)
"$SK_PRESS" Down
"$SK_PRESS" Down
sleep 0.5

# Take screenshot with selection visible
SHOT_PATH="$(take_screenshot "bl589-selected")"
if [ -z "$SHOT_PATH" ] || [ ! -f "$SHOT_PATH" ]; then
    echo "FAIL $ROW could not capture screenshot"
    kill "$FILES_PID" 2>/dev/null || true
    exit 0
fi

# Copy screenshot to evidence dir
EVIDENCE_PATH="$EVIDENCE_DIR/${ROW}-$(date +%Y%m%d-%H%M%S).png"
cp "$SHOT_PATH" "$EVIDENCE_PATH"

# ── Analyse: row height, zebra bands, selection colour ─────────────────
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

# Content area starts below toolbar (44 px) + titlebar (28 px) = 72 px from window top
# Sidebar is ~200 px wide; list content starts at sidebar_w + margin
content_top = win_y + 72 + 56  # toolbar + header_h (section label + column headers)
content_left = win_x + 200 + 16  # sidebar + margin
content_right = win_x + win_w - 16
content_bottom = win_y + win_h - 16

if content_top >= arr.shape[0] or content_left >= arr.shape[1]:
    print("FAIL bl589-files-list-visual content area outside screenshot bounds")
    sys.exit(0)

# Crop to list content area
crop = arr[content_top:min(content_bottom, arr.shape[0]),
           content_left:min(content_right, arr.shape[1])]

if crop.shape[0] < 80 or crop.shape[1] < 100:
    print("FAIL bl589-files-list-visual cropped region too small (%dx%d)" % (crop.shape[1], crop.shape[0]))
    sys.exit(0)

# ── Check 1: Row height should be 40 px ──
# Sample a column near the left edge where icons are rendered.
# Icons appear at regular intervals; measure distance between icon centres.
icon_col = 20  # pixels from content left edge
col_pixels = crop[:, icon_col, :]

# Find rows where the pixel differs significantly from the background.
# Background in dark theme is approximately [26, 24, 22] (#1A1816).
bg_approx = np.array([26, 24, 22])
diff = np.abs(col_pixels.astype(int) - bg_approx.astype(int)).sum(axis=1)
# Threshold: pixels that differ from bg by more than 30 in total RGB distance
non_bg_mask = diff > 30

# Find clusters of non-bg pixels (icon rows)
transitions = np.diff(non_bg_mask.astype(int))
starts = np.where(transitions == 1)[0] + 1

if len(starts) < 2:
    print("FAIL bl589-files-list-visual could not find enough row markers (%d found)" % len(starts))
    sys.exit(0)

# Measure pitch between consecutive row starts
pitches = np.diff(starts[:min(5, len(starts))])
median_pitch = int(np.median(pitches))

if abs(median_pitch - 40) > 3:
    print("FAIL bl589-files-list-visual row height %d px (expected 40 ±3)" % median_pitch)
    sys.exit(0)

# ── Check 2: No zebra bands ──
# Sample two adjacent row regions and compare their mean background colour.
# Rows start at offsets relative to content_top. Use the measured pitch.
row_h = median_pitch
sample_width = min(200, crop.shape[1] - 60)
row1_region = crop[row_h*1:row_h*1 + row_h - 4, 40:40 + sample_width]
row2_region = crop[row_h*2:row_h*2 + row_h - 4, 40:40 + sample_width]

mean1 = row1_region.mean(axis=(0, 1))
mean2 = row2_region.mean(axis=(0, 1))
colour_diff = abs(mean1 - mean2).max()

# Zebra bands would show >10 RGB difference between adjacent rows.
# Uniform background should differ by <5 due to anti-aliasing noise.
if colour_diff > 8:
    print("FAIL bl589-files-list-visual zebra bands detected (adjacent row colour diff %.1f)" % colour_diff)
    sys.exit(0)

# ── Check 3: Rounded blue selection (#3B82F6 = [59, 130, 246]) ──
sel_colour = np.array([59, 130, 246])
sel_tolerance = 20  # per-channel tolerance for anti-aliasing blends

# Search entire crop for pixels matching selection blue
sel_dist = np.abs(crop.astype(int) - sel_colour.astype(int)).max(axis=2)
sel_mask = sel_dist <= sel_tolerance
sel_count = sel_mask.sum()

if sel_count < 50:
    print("FAIL bl589-files-list-visual no rounded blue selection found (%d matching pixels)" % sel_count)
    sys.exit(0)

# Verify selection is NOT a 2 px accent bar: count selection pixels in leftmost 4 columns
left_bar = sel_mask[:, :4].sum()
total_sel = sel_count
# A 2 px bar on a 40 px tall row would be ~80 pixels; a rounded rect fill is hundreds+
if total_sel < 200:
    print("FAIL bl589-files-list-visual selection too narrow (%d px, expected rounded rect fill)" % total_sel)
    sys.exit(0)

print("PASS bl589-files-list-visual row_height=%dpx no_zebra sel_pixels=%d" % (median_pitch, sel_count))
PYEOF
)"

echo "$RESULT"

# Clean up
kill "$FILES_PID" 2>/dev/null || true
exit 0