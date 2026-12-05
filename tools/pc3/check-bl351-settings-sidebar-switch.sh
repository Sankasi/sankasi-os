#!/usr/bin/env bash
# BL308: acquire the test machine-wide input lock
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
# BL351: Settings sidebar switches panes — standalone the test machine measured verification.
#
# Launches sankasi-settings, takes a screenshot of the default pane, then
# navigates to a different pane via Down arrow + Enter, takes a second
# screenshot, and verifies the two screenshots differ (confirming the
# sidebar click/keyboard actually switched the visible pane). Closes
# Settings at end.
#
# Run on the test machine over ssh as user sankasi.
# Outputs exactly: PASS bl351-settings-sidebar-switch <evidence_path> or FAIL bl351-settings-sidebar-switch <reason>

set -euo pipefail

ROW="bl351-settings-sidebar-switch"
SK_PRESS="/usr/local/bin/sk-press"
EVIDENCE_DIR="$HOME/Pictures/Screenshots"
mkdir -p "$EVIDENCE_DIR"

# ── Set Wayland session environment for plain-ssh execution ────────
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"

if [ ! -S "${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY}" ]; then
 echo "FAIL $ROW Wayland socket ${XDG_RUNTIME_DIR}/${WAYLAND_DISPLAY} not found"
 exit 0
fi

if [ ! -x "$SK_PRESS" ]; then
 echo "FAIL $ROW sk-press not found at $SK_PRESS"
 exit 0
fi

# Resolve Settings binary without cargo/rustc dependency.
SETTINGS_BIN=""
for candidate in \
 "${SANKASI_SETTINGS_BIN:-}" \
 "/usr/bin/sankasi-settings" \
 "/usr/local/bin/sankasi-settings"; do
 if [ -n "$candidate" ] && [ -x "$candidate" ]; then
 SETTINGS_BIN="$candidate"
 break
 fi
done

if [ -z "$SETTINGS_BIN" ]; then
 echo "FAIL $ROW sankasi-settings binary not found"
 exit 0
fi

cleanup() {
 kill "$SETTINGS_PID" 2>/dev/null || true
 wait "$SETTINGS_PID" 2>/dev/null || true
}

# Launch Settings.
"$SETTINGS_BIN" &
SETTINGS_PID=$!
trap cleanup EXIT

sleep 2.0

if ! kill -0 "$SETTINGS_PID" 2>/dev/null; then
 echo "FAIL $ROW Settings did not start"
 exit 0
fi

# Take first screenshot of the default pane.
BEFORE_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT" -le "$BEFORE_COUNT" ]; then
 echo "FAIL $ROW first screenshot not captured"
 exit 0
fi

SCREENSHOT1=""
while IFS= read -r line; do
 SCREENSHOT1="${line#* }"
 break
done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)

if [ -z "$SCREENSHOT1" ] || [ ! -f "$SCREENSHOT1" ]; then
 echo "FAIL $ROW first screenshot file missing"
 exit 0
fi

# Ensure sidebar has focus, then move down to a different pane and press Enter.
timeout 5 sudo -n "$SK_PRESS" --ctrl l 2>/dev/null || true
sleep 0.3

# Move down 3 times to reach a different pane (skip Appearance, Wallpaper, Sound).
for _i in 1 2 3; do
 timeout 5 sudo -n "$SK_PRESS" Down 2>/dev/null || true
 sleep 0.1
done
sleep 0.2

# Press Enter to switch to the selected pane.
timeout 5 sudo -n "$SK_PRESS" Return 2>/dev/null || true
sleep 1.5

# Take second screenshot after switching panes.
BEFORE_COUNT2=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)
timeout 5 sudo -n "$SK_PRESS" Print 2>/dev/null || true
sleep 1.0
AFTER_COUNT2=$(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '.' 2>/dev/null | wc -c || echo 0)

if [ "$AFTER_COUNT2" -le "$BEFORE_COUNT2" ]; then
 echo "FAIL $ROW second screenshot not captured after pane switch"
 exit 0
fi

SCREENSHOT2=""
while IFS= read -r line; do
 SCREENSHOT2="${line#* }"
 break
done < <(find "$EVIDENCE_DIR" -maxdepth 1 -name 'Screenshot*.png' -printf '%T@ %p\n' 2>/dev/null | sort -rn)

if [ -z "$SCREENSHOT2" ] || [ ! -f "$SCREENSHOT2" ]; then
 echo "FAIL $ROW second screenshot file missing"
 exit 0
fi

# Compare the two screenshots: a successful pane switch must alter the content area.
RESULT=$(timeout 60 python3 -c "
import sys
from PIL import Image

img1 = Image.open('$SCREENSHOT1')
img2 = Image.open('$SCREENSHOT2')

if img1.size != img2.size:
 print('FAIL screenshots have different sizes')
 sys.exit(0)

w, h = img1.size
px1 = list(img1.getdata())
px2 = list(img2.getdata())

# Count pixels that differ between the two screenshots.
diff_count = 0
total = len(px1)
for i in range(total):
 if px1[i] != px2[i]:
  diff_count += 1

diff_ratio = diff_count / total if total > 0 else 0

# A real pane switch should alter the content area significantly.
if diff_ratio < 0.05:
 print(f'FAIL sidebar did not switch pane ({diff_ratio:.2%} pixels differ between screenshots)')
else:
 print(f'PASS $SCREENSHOT2')
" 2>&1) || {
 echo "FAIL $ROW screenshot comparison timed out or failed"
 exit 0
}

echo "$RESULT"