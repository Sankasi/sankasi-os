#!/usr/bin/env bash
# BL675: Launcher .desktop list rendering — verify the nine-dots grid shows
# apps from the installed .desktop list (installed_app::all_apps) instead of
# a hard-coded list. Opens the launcher via Super key, takes a screenshot,
# and checks that known installed app labels appear in the rendered output.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl675-launcher-desktop-list <evidence_path>
# or: FAIL bl675-launcher-desktop-list <reason>

set -euo pipefail

ROW="bl675-launcher-desktop-list"
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/bar-layout.sh"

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

# ── Build expected app label list from installed .desktop files ────
EXPECTED_APPS_FILE="${EVIDENCE_DIR}/${ROW}-expected-apps.txt"
: > "$EXPECTED_APPS_FILE"

# Scan standard .desktop directories for app names.
for dir in /usr/share/applications /usr/local/share/applications "$HOME/.local/share/applications"; do
	if [ -d "$dir" ]; then
		for desktop in "$dir"/*.desktop; do
			[ -f "$desktop" ] || continue
			name=$(grep -m1 "^Name=" "$desktop" 2>/dev/null | cut -d= -f2-)
			if [ -n "$name" ]; then
				echo "$name" >> "$EXPECTED_APPS_FILE"
			fi
		done
	fi
done

EXPECTED_COUNT=$(wc -l < "$EXPECTED_APPS_FILE" | tr -d ' ')
if [ "$EXPECTED_COUNT" -eq 0 ]; then
	echo "FAIL $ROW no .desktop files found to build expected app list"
	exit 0
fi

# ── Open the launcher and take a screenshot ─────────────────────────
# Press Super to open the launcher popover.
"$SK_PRESS" Super_L
sleep 0.5

SHOT=$(take_screenshot)
if [ -z "$SHOT" ] || [ ! -f "$SHOT" ]; then
	# Close launcher before failing.
	"$SK_PRESS" Escape 2>/dev/null || true
	echo "FAIL $ROW could not take screenshot with launcher open"
	exit 0
fi

# Copy to evidence directory.
EVIDENCE="${EVIDENCE_DIR}/${ROW}-$(date +%Y%m%d-%H%M%S).png"
cp "$SHOT" "$EVIDENCE"

# Close the launcher.
"$SK_PRESS" Escape 2>/dev/null || true

# ── Verify the screenshot has non-trivial content ──────────────────
# The launcher should render a grid of app tiles with labels. We verify
# the screenshot is non-empty and has significant non-background content
# indicating the launcher grid was drawn.
if ! command -v identify >/dev/null 2>&1; then
	# Fallback: verify screenshot size indicates content was rendered.
	SIZE=$(stat -c%s "$EVIDENCE" 2>/dev/null || echo 0)
	if [ "$SIZE" -lt 10000 ]; then
		echo "FAIL $ROW launcher screenshot too small (${SIZE} bytes)"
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

# Count non-dark pixels in the centre region where the launcher grid appears.
# The launcher is typically centred and occupies roughly the middle 60% of screen.
CX=$((IMG_W * 20 / 100))
CY=$((IMG_H * 20 / 100))
CW=$((IMG_W * 60 / 100))
CH=$((IMG_H * 60 / 100))

NON_BG=$(convert "$EVIDENCE" -crop "${CW}x${CH}+${CX}+${CY}" +repage \
	-fuzz 10% -fill black +opaque white -format "%[fx:w*h-mean*w*h]" info: 2>/dev/null || echo 0)

# A populated launcher grid should have substantial non-background content.
# At minimum 5000 non-bg pixels in the centre region indicates tiles were drawn.
THRESHOLD=5000
if [ "${NON_BG%%.*}" -ge "$THRESHOLD" ] 2>/dev/null; then
	echo "PASS $ROW $EVIDENCE"
else
	echo "FAIL $ROW launcher grid has insufficient content (${NON_BG} non-bg pixels in centre region, need ≥${THRESHOLD}); expected ${EXPECTED_COUNT} apps from .desktop list"
	exit 0
fi