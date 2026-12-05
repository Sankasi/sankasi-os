#!/usr/bin/env bash
# Keyboard shortcuts are real: rebind Terminal to another combination in Settings > Keyboard with real keys (click the row,
# press the chord), then launch the Terminal with the NEW combination, check the old one no longer does, and put it back.
# Run on the test machine over ssh as user sankasi with WAYLAND_DISPLAY=wayland-0. Takes about two minutes.
# Outputs exactly: PASS shortcuts-rebind <evidence> or FAIL shortcuts-rebind <step: reason; ...>
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "${SCRIPT_DIR}/pc3-input-lock.sh" && . "${SCRIPT_DIR}/pc3-input-lock.sh"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
exec python3 -I "${SCRIPT_DIR}/check-shortcuts-rebind.py"
