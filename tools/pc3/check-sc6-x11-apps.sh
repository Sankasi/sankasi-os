#!/usr/bin/env bash
# SC6: XWayland apps run in windows with title bars; menus, snapping, clipboard and primary selection work.
# Real input only (sk-click.py, sk-press); see check-sc6-x11-apps.py for what each part observes.
# Run on the test machine over ssh as user sankasi. Needs xterm, xclip, xdotool (sankasi-pc3-test-deps).
# Outputs exactly: PASS sc6-x11-apps <evidence> or FAIL sc6-x11-apps <failing parts>
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "${SCRIPT_DIR}/pc3-input-lock.sh" && . "${SCRIPT_DIR}/pc3-input-lock.sh"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
# BL4237: discover XWayland DISPLAY dynamically
. "${SCRIPT_DIR}/pc3-xwayland-display.sh"
ROW="sc6-x11-apps"
# the X display the compositor's XWayland serves (BL707)
XFILE="$XDG_RUNTIME_DIR/sankasi/xwayland-display"
SOCK_PATH="$XDG_RUNTIME_DIR/sankasi/compositor.sock"
test -f "$SCRIPT_DIR/bar-layout.sh" && . "$SCRIPT_DIR/bar-layout.sh"
APPGRID_X=$(bx appgrid) || { echo "FAIL $ROW bar-layout: $APPGRID_X"; exit 0; }
export APPGRID_X
exec python3 -I "${SCRIPT_DIR}/check-sc6-x11-apps.py"
