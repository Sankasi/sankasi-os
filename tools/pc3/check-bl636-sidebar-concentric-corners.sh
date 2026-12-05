#!/usr/bin/env bash
# BL636: actual accessible Places/Storage bounds and continuous corner coverage.
set -euo pipefail
ROW=bl636-sidebar-concentric-corners
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=${XDG_RUNTIME_DIR}/bus}"
for lib in pc3-input-lock.sh work-area.sh; do
    if ! test -f "$SCRIPT_DIR/$lib"; then
        echo "FAIL $ROW missing library $lib"
        exit 0
    fi
done
. "$SCRIPT_DIR/pc3-input-lock.sh"
if ! . "$SCRIPT_DIR/work-area.sh"; then
    echo "FAIL $ROW could not inspect work area"
    exit 0
fi
if ! python3 "$SCRIPT_DIR/sidebar-corners.py"; then
    echo "FAIL $ROW check helper failed (inspect/Pillow/session dependencies required)"
fi
