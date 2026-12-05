#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock (exactly once; _PC3_INPUT_LOCK_FD guards re-entry)
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL354: WN1 hover — pointer over each button brightens it, inactive window
# buttons are muted. Two windows, sk-click hover, pixel comparison, PASS/FAIL.
#
# Strategy:
# 1. Open two windows (sankasi-terminal + sankasi-files) side by side.
# 2. Query inspect socket for both windows' titlebar button regions.
# 3. Hover pointer over active window's close button → screenshot → measure
#    button pixel brightness (should be bright/high-saturation).
# 4. Hover pointer over inactive window's close button → screenshot → measure
#    button pixel brightness (should be muted/desaturated).
# 5. Assert active button brightness > inactive button brightness by ≥20%.
#
# Input etiquette: uses sk-click.py move for hover (no click), sk-press only
# for Print (screenshot). Coordinator runs this on the test machine; never run it yourself.
#
# Outputs exactly: PASS WN1 <evidence> or FAIL WN1 <reason>

ROW="WN1"
CLICK="$SCRIPT_DIR/pc3-click.py"
SK_PRESS="/usr/local/bin/sk-press"
SCREENSHOT_DIR="$HOME/Pictures/Screenshots"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
INSPECT_SOCK="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/sankasi/compositor.sock"
TITLEBAR_H=28

mkdir -p "$SCREENSHOT_DIR" "$EVIDENCE_DIR"

export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

# ---------------------------------------------------------------------------
# Pre-flight
# ---------------------------------------------------------------------------
if [ ! -x "$CLICK" ]; then
	echo "FAIL $ROW sk-click.py not found or not executable at $CLICK"
	exit 0
fi

if [ ! -x "$SK_PRESS" ]; then
	echo "FAIL $ROW sk-press not found at $SK_PRESS"
	exit 0
fi

if [ ! -S "$INSPECT_SOCK" ]; then
	echo "FAIL $ROW inspect socket not found at $INSPECT_SOCK"
	exit 0
fi

# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------

