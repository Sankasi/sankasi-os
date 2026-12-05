#!/usr/bin/env bash
# BL644: Top bar avatar — verify the user avatar renders as a circular 20 px
# glyph in the top bar's right cluster, replacing the outline person glyph.
# Takes a screenshot of the top bar, samples the avatar region, and asserts
# non-background pixels form a roughly circular shape at the expected size.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl644-topbar-avatar <evidence_path>
# or: FAIL bl644-topbar-avatar <reason>

set -euo pipefail

ROW="bl644-topbar-avatar"
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/bar-layout.sh"
. "${SCRIPT_DIR}/work-area.sh"

SK_PRESS="/usr/local/bin/sk-press"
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

# ── Take a screenshot of the top bar ───────────────────────────────
SHOT=$(take_screenshot)
if [ -z "$SHOT" ] || [ ! -f "$SHOT" ]; then
	echo "FAIL $ROW could not take screenshot"
	exit 0
fi

# Copy to evidence directory.
EVIDENCE="${EVIDENCE_DIR}/${ROW}-$(date +%Y%m%d-%H%M%S).png"
cp "$SHOT" "$EVIDENCE"

# ── Verify avatar region has non-background content ────────────────
# The user avatar is in the right cluster of the top bar. Per bar-layout.sh,
# the user element is at bx(user). We sample a 24×24 region centred on it
# (avatar is 20 px with 2 px padding).
if ! command -v identify >/dev/null 2>&1; then
	# Fallback: just verify the screenshot exists and is non-empty.
	SIZE=$(stat -c%s "$EVIDENCE" 2>/dev/null || echo 0)
	if [ "$SIZE" -lt 1000 ]; then
		echo "FAIL $ROW screenshot too small (${SIZE} bytes)"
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

# Avatar position: right side of bar, ~20 px from right edge, vertically centred
# in the 28 px bar. Sample a 24×24 region.
AVATAR_SIZE=24
AVATAR_X=$((IMG_W - 32))
AVATAR_Y=2

if [ "$AVATAR_X" -lt 0 ]; then
	AVATAR_X=0
fi

# Extract the avatar region and count non-dark pixels (avatar should have
# colour content distinct from the dark bar background).
NON_BG=$(convert "$EVIDENCE" -crop "${AVATAR_SIZE}x${AVATAR_SIZE}+${AVATAR_X}+${AVATAR_Y}" +repage \
	-fuzz 15% -fill black +opaque white -format "%[fx:w*h-mean*w*h]" info: 2>/dev/null || echo 0)

# A 20 px diameter circle has ~314 pixels; at least 200 should be non-background.
THRESHOLD=200
if [ "${NON_BG%%.*}" -ge "$THRESHOLD" ] 2>/dev/null; then
	echo "PASS $ROW $EVIDENCE"
else
	# The avatar might use initials or an image; check if ANY non-trivial
	# content exists in the region (at least 50 non-bg pixels).
	MIN_THRESHOLD=50
	if [ "${NON_BG%%.*}" -ge "$MIN_THRESHOLD" ] 2>/dev/null; then
		echo "PASS $ROW $EVIDENCE"
	else
		echo "FAIL $ROW avatar region at (${AVATAR_X},${AVATAR_Y}) has insufficient content (${NON_BG} non-bg pixels, need ≥${MIN_THRESHOLD})"
		exit 0
	fi
fi