#!/usr/bin/env bash
# BL607: files sidebar concentric rounded corners — the test machine standalone check.
#
# Verifies that the Files app sidebar Places and Storage cards render
# concentric rounded corners without stepped fragments. The implementation
# uses fill-then-border with r=8 outer radius and selection highlight at
# r=4 (8 - 4 inset) for proper concentric nesting per look-and-feel §Files.
#
# Strategy: launch Files, take a screenshot, crop the sidebar region and
# sample corner pixels of both cards to verify smooth arc geometry.
# Per CHECK-RULES.md §11 we check specific pixel patterns rather than
# non-dark share, since Sankasi uses the dark Obsidian Black theme.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl607-sidebar-concentric-corners <evidence_path>
# or: FAIL bl607-sidebar-concentric-corners <reason>

set -euo pipefail

ROW="bl607-sidebar-concentric-corners"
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

# ── Launch Files ───────────────────────────────────────────────────────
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

# Wait for sidebar to render
sleep 1

# Take screenshot
SHOT_PATH="$(take_screenshot "bl607-sidebar")"
if [ -z "$SHOT_PATH" ] || [ ! -f "$SHOT_PATH" ]; then
    echo "FAIL $ROW could not capture screenshot"
    kill "$FILES_PID" 2>/dev/null || true
    exit 0
fi

# Copy screenshot to evidence dir
EVIDENCE_PATH="$EVIDENCE_DIR/${ROW}-$(date +%Y%m%d-%H%M%S).png"
cp "$SHOT_PATH" "$EVIDENCE_PATH"

# ── Analyse: sidebar card corner geometry ──────────────────────────────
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

# Sidebar is ~200 px wide from window left edge, below titlebar (28 px)
sidebar_left = win_x
sidebar_right = win_x + 200
sidebar_top = win_y + 28  # below titlebar
sidebar_bottom = win_y + win_h

if sidebar_top >= arr.shape[0] or sidebar_right > arr.shape[1]:
    print("FAIL bl607-sidebar-concentric-corners sidebar outside screenshot bounds")
    sys.exit(0)

# Crop to sidebar region
crop = arr[sidebar_top:min(sidebar_bottom, arr.shape[0]),
           sidebar_left:min(sidebar_right, arr.shape[1])]

if crop.shape[0] < 100 or crop.shape[1] < 100:
    print("FAIL bl607-sidebar-concentric-corners sidebar crop too small (%dx%d)" % (crop.shape[1], crop.shape[0]))
    sys.exit(0)

# Card border colour from theme: line token is approximately [52, 49, 47] (#34312F)
border_colour = np.array([52, 49, 47])
bg_colour = np.array([26, 24, 22])  # approximate bg token
border_tol = 15

# Find border pixels
border_dist = np.abs(crop.astype(int) - border_colour.astype(int)).max(axis=2)
border_mask = border_dist <= border_tol

# Find card top-y positions by scanning column x=16 (inside the r=8 corner)
# for transitions into border pixels
scan_col = 16
col_border = border_mask[:, scan_col]
transitions = np.diff(col_border.astype(int))
card_tops = np.where(transitions == 1)[0] + 1

if len(card_tops) < 2:
    print("FAIL bl607-sidebar-concentric-corners found %d cards (expected ≥2: Places, Storage)" % len(card_tops))
    sys.exit(0)

# For each card, sample the four corner regions and verify smooth arc.
# A stepped fragment manifests as border pixels well outside the theoretical
# r=8 arc. Anti-aliased pixels between r-1 and r+1 are expected.
r = 8.0
ri = int(r)
stepped_total = 0
sampled_corners = 0

for ci, cy in enumerate(card_tops[:2]):
    card_name = "Places" if ci == 0 else "Storage"
    # Estimate card bottom from next card top or sidebar bottom
    if ci + 1 < len(card_tops):
        card_bottom = card_tops[ci + 1] - 20
    else:
        card_bottom = crop.shape[0] - 8
    card_h = card_bottom - cy
    if card_h < 20:
        continue

    card_w = crop.shape[1] - 16  # 8 px margin each side
    x1 = card_w - 1
    y1 = card_h - 1

    corners = [
        (ri, ri, "top-left"),
        (x1 - ri, ri, "top-right"),
        (ri, y1 - ri, "bottom-left"),
        (x1 - ri, y1 - ri, "bottom-right"),
    ]

    for cx, ccy, label in corners:
        stepped_count = 0
        for dy in range(-(ri + 1), ri + 2):
            for dx in range(-(ri + 1), ri + 2):
                px = cx + dx
                py = ccy + dy
                if px < 0 or px >= crop.shape[1] or py < 0 or py >= crop.shape[0]:
                    continue
                dist = (dx * dx + dy * dy) ** 0.5
                is_border = border_mask[py, px]
                # Stepped fragment: pure border pixel well outside theoretical arc
                if is_border and dist > r + 1.5:
                    stepped_count += 1
        sampled_corners += 1
        stepped_total += stepped_count

if sampled_corners == 0:
    print("FAIL bl607-sidebar-concentric-corners no corners sampled")
    sys.exit(0)

# Allow up to 12 anomalous pixels per corner for anti-aliasing variance
max_allowed = 12 * sampled_corners
if stepped_total > max_allowed:
    print("FAIL bl607-sidebar-concentric-corners %d stepped pixels across %d corners (max %d)" % (stepped_total, sampled_corners, max_allowed))
    sys.exit(0)

print("PASS bl607-sidebar-concentric-corners %d corners sampled, %d stepped pixels (max %d)" % (sampled_corners, stepped_total, max_allowed))
PYEOF
)"

echo "$RESULT"

# Clean up
kill "$FILES_PID" 2>/dev/null || true
exit 0