latest_screenshot() {
	local result=""
	while IFS= read -r line; do
		result="${line#* }"
		break
	done < <(find "$SCREENSHOT_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)
	echo "$result"
}

take_screenshot() {
	local before_count after_count screenshot=""
	before_count=$(ls -1 "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | wc -l)
	timeout --signal=KILL 10 "$SK_PRESS" --settle 0.5 Print >/dev/null 2>&1 || true
	for i in $(seq 1 10); do
		after_count=$(ls -1 "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | wc -l)
		if [ "$after_count" -gt "$before_count" ]; then
			screenshot=$(ls -1t "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | sed -n 1p)
			break
		fi
		sleep 0.5
	done
	echo "$screenshot"
}

hover_pointer() {
	local x="$1" y="$2"
	timeout --signal=KILL 10 python3 "$CLICK" move "$x" "$y" >/dev/null 2>&1 || true
	sleep 0.5
}

# Query inspect socket for all window geometries. Returns JSON array of
# {x, y, w, h, focused, app_id} objects.
query_windows() {
	timeout 5 python3 -I -c "
import json, socket, sys
sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
sock.settimeout(4)
try:
    sock.connect(sys.argv[1])
    data = b''
    while True:
        chunk = sock.recv(65536)
        if not chunk:
            break
        data += chunk
    report = json.loads(data)
    windows = []
    for w in report.get('windows', []):
        b = w.get('bounds', {})
        windows.append({
            'x': b.get('x', 0),
            'y': b.get('y', 0),
            'w': b.get('w', 0),
            'h': b.get('h', 0),
            'focused': w.get('focused', False),
            'app_id': (w.get('app_id') or ''),
        })
    print(json.dumps(windows))
except Exception as e:
    print(f'ERROR:{e}', file=sys.stderr)
    print('[]')
finally:
    sock.close()
" "$INSPECT_SOCK" 2>&1
}

# Measure average brightness of a circular button region in a screenshot.
# Args: screenshot_path cx cy radius
# Returns BRIGHTNESS:<value> where value is 0-255 average luminance.
measure_button_brightness() {
	local screenshot="$1" cx="$2" cy="$3" radius="$4"
	python3 -I -c "
import sys
try:
    from PIL import Image
except ImportError:
    print('NO_PIL')
    sys.exit(0)
img = Image.open('$screenshot')
w, h = img.size
px = img.load()
cx, cy, r = int('$cx'), int('$cy'), int('$radius')
lum_sum = 0
count = 0
for yy in range(max(0, cy - r), min(h, cy + r + 1)):
    for xx in range(max(0, cx - r), min(w, cx + r + 1)):
        if (xx - cx)**2 + (yy - cy)**2 <= r**2:
            rv, gv, bv = px[xx, yy][:3]
            lum_sum += (rv + gv + bv) // 3
            count += 1
if count == 0:
    print('BRIGHTNESS:0')
else:
    print(f'BRIGHTNESS:{lum_sum // count}')
" 2>&1
}

# ---------------------------------------------------------------------------
# Step 1: Launch two windows side by side
# ---------------------------------------------------------------------------
sankasi-terminal &>/dev/null &
TERM_PID=$!
sleep 2.0

sankasi-files &>/dev/null &
FILES_PID=$!
sleep 2.0

cleanup() {
	kill "$TERM_PID" "$FILES_PID" 2>/dev/null || true
	wait "$TERM_PID" "$FILES_PID" 2>/dev/null || true
}
trap cleanup EXIT

if ! kill -0 "$TERM_PID" 2>/dev/null; then
	echo "FAIL $ROW sankasi-terminal did not start"
	exit 0
fi
if ! kill -0 "$FILES_PID" 2>/dev/null; then
	echo "FAIL $ROW sankasi-files did not start"
	exit 0
fi

# Poll inspect socket up to 10 s for both windows to map.
FOUND_BOTH=false
for i in $(seq 1 20); do
	WINDOWS_JSON=$(query_windows)
	WINDOW_COUNT=$(echo "$WINDOWS_JSON" | python3 -I -c "import json,sys; print(len(json.loads(sys.stdin.read())))" 2>/dev/null || echo 0)
	if [ "$WINDOW_COUNT" -ge 2 ]; then
		FOUND_BOTH=true
		break
	fi
	sleep 0.5
done

if [ "$FOUND_BOTH" != "true" ]; then
	echo "FAIL $ROW expected ≥2 windows in inspect socket after 10 s, got $WINDOW_COUNT"
	exit 0
fi

# Extract focused (active) and unfocused (inactive) window button centres.
BUTTON_INFO=$(echo "$WINDOWS_JSON" | python3 -I -c "
import json, sys
windows = json.loads(sys.stdin.read())
active = None
inactive = None
for w in windows:
    bx = w['x'] + 14  # close button centre x (margin 8 + radius 6)
    by = w['y'] - $TITLEBAR_H + 14  # close button centre y
    if w['focused']:
        active = {'cx': bx, 'cy': by, 'app': w['app_id']}
    else:
        if inactive is None:
            inactive = {'cx': bx, 'cy': by, 'app': w['app_id']}
if active and inactive:
    print(f\"{active['cx']} {active['cy']} {inactive['cx']} {inactive['cy']}\")
else:
    print('MISSING')
" 2>&1)

case "$BUTTON_INFO" in
	MISSING)
		echo "FAIL $ROW could not find both active and inactive windows in inspect output"
		exit 0
		;;
esac

read -r ACTIVE_CX ACTIVE_CY INACTIVE_CX INACTIVE_CY <<< "$BUTTON_INFO"
echo "[$(date +%T)] Active button centre: ($ACTIVE_CX, $ACTIVE_CY)"
echo "[$(date +%T)] Inactive button centre: ($INACTIVE_CX, $INACTIVE_CY)"

# ---------------------------------------------------------------------------
# Step 3: Hover over active window button, screenshot, measure brightness
# ---------------------------------------------------------------------------
hover_pointer "$ACTIVE_CX" "$ACTIVE_CY"
ACTIVE_SHOT=$(take_screenshot)
if [ -z "$ACTIVE_SHOT" ] || [ ! -f "$ACTIVE_SHOT" ]; then
	echo "FAIL $ROW no screenshot after hovering active button"
	exit 0
fi
cp "$ACTIVE_SHOT" "$EVIDENCE_DIR/wn1-hover-active.png" 2>/dev/null || true

ACTIVE_BRIGHT=$(measure_button_brightness "$ACTIVE_SHOT" "$ACTIVE_CX" "$ACTIVE_CY" 6)
case "$ACTIVE_BRIGHT" in
	BRIGHTNESS:*)
		ACTIVE_VAL="${ACTIVE_BRIGHT#BRIGHTNESS:}"
		;;
	NO_PIL)
		echo "FAIL $ROW PIL required for button brightness measurement"
		exit 0
		;;
	*)
		echo "FAIL $ROW unexpected active brightness result: $ACTIVE_BRIGHT"
		exit 0
		;;
esac

# ---------------------------------------------------------------------------
# Step 4: Hover over inactive window button, screenshot, measure brightness
# ---------------------------------------------------------------------------
hover_pointer "$INACTIVE_CX" "$INACTIVE_CY"
INACTIVE_SHOT=$(take_screenshot)
if [ -z "$INACTIVE_SHOT" ] || [ ! -f "$INACTIVE_SHOT" ]; then
	echo "FAIL $ROW no screenshot after hovering inactive button"
	exit 0
fi
cp "$INACTIVE_SHOT" "$EVIDENCE_DIR/wn1-hover-inactive.png" 2>/dev/null || true

INACTIVE_BRIGHT=$(measure_button_brightness "$INACTIVE_SHOT" "$INACTIVE_CX" "$INACTIVE_CY" 6)
case "$INACTIVE_BRIGHT" in
	BRIGHTNESS:*)
		INACTIVE_VAL="${INACTIVE_BRIGHT#BRIGHTNESS:}"
		;;
	*)
		echo "FAIL $ROW unexpected inactive brightness result: $INACTIVE_BRIGHT"
		exit 0
		;;
esac

# ---------------------------------------------------------------------------
# Step 5: Assert active button is brighter than inactive by ≥20%
# ---------------------------------------------------------------------------
echo "[$(date +%T)] Active button brightness: $ACTIVE_VAL"
echo "[$(date +%T)] Inactive button brightness: $INACTIVE_VAL"

THRESHOLD=$(python3 -I -c "print(int($INACTIVE_VAL * 1.20))" 2>/dev/null || echo 0)

if [ "$ACTIVE_VAL" -gt "$THRESHOLD" ]; then
	echo "PASS $ROW active=$ACTIVE_VAL inactive=$INACTIVE_VAL (threshold=$THRESHOLD) screenshots=$ACTIVE_SHOT,$INACTIVE_SHOT"
else
	echo "FAIL $ROW active button not sufficiently brighter than inactive: active=$ACTIVE_VAL inactive=$INACTIVE_VAL threshold=$THRESHOLD screenshots=$ACTIVE_SHOT,$INACTIVE_SHOT"
fi