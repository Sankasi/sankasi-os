#!/usr/bin/env bash
# BL865: the screenshot thumbnail is pulled off the screen and dropped on Terminal: the shell receives the screenshot's path.
# Run on the test machine as user sankasi. Outputs exactly: PASS capture-thumb-drag <evidence> or FAIL capture-thumb-drag <reason>
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "$0")" && pwd)}"
test -f "${SCRIPT_DIR}/pc3-input-lock.sh" && . "${SCRIPT_DIR}/pc3-input-lock.sh"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-0}"
exec python3 -I "${SCRIPT_DIR}/check-capture-thumb-drag.py"
