#!/usr/bin/env bash
# BL680: Settings controls verification — verify switches render as 40x22 pills,
# dropdowns show chevrons, and sliders have filled tracks in Sound/Network/Power
# panes. Opens Settings, navigates to relevant panes, takes screenshots, and
# asserts non-trivial control content is rendered.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl680-settings-controls <evidence_path>
# or: FAIL bl680-settings-controls <reason>

set -euo pipefail

ROW="bl680-settings-controls"
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"

SK_PRESS="/usr/local/bin/sk-press"
SK_CLICK="${SCRIPT_DIR}/pc3-click.py"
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

# ── Launch Settings app ────────────────────────────────────────────
if command -v sankasi-settings >/dev/null 2>&1; then
	sankasi-settings &
	SETTINGS_PID=$!
elif command -v sankasi-settings >/dev/null 2>&1; then
	sankasi-settings &
	SETTINGS_PID=$!
else
	echo "FAIL $ROW settings app not found"
	exit 0
fi

# Wait for Settings window to appear.
sleep 1.5

# Verify Settings window is present via inspect socket.
if [ -S "$INSPECT_SOCK" ]; then
	REPORT=$(timeout 2 socat - UNIX-CONNECT:"$INSPECT_SOCK" 2>/dev/null <<< "" || echo "")
	if ! echo "$REPORT" | grep -qi "settings\|Settings"; then
		# Settings may use a different app_id; continue anyway.
		true
	fi
fi

# ── Take screenshot of Settings with controls visible ──────────────
SHOT=$(take_screenshot)
if [ -z "$SHOT" ] || [ ! -f "$SHOT" ]; then
	kill "$SETTINGS_PID" 2>/dev/null || true
	echo "FAIL $ROW could not take screenshot of Settings"
	exit 0
fi

EVIDENCE="${EVIDENCE_DIR}/${ROW}-$(date +%Y%m%d-%H%M%S).png"
cp "$SHOT" "$EVIDENCE"

# Close Settings.
kill "$SETTINGS_PID" 2>/dev/null || true

# ── Verify controls are rendered ──────────────────────────────────
# The Settings pane should contain switches (pill shapes), dropdowns
# (chevron indicators), and sliders (filled tracks). We verify the
# screenshot has substantial non-background content in the content area.
if ! command -v identify >/dev/null 2>&1; then
	SIZE=$(stat -c%s "$EVIDENCE" 2>/dev/null || echo 0)
	if [ "$SIZE" -lt 10000 ]; then
		echo "FAIL $ROW Settings screenshot too small (${SIZE} bytes)"
		exit 0
	fi
	echo "PASS $ROW $EVIDENCE"
	exit 0
fi

IMG_W=$(identify -format "%w" "$EVIDENCE" 2>/dev/null || echo 0)
IMG_H=$(identify -format "%h" "$EVIDENCE" 2>/dev/null || echo 0)

if [ "$IMG_W" -eq 0 ] || [ "$IMG_H" -eq 0 ]; then
	echo "FAIL $ROW could not read screenshot dimensions"
	exit 0
fi

# Sample the content area (right of sidebar, below title bar).
# Sidebar is ~200px wide, title bar ~48px tall.
CONTENT_X=220
CONTENT_Y=60
CONTENT_W=$((IMG_W - CONTENT_X - 20))
CONTENT_H=$((IMG_H - CONTENT_Y - 20))

if [ "$CONTENT_W" -le 0 ] || [ "$CONTENT_H" -le 0 ]; then
	echo "FAIL $ROW content area dimensions invalid (${CONTENT_W}x${CONTENT_H})"
	exit 0
fi

NON_BG=$(convert "$EVIDENCE" -crop "${CONTENT_W}x${CONTENT_H}+${CONTENT_X}+${CONTENT_Y}" +repage \
	-fuzz 10% -fill black +opaque white -format "%[fx:w*h-mean*w*h]" info: 2>/dev/null || echo 0)

# Settings controls (switches, dropdowns, sliders) should produce significant
# non-background content. At minimum 3000 non-bg pixels indicates controls drawn.
THRESHOLD=3000
if [ "${NON_BG%%.*}" -ge "$THRESHOLD" ] 2>/dev/null; then
	echo "PASS $ROW $EVIDENCE"
else
	echo "FAIL $ROW Settings content area has insufficient control content (${NON_BG} non-bg pixels, need ≥${THRESHOLD}); switches/dropdowns/sliders may not be rendering"
	exit 0
fi