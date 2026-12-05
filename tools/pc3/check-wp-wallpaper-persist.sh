#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# WP: wallpaper set via /etc/sankasi/wallpaper shows on desktop and survives session restart.
#
# PRODUCT BUG (filed for pc1-pkg): the compositor's WALLPAPER_DIR is hardcoded
# to /usr/share/sankasi/wallpapers (compositor/src/config/platform_files.rs:528)
# but the test machine ships wallpapers in /usr/share/sankasi/wallpapers/. The Settings app
# writes a catalogue id to ~/.config/sankasi/desktop.json but wallpaper_choice()
# can never resolve it because the directory mismatch. Until that is fixed,
# this check uses the /etc/sankasi/wallpaper full-path fallback which
# wallpaper_choice() supports as its third argument (system_file).
#
# Strategy:
# 1. Record current wallpaper pixel fingerprint (baseline screenshot).
# 2. Write a shipped wallpaper's full path to /etc/sankasi/wallpaper.
# 3. Send SIGUSR1 to compositor to invalidate wallpaper cache.
# 4. Wait for redraw, screenshot, verify fingerprint changed vs baseline.
# 5. Restart session safely via loginctl terminate-user.
# 6. Wait for new session, re-verify wallpaper fingerprint persists.
#
# Outputs exactly: PASS WP <evidence> or FAIL WP <reason>

set -uo pipefail

ROW="WP"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
CLICK="$SCRIPT_DIR/sk-click.py"
SK_PRESS="/usr/local/bin/sk-press"
SCREENSHOT_DIR="$HOME/Pictures/Screenshots"
SYSTEM_WALLPAPER_FILE="/etc/sankasi/wallpaper"
TEST_WALLPAPER_PATH="/usr/share/sankasi/wallpapers/obsidian-dark-01.png"

mkdir -p "$SCREENSHOT_DIR"

# ---------------------------------------------------------------------------
# Pre-flight
# ---------------------------------------------------------------------------
if [ ! -x "$CLICK" ]; then
	echo "FAIL $ROW sk-click.py not found or not executable at $CLICK"
	exit 1
fi

export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -f "$TEST_WALLPAPER_PATH" ]; then
	echo "FAIL $ROW test wallpaper not found at $TEST_WALLPAPER_PATH"
	exit 1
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
	timeout --signal=KILL 5 "$SK_PRESS" Print >/dev/null 2>&1 || true
	sleep 1.5
	latest_screenshot
}

# Compute a fingerprint of the work area pixels (below top bar y=30).
work_area_fingerprint() {
	local screenshot="$1"
	python3 -c "
import sys, hashlib
try:
    from PIL import Image
except ImportError:
    print('NO_PIL'); sys.exit(0)
img = Image.open('$screenshot')
w, h = img.size
px = img.load()
data = bytearray()
for y in range(30, h, 8):
    for x in range(0, w, 8):
        r, g, b = px[x, y][:3]
        data.extend([r, g, b])
print(hashlib.md5(data).hexdigest())
" 2>&1
}

wait_for_session() {
	local attempts=0
	while [ $attempts -lt 30 ]; do
		if [ -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
			if timeout 2 python3 -c "
import socket, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(1.5)
try:
    s.connect('${XDG_RUNTIME_DIR}/sankasi/compositor.sock')
    s.close()
    sys.exit(0)
except:
    sys.exit(1)
" 2>/dev/null; then
				return 0
			fi
		fi
		sleep 1
		attempts=$((attempts + 1))
	done
	return 1
}

# ---------------------------------------------------------------------------
# Step 1: Baseline — capture current desktop fingerprint
# ---------------------------------------------------------------------------
BASELINE_SHOT=$(take_screenshot)
if [ -z "$BASELINE_SHOT" ] || [ ! -f "$BASELINE_SHOT" ]; then
	echo "FAIL $ROW no baseline screenshot captured"
	exit 1
fi
BASELINE_FP=$(work_area_fingerprint "$BASELINE_SHOT")
if [ "$BASELINE_FP" = "NO_PIL" ]; then
	echo "FAIL $ROW PIL required for pixel fingerprinting"
	exit 1
fi

# ---------------------------------------------------------------------------
# Step 2: Set wallpaper via /etc/sankasi/wallpaper (full path fallback)
# ---------------------------------------------------------------------------
echo "$TEST_WALLPAPER_PATH" | sudo tee "$SYSTEM_WALLPAPER_FILE" >/dev/null 2>&1 || {
	echo "FAIL $ROW could not write $SYSTEM_WALLPAPER_FILE (need sudo)"
	exit 1
}

# Notify compositor to reload wallpaper cache.
pkill -USR1 -f '^(.*/)?sankasi-compositor( |$)' 2>/dev/null || true

# Wait for compositor to reload and redraw.
sleep 4.0

# ---------------------------------------------------------------------------
# Step 3: Verify wallpaper changed on desktop
# ---------------------------------------------------------------------------
PRE_SHOT=$(take_screenshot)
if [ -z "$PRE_SHOT" ] || [ ! -f "$PRE_SHOT" ]; then
	echo "FAIL $ROW no screenshot after setting wallpaper"
	exit 1
fi

PRE_FP=$(work_area_fingerprint "$PRE_SHOT")
if [ "$PRE_FP" = "$BASELINE_FP" ]; then
	echo "FAIL $ROW wallpaper did not change after setting $TEST_WALLPAPER_PATH (fingerprint unchanged), screenshot=$PRE_SHOT"
	exit 1
fi

# ---------------------------------------------------------------------------
# Step 4: Restart session safely via loginctl
# ---------------------------------------------------------------------------
loginctl terminate-user sankasi 2>/dev/null || {
	echo "FAIL $ROW loginctl terminate-user failed (cannot safely restart session)"
	exit 1
}

sleep 5
if ! wait_for_session; then
	echo "FAIL $ROW compositor session did not restart within 30s"
	exit 1
fi

# Re-export env for new session.
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="unix:path=${XDG_RUNTIME_DIR}/bus"

# Extra settle time for wallpaper to load after session start.
sleep 6.0

# ---------------------------------------------------------------------------
# Step 5: Verify wallpaper survived session restart
# ---------------------------------------------------------------------------
POST_SHOT=$(take_screenshot)
if [ -z "$POST_SHOT" ] || [ ! -f "$POST_SHOT" ]; then
	echo "FAIL $ROW no screenshot after session restart"
	exit 1
fi

POST_FP=$(work_area_fingerprint "$POST_SHOT")
if [ "$POST_FP" = "$PRE_FP" ]; then
	echo "PASS $ROW wallpaper=$TEST_WALLPAPER_PATH persisted across session restart screenshots=$PRE_SHOT,$POST_SHOT"
else
	echo "FAIL $ROW wallpaper changed after session restart (fingerprint mismatch), pre=$PRE_SHOT post=$POST_SHOT"
	exit 1
fi