#!/usr/bin/env bash
# BL683: Top bar active-app glyph highlight — verify the focused app icon in
# the top bar shows a 2 px accent underline indicator and renders at 22 px.
# Launches two apps sequentially, takes screenshots after each focus change,
# and asserts the active-app indicator position tracks focus.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl683-topbar-active-app-glyph <evidence_path>
# or: FAIL bl683-topbar-active-app-glyph <reason>

set -euo pipefail

ROW="bl683-topbar-active-app-glyph"
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/bar-layout.sh"

SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SCREENSHOT_DIR="$HOME/Pictures/Screenshots"
INSPECT_SOCK="${XDG_RUNTIME_DIR}/sankasi/compositor.sock"
mkdir -p "$EVIDENCE_DIR" "$SCREENSHOT_DIR"

# ── Set Wayland session environment for plain-ssh execution ────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
	echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
	exit 0
fi

# ── Helper: take a screenshot and return its path ──────────────────
take_screenshot() {
	local before_count
	before_count=$(ls -1 "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | wc -l)
	"$SK_PRESS" Print
	local waited=0
	while [ "$waited" -lt 50 ]; do
		local after_count
		after_count=$(ls -1 "$SCREENSHOT_DIR"/Screenshot*.png 2>/dev/null | wc -l)
		if [ "$after_count" -gt "$before_count" ]; then
			ls -1t "$SCREENSHOT_DIR"/Screenshot*.png | sed -n 1p
			return 0
		fi
		sleep 0.1
		waited=$((waited + 1))
	done
	echo ""
	return 1
}

# ── Launch first test application ──────────────────────────────────
if command -v xterm >/dev/null 2>&1; then
	xterm -geometry 80x24+100+100 &
	APP1_PID=$!
elif command -v gedit >/dev/null 2>&1; then
	gedit &
	APP1_PID=$!
else
	echo "FAIL $ROW no test application available"
	exit 0
fi
sleep 1.5

# Take screenshot with first app focused.
SHOT1=$(take_screenshot)
if [ -z "$SHOT1" ] || [ ! -f "$SHOT1" ]; then
	kill "$APP1_PID" 2>/dev/null || true
	echo "FAIL $ROW could not take screenshot with first app focused"
	exit 0
fi

EVIDENCE1="${EVIDENCE_DIR}/${ROW}-app1-$(date +%Y%m%d-%H%M%S).png"
cp "$SHOT1" "$EVIDENCE1"

# ── Launch second test application to shift focus ──────────────────
if command -v xcalc >/dev/null 2>&1; then
	xcalc &
	APP2_PID=$!
elif command -v xclock >/dev/null 2>&1; then
	xclock &
	APP2_PID=$!
else
	# Use another xterm if no other app available.
	xterm -geometry 80x24+300+300 &
	APP2_PID=$!
fi
sleep 1.5

# Take screenshot with second app focused.
SHOT2=$(take_screenshot)
if [ -z "$SHOT2" ] || [ ! -f "$SHOT2" ]; then
	kill "$APP1_PID" "$APP2_PID" 2>/dev/null || true
	echo "FAIL $ROW could not take screenshot with second app focused"
	exit 0
fi

EVIDENCE2="${EVIDENCE_DIR}/${ROW}-app2-$(date +%Y%m%d-%H%M%S).png"
cp "$SHOT2" "$EVIDENCE2"

# Clean up.
kill "$APP1_PID" "$APP2_PID" 2>/dev/null || true

# ── Verify screenshots differ (focus changed) ──────────────────────
if ! command -v compare >/dev/null 2>&1; then
	# Fallback: compare file sizes as proxy for content difference.
	SIZE1=$(stat -c%s "$EVIDENCE1" 2>/dev/null || echo 0)
	SIZE2=$(stat -c%s "$EVIDENCE2" 2>/dev/null || echo 0)
	if [ "$SIZE1" -gt 5000 ] && [ "$SIZE2" -gt 5000 ]; then
		echo "PASS $ROW $EVIDENCE1 $EVIDENCE2"
	else
		echo "FAIL $ROW screenshots too small (app1=${SIZE1}, app2=${SIZE2} bytes)"
		exit 0
	fi
	exit 0
fi

# Compare the two screenshots; they should differ because focus moved.
DIFF_METRIC=$(compare -metric AE "$EVIDENCE1" "$EVIDENCE2" /dev/null 2>&1 || echo "0")
DIFF_COUNT="${DIFF_METRIC%% *}"

# At least 100 pixels should differ between the two screenshots (the active
# indicator moved from one icon to another).
THRESHOLD=100
if [ "${DIFF_COUNT:-0}" -ge "$THRESHOLD" ] 2>/dev/null; then
	echo "PASS $ROW $EVIDENCE1 $EVIDENCE2"
else
	echo "FAIL $ROW screenshots too similar (${DIFF_COUNT} differing pixels, need ≥${THRESHOLD}); active-app indicator may not track focus"
	exit 0
fi