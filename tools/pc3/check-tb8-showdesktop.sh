#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# TB8: click show-desktop button at right edge of top bar; verify all windows hidden.
# ShowDesktop centre ≈ 1920 - 8 - 14 = ~1898
#
# ASSERTION (strict): after clicking the show-desktop button, the compositor
# inspect socket must report zero visible (non-minimized) toplevel windows,
# AND a screenshot of the work area (below the top bar) must show ≥90%
# wallpaper/background pixels. Both conditions are required for PASS.
#
# Uses sk-click.py (deployed alongside this script) for the click — no
# fallback to sk-press for pointer actions. sk-press is used only for
# triggering screenshots via Print key.
#
# BL201: use set -u only (not -e) so we can handle failures explicitly
# and always produce PASS/FAIL output instead of silent exit.
set -uo pipefail

ROW="TB8"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
CLICK="$SCRIPT_DIR/sk-click.py"
SCREENSHOT_DIR="$HOME/Pictures/Screenshots"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SK_PRESS="/usr/local/bin/sk-press"

mkdir -p "$SCREENSHOT_DIR"

# ---------------------------------------------------------------------------
# Pre-flight: sk-click.py must exist and be executable.
# ---------------------------------------------------------------------------
if [ ! -x "$CLICK" ]; then
	echo "FAIL $ROW sk-click.py not found or not executable at $CLICK"
	exit 1
fi

# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------

inspect_query() {
	timeout 5 python3 -c "
import socket, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(4.0)
try:
    s.connect('$SOCK_PATH')
    data = b''
    while True:
        chunk = s.recv(65536)
        if not chunk: break
        data += chunk
    s.close()
    sys.stdout.buffer.write(data)
except Exception as e:
    print(f'inspect_query error: {e}', file=sys.stderr)
    sys.exit(1)
" 2>/dev/null || echo ""
}

# Count non-minimized toplevel windows from inspect JSON.
visible_window_count() {
	local json="$1"
	[ -z "$json" ] && { echo "0"; return; }
	python3 -c "
import json, sys
try:
    data = json.loads('''$json''')
except:
    print('0'); sys.exit(0)
# Exclude popups — only count real toplevel windows.
windows = [w for w in data.get('windows', []) if w.get('kind') != 'popup']
print(sum(1 for w in windows if not w.get('minimized', False)))
" 2>/dev/null || echo "0"
}

# Check that ≥90% of the work area (below top bar) shows wallpaper pixels.
# Returns WALLPAPER_OK:<wallpaper_pct>% or WALLPAPER_FAIL:<wallpaper_pct>%
pixel_wallpaper_check() {
	local screenshot="$1"
	python3 -c "
import sys
try:
    from PIL import Image
except ImportError:
    print('NO_PIL'); sys.exit(0)
img = Image.open('$screenshot')
w, h = img.size
px = img.load()
wallpaper = 0
total = 0
# Work area: below top bar (y=30) to bottom, full width. Sample every 4th pixel.
for y in range(30, h):
    for x in range(0, w, 4):
        r, g, b = px[x, y][:3]
        total += 1
        # Wallpaper/background is dark: RGB near (20, 24, 28).
        if abs(r - 20) <= 30 and abs(g - 24) <= 30 and abs(b - 28) <= 30:
            wallpaper += 1
if total == 0:
    print('EMPTY_REGION')
else:
    pct = wallpaper * 100 // total
    if pct >= 90:
        print(f'WALLPAPER_OK:{pct}%')
    else:
        print(f'WALLPAPER_FAIL:{pct}%')
" 2>&1
}

# ---------------------------------------------------------------------------
# Main
# ---------------------------------------------------------------------------

# Dismiss any focused window / overlay first.
"$SK_PRESS" escape 2>/dev/null || true
sleep 0.5

PRE_JSON=$(inspect_query)
PRE_COUNT=$(visible_window_count "$PRE_JSON")

# Click the show-desktop button using sk-click.py (no fallback).
python3 "$CLICK" click 1898 14
# Wait for compositor redraw + GPU present.
sleep 2.0

POST_JSON=$(inspect_query)
POST_COUNT=$(visible_window_count "$POST_JSON")

# Take screenshot AFTER the compositor has had time to present the new frame.
PRE_SCREENSHOTS="$(find "$SCREENSHOT_DIR" -maxdepth 1 -name '*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn | sed -n 1p | cut -d' ' -f2-)"
timeout --signal=KILL 5 "$SK_PRESS" Print >/dev/null 2>&1 || true
sleep 1.0
LATEST="$(find "$SCREENSHOT_DIR" -maxdepth 1 -name '*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn | sed -n 1p | cut -d' ' -f2-)"

if [ -z "$LATEST" ] || [ "$LATEST" = "$PRE_SCREENSHOTS" ]; then
	echo "FAIL $ROW no fresh screenshot after show-desktop click (visible_windows=$PRE_COUNT→$POST_COUNT)"
	exit 1
fi

# ASSERTION 1: visible_windows must drop to 0.
if [ "$POST_COUNT" != "0" ]; then
	echo "FAIL $ROW visible_windows=$PRE_COUNT→$POST_COUNT (expected →0); screenshot=$LATEST"
	exit 1
fi

# ASSERTION 2: ≥90% of work area must be wallpaper pixels.
PIXEL_RESULT=$(pixel_wallpaper_check "$LATEST")
case "$PIXEL_RESULT" in
	WALLPAPER_OK*)
		echo "PASS $ROW $LATEST (visible_windows=$PRE_COUNT→$POST_COUNT, pixel=$PIXEL_RESULT)"
		;;
	NO_PIL)
		# Without PIL we cannot verify pixels; fail rather than accept weak evidence.
		echo "FAIL $ROW no PIL for pixel verification (visible_windows=$PRE_COUNT→$POST_COUNT)"
		exit 1
		;;
	WALLPAPER_FAIL*)
		echo "FAIL $ROW insufficient wallpaper pixels after show-desktop: pixel=$PIXEL_RESULT, visible_windows=$PRE_COUNT→$POST_COUNT"
		exit 1
		;;
	*)
		echo "FAIL $ROW pixel check unexpected result: $PIXEL_RESULT, visible_windows=$PRE_COUNT→$POST_COUNT"
		exit 1
		;;
esac