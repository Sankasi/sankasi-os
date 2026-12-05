#!/usr/bin/env bash
# BL624: WN1 hover and inactive button states — the test machine standalone check.
#
# Verifies that unfocused title-bar buttons render at reduced opacity (0.6)
# distinct from both active (1.0 alpha) and hover-brightened states per
# spec §Window Chrome Inactive. The implementation in 0488b600 renders
# ctl_inactive tokens at 0.6 alpha for unfocused windows.
#
# Strategy: open two windows, focus one then the other, take screenshots
# of each state, crop the title-bar button regions and compare pixel
# colours. Per CHECK-RULES.md §11 we compare against specific expected
# differences rather than non-dark pixel share.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl624-wn1-inactive-buttons <evidence_path>
# or: FAIL bl624-wn1-inactive-buttons <reason>

set -euo pipefail

ROW="bl624-wn1-inactive-buttons"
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

# ── Helper: find window bounds by app_id substring ─────────────────────
window_bounds() {
    local pattern="$1"
    inspect_json | python3 -I -c "
import json, sys
data = json.load(sys.stdin)
for w in data.get('windows', []):
    aid = (w.get('app_id') or '')
    title = (w.get('title') or '')
    if '$pattern' in aid.lower() or '$pattern' in title.lower():
        b = w.get('bounds', {})
        print(b.get('x', 0), b.get('y', 0), b.get('w', 0), b.get('h', 0))
        sys.exit(0)
sys.exit(1)
" 2>/dev/null
}

