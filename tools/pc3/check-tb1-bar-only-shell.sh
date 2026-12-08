#!/usr/bin/env bash
# TB1: the top bar looks and works as it does today, and it is the only shell: no dock, no panel, no desktop icons.
#
# From the compositor inspect socket (one JSON report):
#   - exactly one band of kind TopBar, at the top edge (y = 0), as wide as the output, 28 high (28 logical px; the check
#     also prints the physical height, 28 x the output scale, and accepts either reading of "28 x scale");
#   - no band of kind Dock, no band whose namespace names a dock, panel, taskbar or desktop icons, no desktop-icons surface
#     (surfaces.desktop_plane.desktop_surfaces = 0), and no short band glued to the bottom edge (a dock by position);
# From the bar's own layout file (top-bar-layout.json): the app grid (the leftmost: the C hub button was removed 26 Nov), the App Menu, at least one app icon,
# the title and the right cluster (controlcenter, volume, power, user, date/time, showdesktop) are all there, left to right in
# that order, inside the bar. The controlcenter tile replaced the separate notifications and Wi-Fi tiles (BL4245).
# A screenshot (grim, 10 s limit) is saved as evidence and must be a real PNG of the whole output.
# Coordinator runs this on the test machine; never run it yourself.
#
# Outputs exactly: PASS TB1 <summary> or FAIL TB1 <reason>

set -uo pipefail
ROW="TB1"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
. "${SCRIPT_DIR}/bar-layout.sh"

SCREENSHOT_DIR="$HOME/Pictures/Screenshots"
# BL4451: use runtime_dir helper for compositor socket path (sankasi/sankasi fallback).
SOCK_PATH=$(python3 -I -c "from runtime_dir import compositor_sock; print(compositor_sock())")
mkdir -p "$SCREENSHOT_DIR"
fail() { echo "FAIL $ROW $1"; exit 1; }

[ -n "${WAYLAND_DISPLAY:-}" ] || fail "WAYLAND_DISPLAY not set"
[ -S "$SOCK_PATH" ] || fail "inspect socket not found at $SOCK_PATH"
[ -f "$BAR_LAYOUT_FILE" ] || fail "bar layout file missing ($BAR_LAYOUT_FILE)"
[ -x /usr/local/bin/sk-press ] && /usr/local/bin/sk-press escape 2>/dev/null   # no popover over the bar's row
sleep 0.5

BAR_PROCS=$(pgrep -x sankasi-top-bar | wc -l)
[ "$BAR_PROCS" -le 1 ] || fail "$BAR_PROCS sankasi-top-bar processes are running (one bar process only)"
SHOT="$SCREENSHOT_DIR/tb1-bar-only-shell-$(date +%s).png"
timeout 10 grim "$SHOT" 2>/dev/null

RESULT=$(python3 -I "$SCRIPT_DIR/tb1_bar_only_check.py" "$BAR_LAYOUT_FILE" "$SHOT")
case "$RESULT" in
    PASS*) echo "PASS $ROW ${RESULT#PASS } ($SHOT)";;
    FAIL*) echo "FAIL $ROW ${RESULT#FAIL }";;
    *) echo "FAIL $ROW check produced no result";;
esac
[[ "$RESULT" == PASS* ]]
