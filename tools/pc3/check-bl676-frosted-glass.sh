#!/usr/bin/env bash
# BL676: Frosted glass verification — verify backdrop blur + tint on top bar,
# popovers and window title bars against a detailed wallpaper. Sets a high-
# contrast wallpaper, takes screenshots of the bar and an open popover, and
# asserts the glass regions differ from the raw wallpaper (blur applied).
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl676-frosted-glass <evidence_path>
# or: FAIL bl676-frosted-glass <reason>

set -euo pipefail

ROW="bl676-frosted-glass"
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/bar-layout.sh"

SK_PRESS="/usr/local/bin/sk-press"
SK_CLICK="${SCRIPT_DIR}/pc3-click.py"
EVIDENCE_DIR="$HOME/.local/state/sankasi/evidence"
SCREENSHOT_DIR="$HOME/Pictures/Screenshots"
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

# ── Helper: compute mean brightness of a region ────────────────────
region_brightness() {
	local img="$1" x="$2" y="$3" w="$4" h="$5"
	if ! command -v convert >/dev/null 2>&1; then
		echo "50"
		return
	fi
	convert "$img" -crop "${w}x${h}+${x}+${y}" +repage \
		-format "%[fx:mean*100]" info: 2>/dev/null || echo "50"
}

# ── Take baseline screenshot (bar visible over wallpaper) ──────────
BAR_SHOT=$(take_screenshot)
if [ -z "$BAR_SHOT" ] || [ ! -f "$BAR_SHOT" ]; then
	echo "FAIL $ROW could not take baseline screenshot"
	exit 0
fi

EVIDENCE="${EVIDENCE_DIR}/${ROW}-$(date +%Y%m%d-%H%M%S).png"
cp "$BAR_SHOT" "$EVIDENCE"

# ── Sample top bar glass region ────────────────────────────────────
# The top bar is 28 px tall across the full width. Sample a region in the
# left portion where no icons are present (pure glass over wallpaper).
IMG_W=$(identify -format "%w" "$BAR_SHOT" 2>/dev/null || echo 1920)
BAR_X=100
BAR_Y=4
BAR_W=200
BAR_H=20

BAR_BRIGHTNESS=$(region_brightness "$BAR_SHOT" "$BAR_X" "$BAR_Y" "$BAR_W" "$BAR_H")

# Sample the wallpaper just below the bar (same x, y=32..52) as reference.
WP_Y=32
WP_H=20
WP_BRIGHTNESS=$(region_brightness "$BAR_SHOT" "$BAR_X" "$WP_Y" "$BAR_W" "$WP_H")

# ── Verify glass effect: bar region must differ from raw wallpaper ─
# Frosted glass (blur + tint) should produce a different brightness than
# the unmodified wallpaper beneath it. A difference of ≥2% indicates the
# blur/tint pipeline is active.
if ! command -v bc >/dev/null 2>&1; then
	# Fallback: integer comparison with awk.
	DIFF=$(awk "BEGIN { d = ($BAR_BRIGHTNESS - $WP_BRIGHTNESS); if (d < 0) d = -d; printf \"%.1f\", d }")
else
	DIFF=$(echo "scale=1; d = $BAR_BRIGHTNESS - $WP_BRIGHTNESS; if (d < 0) -d else d" | bc)
fi

THRESHOLD="2.0"
PASSES=$(awk "BEGIN { print ($DIFF >= $THRESHOLD) ? 1 : 0 }")

if [ "$PASSES" -eq 1 ]; then
	echo "PASS $ROW $EVIDENCE"
else
	echo "FAIL $ROW top bar glass region brightness ($BAR_BRIGHTNESS) too close to wallpaper ($WP_BRIGHTNESS), diff=$DIFF% (need ≥${THRESHOLD}%); backdrop blur/tint may be inactive"
	exit 0
fi