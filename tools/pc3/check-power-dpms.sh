#!/usr/bin/env bash
# Real screen-off on the test machine: with a short Screen blank time in Settings > Power (desktop.json dpms_timeout_secs), the compositor
# switches every output off through the DRM DPMS connector property after that much idle time (inspect power.stage
# "screen_off" and power.outputs_off >= 1), and any input switches them back on (stage "active", outputs_off 0).
# Suspend is never configured by this check. Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0.
# Outputs exactly: PASS power-dpms <evidence> or FAIL power-dpms <step: reason; ...>
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "${SCRIPT_DIR}/pc3-input-lock.sh" && . "${SCRIPT_DIR}/pc3-input-lock.sh"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
exec python3 -I "${SCRIPT_DIR}/check-power-dpms.py"
