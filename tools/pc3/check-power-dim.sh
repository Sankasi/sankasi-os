#!/usr/bin/env bash
# Real power management on the test machine: with a short Dim time in Settings > Power (desktop.json), the screen dims after that much
# idle time (the compositor's inspect report says stage "dimmed" and a dim level well below 1), and any input brings it back
# (stage "active", level back to 1) within a second. Suspend is never configured by this check.
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0. Takes about a minute.
# Outputs exactly: PASS power-dim <evidence> or FAIL power-dim <step: reason; ...>
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "${SCRIPT_DIR}/pc3-input-lock.sh" && . "${SCRIPT_DIR}/pc3-input-lock.sh"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
exec python3 -I "${SCRIPT_DIR}/check-power-dim.py"
