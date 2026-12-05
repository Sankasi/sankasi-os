#!/usr/bin/env bash
# BL927: acquire the the test machine-wide input lock, then capture the real Alt+Tab switcher (check-mo-switcher-shot.py).
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
. "${SCRIPT_DIR}/pc3-input-lock.sh"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}" WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
exec python3 -I "${SCRIPT_DIR}/check-mo-switcher-shot.py"