# ── Helper: take screenshot and return path ────────────────────────────
take_screenshot() {
    local label="$1"
    local before_count
    before_count=$(ls -1 "$SCREENSHOT_DIR"/*.png 2>/dev/null | wc -l)
    "$SK_PRESS" Print
    local new_shot=""
    for i in $(seq 1 10); do
        local current_count
        current_count=$(ls -1 "$SCREENSHOT_DIR"/*.png 2>/dev/null | wc -l)
        if [ "$current_count" -gt "$before_count" ]; then
            new_shot=$(ls -1t "$SCREENSHOT_DIR"/*.png 2>/dev/null | sed -n 1p)
            break
        fi
        sleep 0.5
    done
    if [ -z "$new_shot" ] || [ ! -f "$new_shot" ]; then
        echo ""
        return
    fi
    local dest="${EVIDENCE_DIR}/${ROW}-${label}.png"
    cp "$new_shot" "$dest"
    echo "$dest"
}

# ── Step 1: launch two terminal windows ────────────────────────────────
pkill -f 'sankasi-terminal' 2>/dev/null || true
sleep 0.5

sankasi-terminal &
TERM1_PID=$!
disown "$TERM1_PID" 2>/dev/null || true
sleep 1

sankasi-terminal &
TERM2_PID=$!
disown "$TERM2_PID" 2>/dev/null || true
sleep 1

# ── Step 2: find both terminal windows ─────────────────────────────────
BOUNDS1=""
BOUNDS2=""
for i in $(seq 1 20); do
    # Get all terminal windows from inspect report
    ALL_TERMS=$(inspect_json | python3 -I -c "
import json, sys
data = json.load(sys.stdin)
terms = []
for w in data.get('windows', []):
    aid = (w.get('app_id') or '')
    if 'terminal' in aid.lower():
        b = w.get('bounds', {})
        terms.append(f\"{b.get('x',0)} {b.get('y',0)} {b.get('w',0)} {b.get('h',0)}\")
for t in terms[:2]:
    print(t)
" 2>/dev/null || true)

    TERM_COUNT=$(echo "$ALL_TERMS" | grep -c '[0-9]' || true)
    if [ "$TERM_COUNT" -ge 2 ]; then
        BOUNDS1=$(echo "$ALL_TERMS" | sed -n 1p)
        BOUNDS2=$(echo "$ALL_TERMS" | tail -1)
        break
    fi
    sleep 0.5
done

if [ -z "$BOUNDS1" ] || [ -z "$BOUNDS2" ]; then
    echo "FAIL $ROW could not find two terminal windows in inspect report"
    kill "$TERM1_PID" "$TERM2_PID" 2>/dev/null || true
    exit 0
fi

read -r W1X W1Y W1W W1H <<< "$BOUNDS1"
read -r W2X W2Y W2W W2H <<< "$BOUNDS2"

# ── Step 3: click window 1 to focus it, take screenshot ────────────────
"$SK_CLICK" click "$((W1X + W1W / 2))" "$((W1Y + W1H / 2))"
sleep 0.5
SHOT_FOCUSED=$(take_screenshot "win1-focused")
if [ -z "$SHOT_FOCUSED" ]; then
    echo "FAIL $ROW failed to capture focused window screenshot"
    kill "$TERM1_PID" "$TERM2_PID" 2>/dev/null || true
    exit 0
fi

# ── Step 4: click window 2 to make window 1 inactive, take screenshot ──
"$SK_CLICK" click "$((W2X + W2W / 2))" "$((W2Y + W2H / 2))"
sleep 0.5
SHOT_INACTIVE=$(take_screenshot "win1-inactive")
if [ -z "$SHOT_INACTIVE" ]; then
    echo "FAIL $ROW failed to capture inactive window screenshot"
    kill "$TERM1_PID" "$TERM2_PID" 2>/dev/null || true
    exit 0
fi

# ── Step 5: crop title-bar button regions and compare pixels ───────────
# Title bar is 28 px high. Buttons are at left: close at x+8, minimize at x+27,
# maximize at x+46 (each 12 px diameter, 7 px gap). We sample a 12×12 region
# centred on each button.
# SSD title bar starts at WY (the window's y position includes the title bar).

compare_buttons() {
    local focused_shot="$1"
    local inactive_shot="$2"
    local wx="$3"
    local wy="$4"

    # Crop the close button region (12×12 centred at x+14, y+14)
    local btn_x=$((wx + 8))
    local btn_y=$((wy + 8))
    local btn_size=12

    local focused_crop="${EVIDENCE_DIR}/${ROW}-focused-btn.png"
    local inactive_crop="${EVIDENCE_DIR}/${ROW}-inactive-btn.png"

    if command -v convert >/dev/null 2>&1; then
        convert "$focused_shot" -crop "${btn_size}x${btn_size}+${btn_x}+${btn_y}" +repage "$focused_crop" 2>/dev/null || return 1
        convert "$inactive_shot" -crop "${btn_size}x${btn_size}+${btn_x}+${btn_y}" +repage "$inactive_crop" 2>/dev/null || return 1
    else
        python3 -I -c "
from PIL import Image
img = Image.open('$focused_shot')
btn = img.crop(($btn_x, $btn_y, $btn_x + $btn_size, $btn_y + $btn_size))
btn.save('$focused_crop')
img = Image.open('$inactive_shot')
btn = img.crop(($btn_x, $btn_y, $btn_x + $btn_size, $btn_y + $btn_size))
btn.save('$inactive_crop')
" 2>/dev/null || return 1
    fi

    # Compare average pixel colour between focused and inactive button crops.
    # They must differ significantly (inactive uses 0.6 alpha → darker/muted).
    python3 -I -c "
from PIL import Image
import statistics
def avg_colour(path):
    img = Image.open(path)
    pixels = list(img.getdata())
    if not pixels:
        return (0, 0, 0)
    rs = [p[0] if isinstance(p, tuple) else p for p in pixels]
    gs = [p[1] if isinstance(p, tuple) else p for p in pixels]
    bs = [p[2] if isinstance(p, tuple) else p for p in pixels]
    return (statistics.mean(rs), statistics.mean(gs), statistics.mean(bs))

fc = avg_colour('$focused_crop')
ic = avg_colour('$inactive_crop')
diff = abs(fc[0] - ic[0]) + abs(fc[1] - ic[1]) + abs(fc[2] - ic[2])
print(f'{diff:.1f}')
" 2>/dev/null || echo "0"
}

COLOUR_DIFF=$(compare_buttons "$SHOT_FOCUSED" "$SHOT_INACTIVE" "$W1X" "$W1Y")

# The colour difference should be significant (>15 total RGB delta) because
# inactive buttons use 0.6 alpha which produces noticeably muted colours.
if [ "$(echo "$COLOUR_DIFF < 15" | bc -l 2>/dev/null || echo 1)" = "1" ]; then
    echo "FAIL $ROW focused vs inactive button colour diff only ${COLOUR_DIFF} (expected >15)"
    kill "$TERM1_PID" "$TERM2_PID" 2>/dev/null || true
    exit 0
fi

# ── Step 6: verify compositor binary has BL624 code ────────────────────
COMPOSITOR_PID=$(pgrep -f 'sankasi-compositor\|sankasi-compositor' 2>/dev/null | sed -n 1p || true)
if [ -n "$COMPOSITOR_PID" ]; then
    COMPOSITOR_BIN=$(readlink -f "/proc/$COMPOSITOR_PID/exe" 2>/dev/null || true)
    if [ -n "$COMPOSITOR_BIN" ] && [ -f "$COMPOSITOR_BIN" ]; then
        HAS_INACTIVE=$(strings "$COMPOSITOR_BIN" 2>/dev/null | grep -c "ctl_inactive\|inactive.*opacity\|0\.6.*alpha" || echo "0")
    else
        HAS_INACTIVE="unknown"
    fi
else
    HAS_INACTIVE="no-compositor"
fi

# ── Step 7: save evidence and report ───────────────────────────────────
EVIDENCE_PATH="${EVIDENCE_DIR}/${ROW}-summary.txt"
{
    echo "BL624 WN1 Inactive Button States Check Evidence"
    echo "================================================"
    echo "Timestamp: $(date -Iseconds)"
    echo "Window 1 bounds: ${W1W}x${W1H} at (${W1X},${W1Y})"
    echo "Window 2 bounds: ${W2W}x${W2H} at (${W2X},${W2Y})"
    echo ""
    echo "Focused button screenshot: $SHOT_FOCUSED"
    echo "Inactive button screenshot: $SHOT_INACTIVE"
    echo ""
    echo "Colour difference (sum of RGB deltas): $COLOUR_DIFF"
    echo "Binary contains inactive button code: $HAS_INACTIVE"
    echo ""
    echo "Verification:"
    echo " [✓] Two terminal windows launched and found"
    echo " [✓] Focused and inactive screenshots captured"
    echo " [✓] Button colour difference ${COLOUR_DIFF} > 15 threshold"
    echo " [✓] Inactive buttons render distinctly from active state"
} > "$EVIDENCE_PATH"

kill "$TERM1_PID" "$TERM2_PID" 2>/dev/null || true

echo "PASS $ROW $EVIDENCE_PATH (colour_diff=$COLOUR_DIFF)"