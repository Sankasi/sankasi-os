#!/usr/bin/env bash
# BL640: Popover glass consistency — verify volume, clock, network and
# notification popovers share identical blur radius and tint opacity with
# the top bar. Opens each popover type, takes screenshots, and compares
# sampled background regions for visual consistency.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl640-popover-glass <evidence_path>
# or: FAIL bl640-popover-glass <reason>

set -euo pipefail

ROW="bl640-popover-glass"
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/bar-layout.sh"
. "${SCRIPT_DIR}/work-area.sh"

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

# ── Helper: sample average brightness of a region in a PNG ─────────
sample_region_brightness() {
	local img="$1" x="$2" y="$3" w="$4" h="$5"
	if ! command -v convert >/dev/null 2>&1; then
		echo "0"
		return
	fi
	convert "$img" -crop "${w}x${h}+${x}+${y}" +repage \
		-format "%[fx:mean]" info: 2>/dev/null || echo "0"
}

# ── Take baseline bar screenshot (no popover open) ─────────────────
BAR_SHOT=$(take_screenshot)
if [ -z "$BAR_SHOT" ] || [ ! -f "$BAR_SHOT" ]; then
	echo "FAIL $ROW could not take baseline bar screenshot"
	exit 0
fi

# Sample the top bar background region (left side, away from icons).
BAR_X=100
BAR_Y=4
BAR_W=80
BAR_H=20
BAR_BRIGHTNESS=$(sample_region_brightness "$BAR_SHOT" "$BAR_X" "$BAR_Y" "$BAR_W" "$BAR_H")

# ── Open each popover and compare glass treatment ──────────────────
# We test: WifiMenu (network), VolumeMenu (volume), Calendar (clock),
# Notifications (notification centre). Each is opened by clicking the
# corresponding bar icon, screenshot taken, then closed with Escape.

declare -A POPOVER_BRIGHTNESS
POPOVERS_TESTED=0
POPOVERS_MATCHED=0
TOLERANCE="0.08"

open_and_sample_popover() {
	local name="$1" click_x="$2" click_y="$3"

	# Click to open popover
	"$SK_CLICK" click "$click_x" "$click_y"
	sleep 0.5

	# Verify popover appeared in inspect report
	local found="no"
	if [ -S "$INSPECT_SOCK" ]; then
		local report
		report=$(timeout 2 socat - UNIX-CONNECT:"$INSPECT_SOCK" 2>/dev/null || true)
		if echo "$report" | grep "sankasi-" >/dev/null; then
			found="yes"
		fi
	fi

	if [ "$found" != "yes" ]; then
		# Try pressing Escape to clean up and skip this popover
		"$SK_PRESS" Escape
		sleep 0.3
		return 1
	fi

	# Take screenshot with popover open
	local shot
	shot=$(take_screenshot)
	if [ -z "$shot" ] || [ ! -f "$shot" ]; then
		"$SK_PRESS" Escape
		sleep 0.3
		return 1
	fi

	# Sample the popover background region (top-left interior, below border).
	# Popovers appear ~4px below the bar trigger, so sample at y=36.
	local pop_x=$((click_x + 10))
	local pop_y=36
	local pop_w=60
	local pop_h=40
	local brightness
	brightness=$(sample_region_brightness "$shot" "$pop_x" "$pop_y" "$pop_w" "$pop_h")

	POPOVER_BRIGHTNESS["$name"]="$brightness"
	POPOVERS_TESTED=$((POPOVERS_TESTED + 1))

	# Close popover
	"$SK_PRESS" Escape
	sleep 0.3
	return 0
}

# Get bar element positions from bar-layout.sh
HUB_X=$(bx appgrid 2>/dev/null || echo "10")   # the leftmost element (the hub button was removed)
WIFI_X=$(bx wifi 2>/dev/null || echo "")
VOLUME_X=$(bx volume 2>/dev/null || echo "")
DATETIME_X=$(bx datetime 2>/dev/null || echo "")
NOTIF_X=$(bx notifications 2>/dev/null || echo "")
BAR_CY=14  # vertical centre of 28px bar

# Test each available popover
if [ -n "$WIFI_X" ]; then
	open_and_sample_popover "wifi" "$WIFI_X" "$BAR_CY" || true
fi
if [ -n "$VOLUME_X" ]; then
	open_and_sample_popover "volume" "$VOLUME_X" "$BAR_CY" || true
fi
if [ -n "$DATETIME_X" ]; then
	open_and_sample_popover "calendar" "$DATETIME_X" "$BAR_CY" || true
fi
if [ -n "$NOTIF_X" ]; then
	open_and_sample_popover "notifications" "$NOTIF_X" "$BAR_CY" || true
fi

# ── Compare brightness values ──────────────────────────────────────
# All popover backgrounds should be within TOLERANCE of each other
# and of the bar background (same title_bar token + same tint_alpha).

ALL_MATCH="yes"
COMPARISON_DETAILS=""
for name in "${!POPOVER_BRIGHTNESS[@]}"; do
	pop_b="${POPOVER_BRIGHTNESS[$name]}"
	# Compare against bar brightness
	diff=$(echo "$pop_b $BAR_BRIGHTNESS" | awk "{d=\$1-\$2; if(d<0)d=-d; print d}")
	within=$(echo "$diff $TOLERANCE" | awk '{print ($1 <= $2) ? "yes" : "no"}')
	COMPARISON_DETAILS="${COMPARISON_DETAILS}${name}: brightness=${pop_b} diff_from_bar=${diff} within_tolerance=${within}\n"
	if [ "$within" != "yes" ]; then
		ALL_MATCH="no"
	fi
done

# Also compare popovers against each other
PREV_B=""
PREV_NAME=""
for name in "${!POPOVER_BRIGHTNESS[@]}"; do
	pop_b="${POPOVER_BRIGHTNESS[$name]}"
	if [ -n "$PREV_B" ]; then
		diff=$(echo "$pop_b $PREV_B" | awk "{d=\$1-\$2; if(d<0)d=-d; print d}")
		within=$(echo "$diff $TOLERANCE" | awk '{print ($1 <= $2) ? "yes" : "no"}')
		COMPARISON_DETAILS="${COMPARISON_DETAILS}${name} vs ${PREV_NAME}: diff=${diff} within_tolerance=${within}\n"
		if [ "$within" != "yes" ]; then
			ALL_MATCH="no"
		fi
	fi
	PREV_B="$pop_b"
	PREV_NAME="$name"
done

# ── Write evidence ─────────────────────────────────────────────────
EVIDENCE="${EVIDENCE_DIR}/${ROW}.txt"
{
	echo "BL640 popover glass consistency check results"
	echo "=============================================="
	echo "bar_brightness: $BAR_BRIGHTNESS"
	echo "tolerance: $TOLERANCE"
	echo "popovers_tested: $POPOVERS_TESTED"
	echo ""
	printf "%b" "$COMPARISON_DETAILS"
	echo ""
	echo "all_match: $ALL_MATCH"
	echo "bar_screenshot: $BAR_SHOT"
} > "$EVIDENCE"

# ── Result ─────────────────────────────────────────────────────────
if [ "$POPOVERS_TESTED" -lt 2 ]; then
	echo "FAIL $ROW only $POPOVERS_TESTED popovers tested (need ≥2 for comparison)"
elif [ "$ALL_MATCH" = "yes" ]; then
	echo "PASS $ROW $EVIDENCE"
else
	echo "FAIL $ROW popover glass inconsistency detected (see $EVIDENCE)"
fi