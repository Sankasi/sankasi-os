#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# TB7 (Power): click the power/battery icon in the right cluster; verify power popup opens.
# Power centre ≈ 1920 - 8 - 28(SD) - 4 - 60(DT) - 4 - 28(User) - 4 - 14 = ~1770
#
# MEASURED ASSERTION: queries the compositor inspect socket for a popup
# surface whose app_id matches the top bar appearing after the click.
# Falls back to pixel diff over the popover region when the inspect socket
# is unavailable or returns no matching popup.
#
# Uses /usr/local/bin/sk-press (X names, chords with +; holds device 3 s
# before and 4 s after the key).
# BL201: use set -u only (not -e) so we can handle failures explicitly
# and always produce PASS/FAIL output instead of silent exit.
set -uo pipefail

ROW="TB7-Power"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
CLICK="$SCRIPT_DIR/sk-click.py"
. "$SCRIPT_DIR/bar-layout.sh"
SCREENSHOT_DIR="$HOME/Pictures/Screenshots"
SOCK_PATH="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
SK_PRESS="/usr/local/bin/sk-press"

mkdir -p "$SCREENSHOT_DIR"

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

count_bar_popups() {
	local json="$1"
	[ -z "$json" ] && { echo "0"; return; }
	python3 -c "
import json, sys
try:
	data = json.loads('''$json''')
except:
	print('0'); sys.exit(0)
popups = [w for w in data.get('windows', [])
	if w.get('kind') == 'popup' and 'top-bar' in (w.get('app_id') or '')]
if popups:
	b = popups[0].get('bounds', {})
	print(f'{len(popups)} {b.get(\"x\",0)} {b.get(\"y\",0)} {b.get(\"width\",0)} {b.get(\"height\",0)}')
else:
	print('0')
" 2>/dev/null || echo "0"
}

pixel_popup_check() {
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
non_bg = 0
total = 0
for y in range(40, min(140, h)):
	for x in range(max(0, w-200), w):
		r, g, b = px[x, y][:3]
		total += 1
		if abs(r - 20) > 20 or abs(g - 24) > 20 or abs(b - 28) > 20:
			non_bg += 1
if total == 0:
	print('EMPTY_REGION')
elif non_bg * 100 // total < 5:
	print(f'NO_POPUP_PIXELS:{non_bg}/{total}')
else:
	print(f'POPUP_VISIBLE:{non_bg}/{total}')
" 2>&1
}

# ---------------------------------------------------------------------------
# Main
# ---------------------------------------------------------------------------

# BL201: record check start time so we can reject stale screenshots.
CHECK_START_EPOCH=$(date +%s)

"$SK_PRESS" escape 2>/dev/null || true
sleep 0.5

PRE_JSON=$(inspect_query)
PRE_COUNT=$(count_bar_popups "$PRE_JSON" | awk '{print $1}')

python3 "$CLICK" click "$(bx power)" 14
sleep 1.0

# 25 Nov: the popup this button opens must be the one open (by namespace); a pixel change alone proved nothing.
OPEN_NS=$(bar_popup_ns)
if ! ls /sys/class/power_supply/BAT* >/dev/null 2>&1; then
	"$SK_PRESS" Escape 2>/dev/null || true
	if [ -z "$OPEN_NS" ]; then
		echo "PASS $ROW no battery: the power icon opens no popover (BL259), none open"
		exit 0
	fi
	echo "FAIL $ROW no battery but a popup opened: $OPEN_NS"
	exit 1
fi
if ! echo "$OPEN_NS" | grep -x "sankasi-battery-menu" >/dev/null; then
	echo "FAIL $ROW clicked $(bx power),14 but sankasi-battery-menu is not open (open: ${OPEN_NS:-none})"
	"$SK_PRESS" Escape 2>/dev/null || true
	exit 1
fi

POST_JSON=$(inspect_query)
POST_RESULT=$(count_bar_popups "$POST_JSON")
POST_COUNT=$(echo "$POST_RESULT" | awk '{print $1}')

"$SK_PRESS" Print 2>/dev/null || true
sleep 0.5
LATEST=$(ls -t "$SCREENSHOT_DIR"/*.png 2>/dev/null | sed -n 1p)

# BL201: reject stale evidence — screenshot must be newer than check start.
if [ -n "$LATEST" ]; then
	SHOT_EPOCH=$(stat -c %Y "$LATEST" 2>/dev/null || stat -f %m "$LATEST" 2>/dev/null || echo 0)
	if [ "$SHOT_EPOCH" -lt "$CHECK_START_EPOCH" ]; then
		echo "FAIL $ROW screenshot is stale ($(date -d "@$SHOT_EPOCH" +%T 2>/dev/null || date -r "$SHOT_EPOCH" +%T 2>/dev/null), check started $(date -d "@$CHECK_START_EPOCH" +%T 2>/dev/null || date -r "$CHECK_START_EPOCH" +%T 2>/dev/null)) — fresh evidence required"
		exit 1
	fi
fi

if [ -z "$LATEST" ]; then
	echo "FAIL $ROW no screenshot found in $SCREENSHOT_DIR"
	exit 1
fi

if (( POST_COUNT > PRE_COUNT )) && (( POST_COUNT > 0 )); then
	BOUNDS=$(echo "$POST_RESULT" | awk '{print $2,$3,$4,$5}')
	echo "PASS $ROW $LATEST (inspect_socket: popup_count=$POST_COUNT, bounds=$BOUNDS)"
	exit 0
fi

PIXEL_RESULT=$(pixel_popup_check "$LATEST")
case "$PIXEL_RESULT" in
	POPUP_VISIBLE*)
		echo "PASS $ROW $LATEST (pixel_fallback: $PIXEL_RESULT)"
		;;
	NO_PIL)
		if journalctl --user -u sankasi-top-bar --since "3 seconds ago" 2>/dev/null | grep -i "power\|battery\|control.centre\|popup.*open" >/dev/null; then
			echo "PASS $ROW $LATEST (journalctl match, no PIL or inspect socket)"
		else
			echo "FAIL $ROW no inspect socket popup, no pixel evidence, no journalctl match"
			exit 1
		fi
		;;
	*)
		echo "FAIL $ROW power popup not visible: inspect_socket popup_count=$POST_COUNT (was $PRE_COUNT), pixel=$PIXEL_RESULT"
		exit 1
		;;
esac